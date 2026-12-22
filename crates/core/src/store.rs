//! Reads and writes the settings file. A power cut never costs more than the last change: the
//! file is replaced in one go, and the previous good one stays next to it.

use crate::settings::Settings;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const FILE: &str = "settings.json";
const PREVIOUS: &str = "settings.previous.json";
const DAMAGED: &str = "settings.damaged.json";

/// Where the settings came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    File,
    /// First start.
    New,
    /// The file was unreadable: the previous one was used, or the defaults.
    Recovered,
}

pub struct Store {
    folder: PathBuf,
}

fn read(path: &Path) -> io::Result<Settings> {
    let settings: Settings = serde_json::from_slice(&fs::read(path)?)?;
    Ok(settings.repaired())
}

impl Store {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into() }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn load(&self) -> (Settings, Origin) {
        let file = self.folder.join(FILE);
        match read(&file) {
            Ok(settings) => {
                let _ = fs::copy(&file, self.folder.join(PREVIOUS));
                (settings, Origin::File)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound && !self.folder.join(PREVIOUS).exists() => {
                (Settings::default(), Origin::New)
            }
            Err(_) => {
                // Kept aside: a person may want to save something from it.
                let _ = fs::rename(&file, self.folder.join(DAMAGED));
                (read(&self.folder.join(PREVIOUS)).unwrap_or_default(), Origin::Recovered)
            }
        }
    }

    pub fn save(&self, settings: &Settings) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        replace(&self.folder.join(FILE), &serde_json::to_vec_pretty(settings)?)
    }
}

/// Writes a file next to its destination, then puts it in place.
pub fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".new");
    let part = path.with_file_name(name);
    let mut file = File::create(&part)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&part, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rustudio-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn settings_come_back_as_they_were() {
        let store = Store::new(folder("back"));
        assert_eq!(store.load(), (Settings::default(), Origin::New));
        let mut s = Settings::default();
        s.general.welcomed = true;
        store.save(&s).unwrap();
        assert_eq!(store.load(), (s, Origin::File));
        fs::remove_dir_all(store.folder()).unwrap();
    }

    #[test]
    fn a_broken_file_falls_back_to_the_previous_one() {
        let store = Store::new(folder("broken"));
        let mut s = Settings::default();
        s.sounds.volume = 0.25;
        store.save(&s).unwrap();
        store.load();
        fs::write(store.folder().join(FILE), b"{\"version\":1,\"prof").unwrap();
        assert_eq!(store.load(), (s.clone(), Origin::Recovered));
        assert!(store.folder().join(DAMAGED).exists());
        fs::remove_file(store.folder().join(FILE)).ok();
        assert_eq!(store.load(), (s, Origin::Recovered), "a missing file too");
        fs::remove_dir_all(store.folder()).unwrap();
    }
}
