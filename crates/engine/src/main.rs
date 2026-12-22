//! Service of Rustudio. It only runs when something needs the rights of Windows: putting the audio
//! effect on a device, repairing it, installing a version or removing it.
#![cfg(windows)]
#![windows_subsystem = "windows"]

mod download;
mod effect;
mod files;
mod install;
mod legacy;
mod live;
mod payload;
mod privilege;
mod registry;
mod server;

use rustudio_audio::Devices;
use rustudio_audio::Flow;
use rustudio_audio::com::Com;
use rustudio_core::protocol::Failure;
use rustudio_system::log;
use rustudio_system::shell::{self, Place};
use std::io;
use std::path::{Path, PathBuf};

/// Folder of this program.
fn folder() -> PathBuf {
    let program = std::env::current_exe().unwrap_or_default();
    program.parent().map(Path::to_path_buf).unwrap_or_default()
}

/// The journal lives next to the programs, where only administrators can write: a program of the
/// person cannot turn it into a trap for the service.
fn open_log(folder: &Path) {
    log::open(&folder.join("Logs").join("engine.log"));
}

const HELP: &str = "\
rustudio-engine attach output|input {device}   puts the effect on a device
rustudio-engine detach output|input {device}   gives the device back to Windows
rustudio-engine repair                         puts back what Windows has undone
rustudio-engine status                         lists the devices with the effect
rustudio-engine install <folder>               installs the version next to this program
rustudio-engine uninstall [--purge] [--spare <process>]";

fn run(arguments: &[String]) -> Result<(), Failure> {
    let _com = Com::new();
    let folder = folder();
    let devices = || Devices::new().map_err(io::Error::from);
    let target = || match (arguments.get(1).map(String::as_str), arguments.get(2)) {
        (Some("output"), Some(guid)) => Ok((Flow::Output, guid)),
        (Some("input"), Some(guid)) => Ok((Flow::Input, guid)),
        _ => Err(Failure::Other(HELP.to_owned())),
    };
    match arguments.first().map(String::as_str) {
        Some("attach") => {
            let (flow, guid) = target()?;
            effect::attach(&devices()?, &folder, flow, guid)?;
        }
        Some("detach") => {
            let (flow, guid) = target()?;
            effect::detach(&devices()?, flow, guid)?;
        }
        Some("repair") => println!("{:?}", effect::repair(&devices()?, &folder)?),
        Some("status") => {
            for device in effect::state(&folder, &[])? {
                println!("{device:?}");
            }
        }
        Some("settle") => {
            open_log(&folder);
            install::settle(&folder)?;
        }
        Some("install") => {
            let to = PathBuf::from(arguments.get(1).ok_or_else(|| Failure::Other(HELP.to_owned()))?);
            open_log(&to);
            install::install(&folder, &to)?;
        }
        Some("uninstall") => {
            let after = |name: &str| arguments.iter().skip_while(|a| *a != name).nth(1);
            let spare = after("--spare").and_then(|pid| pid.parse().ok());
            install::uninstall(&folder, spare, arguments.iter().any(|a| a == "--purge"))?;
        }
        Some("apply-update") => legacy::apply_update(&folder)?,
        _ => return Err(Failure::Other(HELP.to_owned())),
    }
    Ok(())
}

/// Any program of the person can change the environment an elevated program receives: the folders it
/// leads to are asked from Windows itself.
fn trust_windows_only() {
    for (name, place) in [
        ("ProgramData", Place::ProgramData),
        ("ProgramW6432", Place::ProgramFiles),
        ("SystemRoot", Place::Windows),
    ] {
        // Nothing else runs yet.
        unsafe { std::env::set_var(name, shell::place(place)) };
    }
}

fn main() {
    trust_windows_only();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.first().is_some_and(|a| a == "service") {
        if let Err(e) = rustudio_system::service::run(server::serve) {
            eprintln!("{e}");
        }
        return;
    }
    if let Err(failure) = run(&arguments) {
        log::write(&failure.message());
        std::process::exit(failure.code());
    }
}
