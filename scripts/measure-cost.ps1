<#
What an installed Rustudio costs: at rest, with its window open, then once the window is closed again.

  .\scripts\measure-cost.ps1 [-Seconds 300] [-Openings 7]

Any version will do, since version 6: this is how two of them are compared. The result is a table for
docs/BENCHMARKS.md.

Not on a computer someone is using: the window opens and closes by itself several times.
#>
param([int]$Seconds = 300, [int]$Openings = 7)

$ErrorActionPreference = 'Stop'
[Threading.Thread]::CurrentThread.CurrentCulture = 'en-US'
$program = Join-Path $env:ProgramFiles 'Rustudio\Rustudio.exe'

Add-Type @'
using System;
using System.Diagnostics;
using System.Runtime.InteropServices;

public static class Windows {
    delegate bool Seen(IntPtr window, IntPtr unused);
    struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] static extern bool EnumWindows(Seen seen, IntPtr unused);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out Rect place);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr window, uint message, IntPtr w, IntPtr l);

    // The window of Rustudio, once it can be seen. The one behind the notification icon has no size.
    public static IntPtr Find() {
        var found = IntPtr.Zero;
        EnumWindows((window, unused) => {
            Rect r; uint process;
            if (!IsWindowVisible(window) || !GetWindowRect(window, out r)) return true;
            if (r.Right - r.Left < 500 || r.Bottom - r.Top < 300) return true;
            GetWindowThreadProcessId(window, out process);
            try {
                if (Process.GetProcessById((int)process).ProcessName != "Rustudio") return true;
            } catch (ArgumentException) { return true; }
            found = window;
            return false;
        }, IntPtr.Zero);
        return found;
    }

    public static void Close(IntPtr window) { PostMessage(window, 0x10, IntPtr.Zero, IntPtr.Zero); }
}
'@

# Processor time and context switches so far, memory now, for every program of Rustudio.
function Read-Programs {
    $all = @{}
    foreach ($p in Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "Name LIKE 'rustudio%'") {
        $threads = Get-CimInstance Win32_PerfRawData_PerfProc_Thread -Filter "IDProcess=$($p.IDProcess)"
        $all[$p.IDProcess] = @{
            Processor = $p.PercentProcessorTime / 1e7
            Switches  = ($threads | Measure-Object ContextSwitchesPersec -Sum).Sum
            Private   = $p.PrivateBytes / 1MB
            Working   = $p.WorkingSet / 1MB
            Threads   = $p.ThreadCount
            Handles   = $p.HandleCount
        }
    }
    $all
}

# One line of the table: the sum of all the programs, over some time.
function Measure-State([string]$State, [int]$Time) {
    $before = Read-Programs
    $clock = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep $Time
    $after = Read-Programs
    $elapsed = $clock.Elapsed.TotalSeconds
    $sum = @{ Processor = 0; Switches = 0; Private = 0; Working = 0; Threads = 0; Handles = 0 }
    foreach ($id in $after.Keys) {
        foreach ($what in @($sum.Keys)) {
            $value = $after[$id][$what]
            if ($what -in 'Processor', 'Switches') {
                if ($before[$id]) { $value -= $before[$id][$what] }
                $value /= $elapsed
            }
            $sum[$what] += $value
        }
    }
    '| {0} | {1} | {2:N3} % | {3:N0} | {4:N1} MB | {5:N1} MB | {6} | {7} |' -f $State, $after.Count,
        (100 * $sum.Processor), $sum.Switches, $sum.Private, $sum.Working, $sum.Threads, $sum.Handles
}

# Opens the window. Returns the time until it can be seen, in milliseconds.
function Open-Window {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    Start-Process $program
    while ([Windows]::Find() -eq [IntPtr]::Zero) {
        if ($clock.Elapsed.TotalSeconds -gt 30) { throw 'The window does not open.' }
        Start-Sleep -Milliseconds 2
    }
    $clock.Elapsed.TotalMilliseconds
}

function Close-Window {
    $window = [Windows]::Find()
    if ($window -ne [IntPtr]::Zero) { [Windows]::Close($window) }
    Start-Sleep 3
}

$size = (Get-ChildItem (Split-Path $program) -Recurse -File | Measure-Object Length -Sum).Sum / 1MB
'Rustudio {0}, {1:N1} MB on the disk' -f (Get-Item $program).VersionInfo.ProductVersion, $size
''
Start-Process $program -ArgumentList '--tray'
Start-Sleep 60
Close-Window
'| | Programs | Processor | Wake-ups per second | Private memory | Working set | Threads | Handles |'
'| --- | --- | --- | --- | --- | --- | --- | --- |'
Measure-State 'Since the start of Windows' $Seconds
$times = 1..$Openings | ForEach-Object { Open-Window; Start-Sleep 2; Close-Window }
[void](Open-Window)
Start-Sleep 10
Measure-State 'Window open' 30
Close-Window
Start-Sleep 20
Measure-State 'Window closed again' ([Math]::Min($Seconds, 60))
''
$sorted = @($times | Sort-Object)
'The window can be seen after {0:N0} ms (median of {1}, from {2:N0} to {3:N0})' -f
    $sorted[[int][Math]::Floor($sorted.Count / 2)], $sorted.Count, $sorted[0], $sorted[-1]
