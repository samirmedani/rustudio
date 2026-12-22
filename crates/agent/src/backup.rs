//! Everything a person has set, in one file: settings and sounds.

use rustudio_core::protocol::Failure;
use rustudio_core::store::FILE;
use rustudio_core::{Settings, archive, store};
use std::fs::{self, File};
use std::path::{Path, PathBuf};

/// Largest backup accepted once unpacked: a soundboard full of long sounds.
const LIMIT: u64 = 4 << 30;

pub fn export(settings: &Settings, sounds: &Path, to: &Path) -> Result<(), Failure> {
    let mut name = to.file_name().unwrap_or_default().to_owned();
    name.push(".part");
    let part = to.with_file_name(name);
    let list = std::env::temp_dir().join(format!("rustudio-{}.json", std::process::id()));
    fs::write(&list, serde_json::to_vec_pretty(settings).map_err(std::io::Error::from)?)?;
    let pads = settings.sounds.pads.iter().map(|p| (p.file.as_str(), sounds.join(&p.file)));
    let mut files: Vec<(&str, PathBuf)> = pads.filter(|(_, path)| path.exists()).collect();
    files.push((FILE, list.clone()));
    // Two pads can share a sound.
    files.sort();
    files.dedup();
    let packed = File::create(&part)
        .and_then(|out| archive::pack(out, files.iter().map(|(name, path)| (*name, path.as_path()))))
        .and_then(|()| fs::rename(&part, to));
    let _ = fs::remove_file(list);
    packed.map_err(|e| {
        let _ = fs::remove_file(&part);
        e.into()
    })
}

/// Reads a backup and puts its sounds with the others. Nothing changes if it is not a good one.
pub fn import(from: &Path, sounds: &Path) -> Result<Settings, Failure> {
    let work = sounds.with_file_name("import");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work)?;
    fs::create_dir_all(sounds)?;
    let result = unpack(from, sounds, &work);
    let _ = fs::remove_dir_all(&work);
    result
}

fn unpack(from: &Path, sounds: &Path, work: &Path) -> Result<Settings, Failure> {
    archive::unpack(File::open(from)?, work, LIMIT).map_err(|e| match Failure::from(e) {
        Failure::NoSpace => Failure::NoSpace,
        _ => Failure::NotABackup,
    })?;
    let text = fs::read(work.join(FILE)).map_err(|_| Failure::NotABackup)?;
    let mut settings = serde_json::from_slice::<Settings>(&text).map_err(|_| Failure::NotABackup)?.repaired();
    let stamp = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_millis());
    for (i, pad) in settings.sounds.pads.iter_mut().enumerate() {
        // A new name: the sounds already there may have the same one.
        let name = format!("sound-{stamp}-{i}.wav");
        if fs::copy(work.join(&pad.file), sounds.join(&name)).is_ok() {
            pad.file = name;
        } else {
            pad.file.clear();
        }
    }
    Ok(settings.repaired())
}

/// Deletes the sounds no pad uses any more. Only when the program starts: later, a sound that has
/// just been copied may not have its pad yet.
pub fn tidy(settings: &Settings, sounds: &Path) {
    let used =
        |path: &Path| settings.sounds.pads.iter().any(|p| path.file_name().is_some_and(|n| *n == *p.file));
    for entry in fs::read_dir(sounds).into_iter().flatten().flatten() {
        if !used(&entry.path()) {
            let _ = fs::remove_file(entry.path());
        }
    }
    let _ = fs::remove_file(sounds.with_file_name(format!("{}.new", store::FILE)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustudio_core::settings::Pad;

    #[test]
    fn a_backup_brings_everything_back() {
        let dir = std::env::temp_dir().join(format!("rustudio-backup-{}", std::process::id()));
        let sounds = dir.join("sounds");
        fs::create_dir_all(&sounds).unwrap();
        fs::write(sounds.join("a.wav"), b"sound").unwrap();
        let mut s = Settings::default();
        s.sounds.pads = vec![
            Pad { id: 1, name: "Bell".into(), file: "a.wav".into(), ..Pad::default() },
            Pad { id: 2, file: "lost.wav".into(), ..Pad::default() },
        ];
        let file = dir.join("mine.rustudio");
        export(&s, &sounds, &file).unwrap();
        let back = import(&file, &sounds).unwrap();
        assert_eq!(back.sounds.pads.len(), 1, "a pad without its sound is of no use");
        let pad = &back.sounds.pads[0];
        assert!(pad.name == "Bell" && pad.file != "a.wav");
        assert_eq!(fs::read(sounds.join(&pad.file)).unwrap(), b"sound");

        tidy(&back, &sounds);
        assert!(!sounds.join("a.wav").exists() && sounds.join(&pad.file).exists());
        fs::write(&file, b"something else").unwrap();
        assert_eq!(import(&file, &sounds), Err(Failure::NotABackup));
        assert!(!dir.join("import").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
