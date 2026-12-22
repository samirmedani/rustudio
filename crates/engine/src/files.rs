//! The files of a version: their list, their check, and their exchange with the previous ones.

use crate::payload::digest;
use rustudio_core::archive::is_plain;
use rustudio_core::protocol::Failure;
use rustudio_system::log;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

pub const MANIFEST: &str = "manifest.json";
/// Only there so that Rustudio 6 accepts the archive. Never installed.
const FOR_VERSION_6: &str = "rustudio_micro_apo.dll";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: String,
    /// SHA-256 of each file.
    pub files: BTreeMap<String, String>,
}

impl Manifest {
    pub fn read(folder: &Path) -> io::Result<Self> {
        let manifest: Self = serde_json::from_slice(&fs::read(folder.join(MANIFEST))?)?;
        if manifest.files.is_empty() || !manifest.files.keys().all(|n| is_plain(n)) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(manifest)
    }

    /// Compares every file with its digest.
    pub fn check(&self, folder: &Path) -> Result<(), Failure> {
        let right = |(name, wanted): (&String, &String)| {
            fs::read(folder.join(name)).is_ok_and(|bytes| digest(&bytes).eq_ignore_ascii_case(wanted))
        };
        if self.files.iter().all(right) { Ok(()) } else { Err(Failure::Altered) }
    }

    fn names(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str).chain([MANIFEST])
    }

    /// Files to put in place.
    fn installed(&self) -> impl Iterator<Item = &str> {
        self.names().filter(|n| *n != FOR_VERSION_6)
    }
}

/// Exchange of files that can be undone until it is confirmed.
pub struct Swap {
    to: PathBuf,
    aside: PathBuf,
    /// Files put aside, then files put in place.
    old: Vec<String>,
    new: Vec<String>,
}

impl Swap {
    pub fn begin(to: &Path) -> io::Result<Self> {
        let aside = to.join("Update").join("previous");
        if aside.exists() {
            fs::remove_dir_all(&aside)?;
        }
        fs::create_dir_all(&aside)?;
        Ok(Self { to: to.to_path_buf(), aside, old: Vec::new(), new: Vec::new() })
    }

    /// Puts the version of `from` in place of the current one.
    pub fn place(&mut self, from: &Path, manifest: &Manifest) -> io::Result<()> {
        let current = Manifest::read(&self.to).unwrap_or_default();
        let mut names: Vec<&str> = current.names().chain(manifest.names()).collect();
        names.sort_unstable();
        names.dedup();
        for name in names {
            let file = self.to.join(name);
            if file.is_file() {
                // A running program can be moved, even if it cannot be replaced.
                fs::rename(&file, self.aside.join(name))?;
                self.old.push(name.to_owned());
            }
        }
        for name in manifest.installed() {
            self.new.push(name.to_owned());
            let file = self.to.join(name);
            fs::copy(from.join(name), &file)?;
            // A power cut must not leave an empty file behind.
            fs::File::options().write(true).open(file)?.sync_all()?;
        }
        Ok(())
    }

    /// Puts the previous version back.
    pub fn undo(&self) {
        for name in &self.new {
            let file = self.to.join(name);
            if fs::remove_file(&file).is_err() && file.exists() {
                discard(&file);
            }
        }
        for name in &self.old {
            if let Err(e) = fs::rename(self.aside.join(name), self.to.join(name)) {
                log!("{name} could not be put back: {e}");
            }
        }
        let _ = fs::remove_dir_all(&self.aside);
    }

    /// The new version works: the previous one can go.
    pub fn confirm(self) {
        for name in &self.old {
            discard(&self.aside.join(name));
        }
        let _ = fs::remove_dir_all(&self.aside);
    }
}

/// Deletes a file. One that Windows still uses leaves the folder at once, and disappears at the
/// next restart.
pub fn discard(file: &Path) {
    if fs::remove_file(file).is_ok() || !file.exists() {
        return;
    }
    use windows::Win32::Storage::FileSystem::{MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW};
    use windows::core::HSTRING;
    let root = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let target =
        (0..100).map(|i| root.join("Temp").join(format!("rustudio-{}-{i}-{name}.old", std::process::id())));
    let place = target.into_iter().find(|t| fs::rename(file, t).is_ok());
    let last = place.as_deref().unwrap_or(file);
    let _ = unsafe { MoveFileExW(&HSTRING::from(last.as_os_str()), None, MOVEFILE_DELAY_UNTIL_REBOOT) };
}

/// Deletes a folder and everything in it, open files included.
pub fn discard_folder(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        // Links are removed, never followed.
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => discard_folder(&entry.path()),
            Ok(kind) if kind.is_symlink() => {
                let _ = fs::remove_dir(entry.path()).or_else(|_| fs::remove_file(entry.path()));
            }
            _ => discard(&entry.path()),
        }
    }
    let _ = fs::remove_dir(folder);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(folder: &Path, version: &str, files: &[(&str, &str)]) {
        fs::create_dir_all(folder).unwrap();
        let mut manifest = Manifest { version: version.into(), files: BTreeMap::new() };
        for (name, content) in files {
            fs::write(folder.join(name), content).unwrap();
            manifest.files.insert((*name).into(), digest(content.as_bytes()));
        }
        fs::write(folder.join(MANIFEST), serde_json::to_vec(&manifest).unwrap()).unwrap();
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rustudio-files-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn read(path: PathBuf) -> Option<String> {
        fs::read_to_string(path).ok()
    }

    #[test]
    fn a_version_replaces_another_and_can_be_undone() {
        let dir = folder("swap");
        let (from, to) = (dir.join("new"), dir.join("to"));
        version(&to, "7.0.0", &[("a.exe", "old a"), ("gone.dll", "old")]);
        fs::write(to.join("kept.txt"), "mine").unwrap();
        version(&from, "7.1.0", &[("a.exe", "new a"), ("b.dll", "new b")]);
        let manifest = Manifest::read(&from).unwrap();
        assert_eq!(manifest.check(&from), Ok(()));

        let mut swap = Swap::begin(&to).unwrap();
        swap.place(&from, &manifest).unwrap();
        assert_eq!(read(to.join("a.exe")).as_deref(), Some("new a"));
        assert_eq!(read(to.join("gone.dll")), None);
        assert_eq!(Manifest::read(&to).unwrap().version, "7.1.0");
        swap.undo();
        assert_eq!(read(to.join("a.exe")).as_deref(), Some("old a"));
        assert_eq!(read(to.join("gone.dll")).as_deref(), Some("old"));
        assert_eq!(read(to.join("b.dll")), None);
        assert_eq!(Manifest::read(&to).unwrap().version, "7.0.0");

        let mut swap = Swap::begin(&to).unwrap();
        swap.place(&from, &manifest).unwrap();
        swap.confirm();
        assert_eq!(read(to.join("b.dll")).as_deref(), Some("new b"));
        assert_eq!(read(to.join("kept.txt")).as_deref(), Some("mine"));
        assert!(!to.join("Update").join("previous").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_incomplete_version_puts_the_old_one_back() {
        let dir = folder("incomplete");
        let (from, to) = (dir.join("new"), dir.join("to"));
        version(&to, "7.0.0", &[("a.exe", "old a")]);
        version(&from, "7.1.0", &[("a.exe", "new a"), ("b.dll", "new b")]);
        let manifest = Manifest::read(&from).unwrap();
        fs::remove_file(from.join("b.dll")).unwrap();
        assert_eq!(manifest.check(&from), Err(Failure::Altered));
        let mut swap = Swap::begin(&to).unwrap();
        assert!(swap.place(&from, &manifest).is_err());
        swap.undo();
        assert_eq!(read(to.join("a.exe")).as_deref(), Some("old a"));
        assert_eq!(read(to.join("b.dll")), None);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_folder_goes_with_its_content() {
        let dir = folder("discard");
        fs::create_dir_all(dir.join("a/b")).unwrap();
        fs::write(dir.join("a/b/c.txt"), "x").unwrap();
        discard_folder(&dir);
        assert!(!dir.exists());
    }
}
