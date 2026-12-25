//! Installs a version, whether it comes from the setup program, from an update or replaces
//! Rustudio 6, and uninstalls it. The previous version comes back if the new one does not work.

use crate::files::{self, Manifest, Swap};
use crate::{effect, legacy, payload};
use rustudio_audio::Devices;
use rustudio_core::protocol::{
    AGENT, APP, ENGINE, ENGINE_PIPE, EngineReply, EngineRequest, Event, Failure, MAX_LINE, Numbered, Order,
    Request, SERVICE, STARTUP, VERSION, agent_pipe,
};
use rustudio_system::pipe::Pipe;
use rustudio_system::service::{self, Definition};
use rustudio_system::{log, process, security, shell};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{fs, io};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use winreg::RegKey;
use winreg::enums::{HKEY_LOCAL_MACHINE, HKEY_USERS, KEY_READ, KEY_WRITE};

const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Rustudio";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Name of the service in the lists of Windows, which refuses the one Rustudio 6 already has.
const TITLE: &str = "Rustudio Engine";

/// Windows and administrators do what they want, the person in front of the computer may start the
/// service and ask how it is.
const SERVICE_ACCESS: &str =
    "D:(A;;CCLCSWRPWPDTLOCRRC;;;SY)(A;;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;BA)(A;;CCLCSWRPLORC;;;IU)";

/// Where the failure of an update is written for the agent, which may only read this folder.
fn report(folder: &Path) -> PathBuf {
    folder.join("Logs").join("update.json")
}

/// A program of Rustudio and the Windows session it runs in.
struct Open {
    session: u32,
    window: bool,
}

/// Programs of the person that run from this folder.
fn open(folder: &Path) -> Vec<Open> {
    let programs = process::running_from(folder).into_iter().filter_map(|(pid, path)| {
        let name = path.file_name()?.to_str()?;
        let window = name.eq_ignore_ascii_case(APP);
        let session = process::session(pid);
        (session != 0 && (window || name.eq_ignore_ascii_case(AGENT))).then_some(Open { session, window })
    });
    programs.collect()
}

/// Ends every program of a folder: the agents politely, then all the others.
fn stop(folder: &Path, spare: Option<u32>) -> io::Result<()> {
    for program in open(folder).iter().filter(|p| !p.window) {
        let quit = Numbered { n: 0, request: Request::Do(Order::Quit) };
        if let (Ok(pipe), Ok(line)) = (
            Pipe::connect(&agent_pipe(program.session), Duration::from_millis(500)),
            serde_json::to_string(&quit),
        ) {
            let _ = pipe.send(&line);
            // The connection ends with the agent.
            let _ = pipe.within(Duration::from_secs(3)).lines(MAX_LINE).last();
        }
    }
    for name in [SERVICE, legacy::SERVICE] {
        if service::exists(name) {
            service::end(name, Duration::from_secs(20))?;
        }
    }
    let me = std::process::id();
    for (pid, _) in process::running_from(folder) {
        if pid != me && Some(pid) != spare {
            process::stop(pid)?;
        }
    }
    Ok(())
}

fn run_engine(folder: &Path, command: &str) -> Result<(), Failure> {
    let status =
        Command::new(folder.join(ENGINE)).arg(command).creation_flags(CREATE_NO_WINDOW.0).status()?;
    Failure::from_code(status.code().unwrap_or(1) as u32).map_or(Ok(()), Err)
}

/// Makes Windows know the version of this folder: service, effects, shortcut, installed programs.
pub fn settle(folder: &Path) -> Result<(), Failure> {
    service::install(&Definition {
        name: SERVICE,
        title: TITLE,
        description: "Installs the audio effect of Rustudio and its updates. Runs only when needed.",
        program: &folder.join(ENGINE),
        arguments: "service",
        access: SERVICE_ACCESS,
    })?;
    // A computer without sound, or a driver in trouble, must not prevent an installation.
    match Devices::new().map_err(io::Error::from).and_then(|devices| effect::repair(&devices, folder)) {
        Ok(repaired) if !repaired.is_empty() => log!("effect renewed on {}", repaired.join(", ")),
        Ok(_) => {}
        Err(e) => log!("effects not renewed: {e}"),
    }
    payload::clean(folder);
    shell::shortcut(&shortcut(), &folder.join(APP), "", "Rustudio")?;
    declare(folder)?;
    Ok(())
}

fn shortcut() -> PathBuf {
    let base =
        std::env::var_os("ProgramData").map_or_else(|| PathBuf::from(r"C:\ProgramData"), PathBuf::from);
    base.join(r"Microsoft\Windows\Start Menu\Programs\Rustudio.lnk")
}

/// Adds Rustudio to the installed programs Windows shows in its settings.
fn declare(folder: &Path) -> io::Result<()> {
    let manifest = Manifest::read(folder)?;
    let app = folder.join(APP);
    let size: u64 =
        manifest.files.keys().filter_map(|n| Some(fs::metadata(folder.join(n)).ok()?.len())).sum();
    let key = RegKey::predef(HKEY_LOCAL_MACHINE).create_subkey(UNINSTALL)?.0;
    for (name, value) in [
        ("DisplayName", "Rustudio".to_owned()),
        ("DisplayVersion", manifest.version),
        ("Publisher", "Rustudio".to_owned()),
        ("DisplayIcon", app.display().to_string()),
        ("InstallLocation", folder.display().to_string()),
        ("URLInfoAbout", env!("CARGO_PKG_REPOSITORY").to_owned()),
        ("UninstallString", format!("\"{}\" --uninstall", app.display())),
        ("QuietUninstallString", format!("\"{}\" --uninstall --silent", app.display())),
    ] {
        key.set_value(name, &value)?;
    }
    for name in ["NoModify", "NoRepair"] {
        key.set_value(name, &1u32)?;
    }
    key.set_value("EstimatedSize", &((size / 1_024) as u32))?;
    let _ = key.delete_value("InstalledFor");
    Ok(())
}

/// Checks that the service of this version answers.
fn check_service(version: &str) -> Result<(), Failure> {
    let question = serde_json::to_string(&EngineRequest::Hello).map_err(io::Error::from)?;
    let mut answer = None;
    service::ask(SERVICE, ENGINE_PIPE, &question, Duration::from_secs(20), |line| {
        answer = serde_json::from_str(&line).ok();
        false
    })?;
    match answer {
        Some(EngineReply::Hello { version: v }) if v == version => Ok(()),
        _ => Err(Failure::NoEngine),
    }
}

/// Opens again what ran before, in each session, and checks that the agents answer. An agent of the
/// `previous` version may speak as it did then: it only has to be there.
fn reopen(folder: &Path, open: &[Open], previous: bool) -> Result<(), Failure> {
    let mut sessions: Vec<u32> = open.iter().map(|p| p.session).collect();
    sessions.sort_unstable();
    sessions.dedup();
    for session in sessions {
        let agent = process::start_for_user(session, &folder.join(AGENT), "")?;
        let start = Instant::now();
        let pipe = loop {
            match Pipe::connect(&agent_pipe(session), Duration::from_millis(500)) {
                Ok(pipe) => break pipe,
                // No need to wait for a program that is already over.
                Err(e) if process::wait(agent, Duration::ZERO) || start.elapsed().as_secs() > 45 => {
                    return Err(e.into());
                }
                Err(_) => {}
            }
        };
        let hello = Numbered { n: 0, request: Request::Hello { version: VERSION } };
        pipe.send(&serde_json::to_string(&hello).map_err(io::Error::from)?)?;
        let pipe = pipe.within(Duration::from_secs(20));
        let answer = pipe.lines(MAX_LINE).next().and_then(|line| serde_json::from_str(&line).ok());
        if !matches!(answer, Some(Event::Hello { version }) if previous || version == VERSION) {
            return Err(Failure::Other("the agent does not answer".into()));
        }
        if open.iter().any(|p| p.session == session && p.window) {
            process::start_for_user(session, &folder.join(APP), "--again")?;
        }
    }
    Ok(())
}

/// True for the LocalSystem account, the only one that may start programs for somebody else.
fn is_windows() -> bool {
    security::user_sid().is_ok_and(|sid| sid == "S-1-5-18")
}

/// Installs the version of `from` in `to`. If it does not work there, puts everything back.
pub fn install(from: &Path, to: &Path) -> Result<(), Failure> {
    let manifest = Manifest::read(from).map_err(|_| Failure::Altered)?;
    manifest.check(from)?;
    let before = Manifest::read(to).ok();
    let was = before.as_ref().map_or("nothing", |m| m.version.as_str());
    log!("installing {} over {was}", manifest.version);
    let open = if is_windows() { open(to) } else { Vec::new() };
    stop(to, None)?;
    let mut swap = Swap::begin(to)?;
    let result =
        swap.place(from, &manifest).map_err(Failure::from).and_then(|()| run_engine(to, "settle")).and_then(
            |()| {
                check_service(&manifest.version).and_then(|()| reopen(to, &open, false)).map_err(|e| {
                    log!("{} does not answer: {e:?}", manifest.version);
                    Failure::DoesNotStart
                })
            },
        );
    match result {
        Ok(()) => {
            legacy::clean(to);
            swap.confirm();
            let _ = fs::remove_file(report(to));
            log!("{} installed", manifest.version);
            Ok(())
        }
        Err(e) => {
            log!("{} is not installed, going back: {e:?}", manifest.version);
            if let Err(e) = stop(to, None) {
                log!("programs still open: {e}");
            }
            swap.undo();
            let time = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let text = serde_json::json!({ "version": manifest.version, "time": time, "failure": e });
            let _ = fs::write(report(to), text.to_string());
            if let Err(e) = go_back(to, before.as_ref(), &open) {
                log!("the previous version does not start: {e:?}");
            }
            Err(e)
        }
    }
}

/// Starts the previous version again, once its files are back. Whatever goes wrong on the way, the
/// person has to find their programs again.
fn go_back(folder: &Path, before: Option<&Manifest>, open: &[Open]) -> Result<(), Failure> {
    match before {
        None => {
            remove(folder)?;
            files::discard_folder(folder);
            Ok(())
        }
        Some(_) if folder.join(AGENT).is_file() => {
            let settled = run_engine(folder, "settle");
            reopen(folder, open, true).and(settled)
        }
        Some(_) => {
            // Rustudio 6 has its own service.
            let removed = service::delete(SERVICE);
            legacy::start(folder, open.iter().map(|p| p.session))?;
            Ok(removed?)
        }
    }
}

/// Takes Rustudio out of Windows. Its files stay.
fn remove(folder: &Path) -> Result<(), Failure> {
    // First of all: without its file, an effect left in place would silence a device.
    let devices = Devices::new().map_err(io::Error::from)?;
    effect::detach_all(&devices)?;
    service::delete(SERVICE)?;
    let _ = fs::remove_file(shortcut());
    let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
    for key in [UNINSTALL, r"SOFTWARE\Rustudio"] {
        let _ = machine.delete_subkey_all(key);
    }
    startup(None);
    let _ = fs::remove_dir_all(rustudio_link::folder());
    log!("Rustudio removed from {}", folder.display());
    Ok(())
}

/// Changes the program started with the session, for the accounts that had asked for one.
pub fn startup(program: Option<&Path>) {
    let users = RegKey::predef(HKEY_USERS);
    for sid in users.enum_keys().flatten().filter(|s| s.starts_with("S-1-5-21-") && !s.ends_with("_Classes"))
    {
        let Ok(run) = users.open_subkey_with_flags(format!(r"{sid}\{RUN}"), KEY_READ | KEY_WRITE) else {
            continue;
        };
        if run.get_raw_value(STARTUP).is_ok() {
            let _ = match program {
                Some(path) => run.set_value(STARTUP, &format!("\"{}\"", path.display())),
                None => run.delete_value(STARTUP),
            };
        }
    }
}

/// Uninstalls everything but the settings of the person. `spare` is the window that shows the
/// uninstallation. `purge` also deletes what Rustudio 6 kept for the whole computer.
pub fn uninstall(folder: &Path, spare: Option<u32>, purge: bool) -> Result<(), Failure> {
    stop(folder, spare)?;
    remove(folder)?;
    if purge && let Some(data) = rustudio_link::folder().parent() {
        let _ = fs::remove_dir_all(data);
    }
    files::discard_folder(folder);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_service_can_be_created_next_to_the_one_of_version_6() {
        for name in [SERVICE, TITLE] {
            assert!(!name.eq_ignore_ascii_case(legacy::SERVICE), "Windows refuses the same name twice");
        }
    }
}
