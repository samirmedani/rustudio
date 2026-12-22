//! Everything that concerns Rustudio 6: being installed by its updater, and removing what it left
//! in Windows. Its settings stay where they are: the window reads them at the first start.

use crate::files::discard_folder;
use crate::{effect, install};
use rustudio_audio::Devices;
use rustudio_core::protocol::{AGENT, APP, Failure};
use rustudio_core::store;
use rustudio_system::{log, process, service};
use serde::Deserialize;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{fs, io};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// Its service, always running.
pub const SERVICE: &str = "Rustudio";
const TASKS: [&str; 3] = ["Rustudio Update", "Rustudio (relance)", "Rustudio (premier lancement)"];

/// What its updater prepares before it starts the new version as « apply-update ».
#[derive(Deserialize)]
struct Plan {
    to: PathBuf,
    version: String,
    from_version: String,
    data_dir: PathBuf,
}

/// Folder where its updater works.
pub fn work() -> PathBuf {
    rustudio_link::folder().with_file_name("update")
}

/// Installs this version at the request of Rustudio 6. `from` is the folder of this program.
pub fn apply_update(from: &Path) -> Result<(), Failure> {
    let plan = fs::read(from.with_file_name("plan.json"))?;
    let plan: Plan = serde_json::from_slice(&plan).map_err(io::Error::from)?;
    crate::open_log(&plan.to);
    let result = install::install(from, &plan.to);
    if let Err(e) = &result {
        // It is back in place and reads this file to say what happened.
        let time = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0., |d| d.as_secs_f64());
        let text = serde_json::json!({
            "ok": false, "version": plan.version, "from_version": plan.from_version, "t": time,
            "error": e.message(),
        });
        let _ = fs::write(plan.data_dir.join("update").join("result.json"), text.to_string());
    }
    result
}

/// Starts Rustudio 6 again when this version did not work.
pub fn start(folder: &Path, sessions: impl Iterator<Item = u32>) -> Result<(), Failure> {
    service::start(SERVICE)?;
    for session in sessions {
        process::start_for_user(session, &folder.join(APP), "--tray")?;
    }
    Ok(())
}

/// Removes what Rustudio 6 added to Windows. Each step stands alone: one that fails is only noted.
pub fn clean(folder: &Path) {
    if !service::exists(SERVICE) {
        return;
    }
    log!("removing what Rustudio 6 left");
    let step = |what: &str, result: io::Result<()>| {
        if let Err(e) = result {
            log!("{what}: {e}");
        }
    };
    step(
        "microphone effect",
        Devices::new().map_err(io::Error::from).and_then(|devices| effect::detach_old(&devices)),
    );
    step("Equalizer APO", equalizer_apo());
    for task in TASKS {
        let _ = Command::new("schtasks")
            .args(["/delete", "/f", "/tn", task])
            .creation_flags(CREATE_NO_WINDOW.0)
            .output();
    }
    install::startup(Some(&folder.join(AGENT)));
    discard_folder(&folder.join("backup"));
    // Last: its presence means that the rest is still to be done.
    step("service", service::end(SERVICE, Duration::from_secs(20)).and_then(|()| service::delete(SERVICE)));
}

/// Files Rustudio 6 wrote for Equalizer APO.
const EQUALIZER_FILES: [&str; 3] = ["rustudio.txt", "rustudio-micro.txt", "rustudio-micro-voix.txt"];

/// Takes the settings of Rustudio 6 out of Equalizer APO, which would otherwise be added to those
/// of this version. Whatever the person had before comes back.
fn equalizer_apo() -> io::Result<()> {
    let base =
        std::env::var_os("ProgramW6432").map_or_else(|| PathBuf::from(r"C:\Program Files"), PathBuf::from);
    release_equalizer(&base.join("EqualizerAPO").join("config"))
}

fn release_equalizer(folder: &Path) -> io::Result<()> {
    let file = folder.join("config.txt");
    let text = match fs::read(&file) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let ours = |line: &str| {
        line.strip_prefix("Include:").is_some_and(|name| EQUALIZER_FILES.contains(&name.trim()))
            || line.starts_with("# Gere par Rustudio")
            || line.starts_with("# Configuration precedente :")
    };
    if text.lines().any(|l| ours(l.trim_start_matches('\u{feff}').trim())) {
        let saved = text.lines().find_map(|l| l.strip_prefix("# Configuration precedente :")).map(str::trim);
        let saved = saved.filter(|name| rustudio_core::archive::is_plain(name));
        let rest: Vec<&str> =
            text.lines().filter(|l| !ours(l.trim_start_matches('\u{feff}').trim())).collect();
        let empty = rest.iter().all(|l| l.trim().is_empty());
        match saved.map(|name| fs::read(folder.join(name))) {
            Some(Ok(before)) if empty => store::replace(&file, &before)?,
            _ => store::replace(&file, (rest.join("\r\n") + "\r\n").as_bytes())?,
        }
    }
    for name in EQUALIZER_FILES {
        let _ = fs::remove_file(folder.join(name));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rustudio-legacy-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_configuration_of_before_comes_back() {
        let dir = folder("before");
        fs::write(dir.join("mine.txt"), "Preamp: -6 dB\n").unwrap();
        fs::write(
            dir.join("config.txt"),
            "# Gere par Rustudio (pages Casque et Micro de l'appli).\n# Configuration precedente : mine.txt\n\
             Include: rustudio.txt\nInclude: rustudio-micro.txt\nInclude: rustudio-micro-voix.txt\n",
        )
        .unwrap();
        fs::write(dir.join("rustudio.txt"), "x").unwrap();
        release_equalizer(&dir).unwrap();
        assert_eq!(fs::read_to_string(dir.join("config.txt")).unwrap(), "Preamp: -6 dB\n");
        assert!(!dir.join("rustudio.txt").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lines_of_the_person_are_kept() {
        let dir = folder("lines");
        release_equalizer(&dir).unwrap();
        fs::write(
            dir.join("config.txt"),
            "Include: example.txt\r\nInclude: rustudio.txt\r\nPreamp: -2 dB\r\n",
        )
        .unwrap();
        release_equalizer(&dir).unwrap();
        let text = fs::read_to_string(dir.join("config.txt")).unwrap();
        assert_eq!(text, "Include: example.txt\r\nPreamp: -2 dB\r\n");
        release_equalizer(&dir).unwrap();
        assert_eq!(fs::read_to_string(dir.join("config.txt")).unwrap(), text, "nothing left to do");
        fs::remove_dir_all(dir).unwrap();
    }
}
