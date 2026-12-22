<#
Installs Rustudio on a test computer the way people do, and checks every step: installation, window,
repair, update, return to the previous version, removal. GitHub Actions runs it for each change.

  .\scripts\test-setup.ps1 -Package dist                  installs, repairs, removes
  .\scripts\test-setup.ps1 -Package dist -Next dist-next  goes from one build to another
  .\scripts\test-setup.ps1 -From v6.12.0 -Next dist       goes from a published version to a build
  .\scripts\test-setup.ps1 -From v7.0.0                   goes from a published version to the last one

The folders are made by scripts/package.py. With -Next, a stand-in for GitHub runs on this computer:
the programs under test are the real ones, and check its certificate, its addresses and its files as
they always do. In the last case nothing is replaced: it is the update people get.

Not for your own computer: it stops where Rustudio is already installed. Needs an administrator.
Ends with 0 when everything works, 1 when something does not, 3 when GitHub answers no more questions
from this address for now, which says nothing about Rustudio.
#>
param([string]$Package, [string]$Next, [string]$From)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = 'Tls12'
# The address of GitHub changes along the way.
[Net.ServicePointManager]::DnsRefreshTimeout = 0

$repository = 'samirmedani/rustudio'
$installed = Join-Path $env:ProgramFiles 'Rustudio'
$shared = Join-Path $env:ProgramData 'Rustudio'
$settings = Join-Path $env:LOCALAPPDATA 'Rustudio'
$uninstall = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Rustudio'
$work = Join-Path $env:TEMP 'rustudio-test-setup'
$hosts = Join-Path $env:SystemRoot 'System32\drivers\etc\hosts'
$names = 'api.github.com', 'github.com', 'release-assets.githubusercontent.com'
$clock = [Diagnostics.Stopwatch]::StartNew()
$github = $null

function Say([string]$text) { Write-Host ('{0,6:N1} s  {1}' -f $clock.Elapsed.TotalSeconds, $text) }
function Check([bool]$right, [string]$text) { if ($right) { Say $text } else { throw "Not true: $text" } }

function Wait-For([string]$text, [int]$seconds, [scriptblock]$condition) {
    $waited = [Diagnostics.Stopwatch]::StartNew()
    while ($waited.Elapsed.TotalSeconds -lt $seconds) {
        if (& { try { & $condition } catch { $false } }) { return Say $text }
        Start-Sleep -Milliseconds 100
    }
    throw "Not after $seconds s: $text"
}

function Version-Of([string]$folder) {
    if (Test-Path "$folder\manifest.json") { (Get-Content "$folder\manifest.json" -Raw | ConvertFrom-Json).version }
}

function Run([string]$program, [string[]]$arguments) {
    $process = Start-Process $program -ArgumentList $arguments -Wait -PassThru
    if ($process.ExitCode -ne 0) { throw "$(Split-Path $program -Leaf) ${arguments}: code $($process.ExitCode)" }
}

# Get-Service would also accept the name Windows shows, which both versions share.
function Find-Service([string]$name) { Get-CimInstance Win32_Service -Filter "Name='$name'" }

# Windows Explorer gives a program the ordinary rights of the person, whatever those of this script.
function Open-Window { Start-Process "$env:SystemRoot\explorer.exe" -ArgumentList "`"$installed\Rustudio.exe`"" }
function Window { Get-Process Rustudio -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -eq 'Rustudio' } }

# Sends a request to the agent as the window does, and gives back what it says until $until is true.
function Ask($request, [scriptblock]$until, [int]$seconds = 10) {
    $session = (Get-Process -Id $PID).SessionId
    $pipe = New-Object IO.Pipes.NamedPipeClientStream '.', "rustudio-agent-$session", 'InOut', 'Asynchronous'
    try {
        $pipe.Connect(15000)
        $reader = New-Object IO.StreamReader $pipe
        $number = 0
        foreach ($message in @{ hello = @{ version = 1 } }, $request) {
            if ($message) {
                $line = @{ n = $number++; request = $message } | ConvertTo-Json -Compress -Depth 9
                $bytes = [Text.Encoding]::UTF8.GetBytes("$line`n")
                $pipe.Write($bytes, 0, $bytes.Length)
            }
        }
        $end = [DateTime]::Now.AddSeconds($seconds)
        while ([DateTime]::Now -lt $end) {
            $read = $reader.ReadLineAsync()
            if (-not $read.Wait([Math]::Max(1, [int]($end - [DateTime]::Now).TotalMilliseconds)) -or $null -eq $read.Result) { break }
            $said = $read.Result | ConvertFrom-Json
            if (& $until $said) { return $said }
        }
        throw "The agent does not say what was expected: $($request | ConvertTo-Json -Compress -Depth 9)"
    } finally { $pipe.Dispose() }
}

# Everything an installation adds to a computer, apart from the settings of the person.
function Get-Traces {
    if (Test-Path $installed) { $installed }
    if (Test-Path "$shared\devices") { "$shared\devices" }
    foreach ($service in 'RustudioEngine', 'Rustudio') { if (Find-Service $service) { "service $service" } }
    foreach ($key in $uninstall, 'HKLM:\SOFTWARE\Rustudio') { if (Test-Path $key) { $key } }
    $menu = "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\Rustudio.lnk"
    if (Test-Path $menu) { $menu }
    # A new Windows account has no such key yet.
    if ((Get-ItemProperty 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue).Rustudio) { 'started with the session' }
    foreach ($effect in Get-ChildItem 'HKLM:\SOFTWARE\Classes\AudioEngine\AudioProcessingObjects') {
        if ((Get-ItemProperty $effect.PSPath).FriendlyName -like 'Rustudio*') { $effect.Name }
    }
    if (Get-ScheduledTask -TaskName 'Rustudio*' -ErrorAction SilentlyContinue) { 'scheduled task' }
}

function Test-Installed([string]$version) {
    Check ((Version-Of $installed) -eq $version) "the files are those of $version"
    $manifest = Get-Content "$installed\manifest.json" -Raw | ConvertFrom-Json
    foreach ($file in $manifest.files.PSObject.Properties) {
        # Only there because the updater of version 6 asks for it.
        if ($file.Name -eq 'rustudio_micro_apo.dll') { continue }
        if ((Get-FileHash "$installed\$($file.Name)").Hash -ne $file.Value) { throw "$($file.Name) is not the one of the package" }
    }
    Check ((Get-ItemProperty $uninstall).DisplayVersion -eq $version) "Windows lists $version among its programs"
    $service = Find-Service RustudioEngine
    Check ($service.StartMode -eq 'Manual' -and $service.PathName -like '"*"*') 'the service only runs on demand'
    Check (-not (Find-Service Rustudio)) 'no service of version 6'
}

# The window opens, the agent answers and keeps what it is told.
function Test-Window {
    if (-not (Window)) { Open-Window }
    Wait-For 'the window is open' 40 { Window }
    $null = Ask @{ change = @{ balance = 0.25 } } { param($said) $said.settings.after -eq 1 -and $said.settings.settings.profiles[0].mixer.balance -eq 0.25 }
    Say 'the agent keeps a setting'
    Wait-For 'the setting is on the disk' 10 { (Get-Content "$settings\settings.json" -Raw | ConvertFrom-Json).profiles[0].mixer.balance -eq 0.25 }
}

function Close-Window {
    $null = (Window).CloseMainWindow()
    Wait-For 'the window closes, the agent stays' 10 { -not (Window) -and (Get-Process rustudio-agent) }
}

# Stands in for GitHub: the last release is the one in $folder.
function Start-GitHub([string]$folder) {
    Stop-GitHub
    $version = & { Add-Type -AssemblyName System.IO.Compression.FileSystem
        $zip = [IO.Compression.ZipFile]::OpenRead("$folder\Rustudio.zip")
        try { ((New-Object IO.StreamReader $zip.GetEntry('manifest.json').Open()).ReadToEnd() | ConvertFrom-Json).version } finally { $zip.Dispose() } }
    $certificate = New-SelfSignedCertificate -DnsName $names -CertStoreLocation Cert:\LocalMachine\My -FriendlyName 'Rustudio test' -NotAfter ([DateTime]::Now.AddDays(1))
    $store = New-Object Security.Cryptography.X509Certificates.X509Store 'Root', 'LocalMachine'
    $store.Open('ReadWrite'); $store.Add($certificate); $store.Close()
    $null = netsh http add sslcert ipport=127.0.0.1:443 "certhash=$($certificate.Thumbprint)" 'appid={7a3f0a52-5a0e-4c1c-9a53-6b2f3c0f7a11}' certstorename=MY
    if ($LASTEXITCODE -ne 0) { throw 'port 443 is taken' }
    Copy-Item $hosts "$work\hosts" -Force
    Add-Content $hosts "`r`n127.0.0.1 $($names -join ' ')"
    $script:github = Start-Job -ArgumentList $folder, $version, $repository, $names -ScriptBlock {
        param($folder, $version, $repository, $names)
        $listener = New-Object Net.HttpListener
        foreach ($name in $names) { $listener.Prefixes.Add("https://${name}:443/") }
        $listener.Start()
        $release = @{
            tag_name = "v$version"; name = "Rustudio $version"; draft = $false; prerelease = $false
            body = "Rustudio $version comes from a test."; html_url = "https://github.com/$repository/releases/tag/v$version"
            published_at = '2026-01-01T00:00:00Z'
            assets = @(foreach ($name in 'Rustudio.zip', 'Rustudio.sha256') {
                @{ name = $name; size = (Get-Item "$folder\$name").Length
                   digest = 'sha256:' + (Get-FileHash "$folder\$name").Hash.ToLower()
                   browser_download_url = "https://github.com/$repository/releases/download/v$version/$name" }
            })
        }
        while ($true) {
            # In small waits: PowerShell can only stop this job between two of them.
            $next = $listener.GetContextAsync()
            while (-not $next.Wait(200)) { }
            $context = $next.Result
            $path = $context.Request.Url.AbsolutePath
            "$($context.Request.Url.Host) $path"
            $bytes = $null
            switch -Wildcard ("$($context.Request.Url.Host)$path") {
                "api.github.com/repos/$repository/releases/latest" { $bytes = [Text.Encoding]::UTF8.GetBytes(($release | ConvertTo-Json -Depth 9)) }
                "api.github.com/repos/$repository/releases/tags/v$version" { $bytes = [Text.Encoding]::UTF8.GetBytes(($release | ConvertTo-Json -Depth 9)) }
                "api.github.com/repos/$repository/releases" { $bytes = [Text.Encoding]::UTF8.GetBytes((ConvertTo-Json @($release) -Depth 9)) }
                # GitHub keeps the files elsewhere, and sends there.
                "github.com/$repository/releases/download/v$version/*" { $context.Response.Redirect("https://release-assets.githubusercontent.com/$(Split-Path $path -Leaf)") }
                'release-assets.githubusercontent.com/Rustudio.*' { $bytes = [IO.File]::ReadAllBytes("$folder\$(Split-Path $path -Leaf)") }
                default { $context.Response.StatusCode = 404 }
            }
            try {
                if ($bytes) { $context.Response.ContentLength64 = $bytes.Length; $context.Response.OutputStream.Write($bytes, 0, $bytes.Length) }
                $context.Response.Close()
            } catch { "$_" }
        }
    }
    Wait-For "GitHub offers $version, on this computer" 20 {
        (Invoke-RestMethod "https://api.github.com/repos/$repository/releases/latest").tag_name -eq "v$version"
    }
    $version
}

function Stop-GitHub {
    if ($script:github) {
        Remove-Job $script:github -Force
        $script:github = $null
        Copy-Item "$work\hosts" $hosts -Force
        $null = netsh http delete sslcert ipport=127.0.0.1:443
        Get-ChildItem Cert:\LocalMachine\My, Cert:\LocalMachine\Root | Where-Object { $_.FriendlyName -eq 'Rustudio test' -or $_.Subject -eq "CN=$($names[0])" } | Remove-Item
    }
}

# The same version, complete and signed for, whose agent stops at once.
function New-BrokenPackage([string]$from) {
    $to = Join-Path $work 'broken'
    $files = Join-Path $work 'files'
    Remove-Item $to, $files -Recurse -Force -ErrorAction SilentlyContinue
    $null = New-Item $to -ItemType Directory
    Expand-Archive "$from\Rustudio.zip" $files
    Copy-Item "$env:SystemRoot\System32\whoami.exe" "$files\rustudio-agent.exe" -Force
    $manifest = Get-Content "$files\manifest.json" -Raw | ConvertFrom-Json
    $manifest.files.'rustudio-agent.exe' = (Get-FileHash "$files\rustudio-agent.exe").Hash.ToLower()
    [IO.File]::WriteAllText("$files\manifest.json", ($manifest | ConvertTo-Json))
    Compress-Archive "$files\*" "$to\Rustudio.zip"
    [IO.File]::WriteAllText("$to\Rustudio.sha256", (Get-FileHash "$to\Rustudio.zip").Hash.ToLower() + "  Rustudio.zip`n")
    $to
}

# Asks the installed version for the one GitHub offers, as a click on "Update" does.
function Start-Update([string]$from, [string]$to) {
    if ([version]$from -ge [version]'7.0.0') {
        $null = Ask @{ 'do' = 'look_for_update' } { param($said) $said.world.update.available.version -eq $to } 60
        Say "$from has seen $to"
        $null = Ask @{ 'do' = @{ update = $to } } { param($said) $said.world.update.downloading -ne $null } 20
        return
    }
    $api = 'http://127.0.0.1:14565/api'
    $post = { param($order) Invoke-RestMethod "$api/$order" -Method Post -Headers @{ 'X-Rustudio' = '1' } -ContentType 'application/json' -Body '{}' }
    Wait-For "$from has seen $to" 90 {
        try { $null = & $post 'update-check' } catch { }
        Start-Sleep 2
        $state = Invoke-RestMethod "$api/update"
        $state.status -eq 'available' -and $state.latest.version -eq $to -and $state.installable
    }
    $null = & $post 'update-install'
}

function Install-Published([string]$tag) {
    Invoke-WebRequest "https://github.com/$repository/releases/download/$tag/Rustudio-Setup.exe" -OutFile "$work\Rustudio-Setup.exe" -UseBasicParsing
    $version = $tag.TrimStart('v')
    if ([version]$version -ge [version]'7.0.0') {
        Run "$work\Rustudio-Setup.exe" '--silent'
        Test-Window
    } else {
        Run "$work\Rustudio-Setup.exe" '--quiet', '--no-launch', '--no-desktop', '--no-startup'
        Wait-For "$version runs" 60 { (Invoke-RestMethod http://127.0.0.1:14565/api/health).version -eq $version }
        Start-Process "$env:SystemRoot\explorer.exe" -ArgumentList "`"$installed\Rustudio.exe`""
        Wait-For 'its window is open' 40 { Get-Process Rustudio | Where-Object MainWindowTitle }
    }
    $version
}

function Test-Update([string]$from, [string]$folder) {
    if ($folder) {
        # First a version that does not work: the previous one has to come back by itself.
        $to = Start-GitHub (New-BrokenPackage $folder)
        $start = (Get-Date).AddSeconds(-1)
        Start-Update $from $to
        Wait-For "$to does not start, $from is back" 180 {
            (Get-Content "$installed\Logs\engine.log" | Select-String 'is not installed, going back') -and (Version-Of $installed) -eq $from -and
                (Get-Process Rustudio | Where-Object { $_.StartTime -gt $start })
        }
        if ([version]$from -ge [version]'7.0.0') {
            $null = Ask $null { param($said) $said.world.update.failed -ne $null }
            Say 'and says why'
            Test-Installed $from
        } else {
            Wait-For 'and its service runs again' 60 { (Invoke-RestMethod http://127.0.0.1:14565/api/health).version -eq $from }
            Check (-not (Find-Service RustudioEngine)) 'without the service of the other one'
        }
        $to = Start-GitHub $folder
    } else {
        try {
            $to = (Invoke-RestMethod "https://api.github.com/repos/$repository/releases/latest").tag_name.TrimStart('v')
        } catch {
            if ([int]$_.Exception.Response.StatusCode -notin 403, 429) { throw }
            Write-Warning "GitHub answers no more questions from this address for now: try again later."
            exit 3
        }
    }
    Start-Update $from $to
    Wait-For "$to is installed" 240 { (Version-Of $installed) -eq $to -and (Get-Content "$installed\Logs\engine.log" -Tail 1) -like "*$to installed" }
    Test-Installed $to
    Wait-For 'its window is open again' 40 { Window }
    if ([version]$from -ge [version]'7.0.0') {
        $null = Ask $null { param($said) $said.settings -and $said.settings.settings.profiles[0].mixer.balance -eq 0.25 }
        Say 'the settings are still there'
    } else {
        Check (Test-Path "$shared\state.json") 'the settings of version 6 are still there'
    }
    Test-Window
}

function Uninstall-All {
    $command = (Get-ItemProperty $uninstall).QuietUninstallString
    Check ($command -like '*--silent') 'Windows knows how to remove it silently'
    Run "$installed\Rustudio.exe" '--uninstall', '--silent'
    Wait-For 'nothing is left of it' 20 { -not (Get-Traces) }
    Check (Test-Path "$settings\settings.json") 'the settings of the person stay'
}

try {
    $administrator = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole('Administrators')
    if (-not $administrator) { throw 'This test installs programs: it needs an administrator.' }
    $traces = @(Get-Traces)
    if ($traces) { throw "Rustudio is on this computer: this test would remove it.`n$($traces -join "`n")" }
    if (-not ($Package -or $From)) { throw 'Which version? -Package or -From' }
    $null = New-Item $work -ItemType Directory -Force
    foreach ($name in 'Package', 'Next') {
        if ($folder = Get-Variable $name -ValueOnly) { Set-Variable $name (Resolve-Path $folder).Path }
    }

    if ($Package) {
        Run "$Package\Rustudio-Setup.exe" '--silent'
        $version = Version-Of $installed
        Say "$version is installed"
        Test-Installed $version
        Test-Window
        Close-Window
        Stop-Process -Name rustudio-agent -Force
        # Windows keeps the file of a program for a moment after its end.
        Wait-For 'its agent is gone' 10 { Remove-Item "$installed\rustudio-agent.exe"; $true }
        Run "$Package\Rustudio-Setup.exe" '--silent'
        Test-Installed $version
        Say 'a damaged installation is repaired'
        Test-Window
    } else {
        $version = Install-Published $From
    }
    if ($Next -or $From) { Test-Update $version $Next }
    Uninstall-All
    Say 'Everything works.'
} catch {
    $report = @("$_", $_.ScriptStackTrace)
    foreach ($log in "$installed\Logs\engine.log", "$installed\Logs\update.json", "$settings\agent.log", "$shared\rustudio.log") {
        if (Test-Path $log) { $report += "--- $log"; $report += Get-Content $log -Tail 40 -Encoding UTF8 }
    }
    if ($github) { $report += '--- GitHub'; $report += Receive-Job $github }
    $report += Get-Process *rustudio* | Format-Table Id, Name, StartTime, MainWindowTitle | Out-String
    $report = $report -join "`n"
    Write-Host "`n$report" -ForegroundColor Red
    # On the page of the workflow too, where one does not have to sign in to read it.
    if ($env:GITHUB_ACTIONS) { Write-Host "::error title=Installation::$($report -replace '%', '%25' -replace "`r" -replace "`n", '%0A')" }
    exit 1
} finally {
    Stop-GitHub
    Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}
