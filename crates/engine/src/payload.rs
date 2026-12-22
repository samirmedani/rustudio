//! The audio effect of this installation. Windows keeps an effect open as long as sound plays, so
//! each version lives in its own folder, named after its content, and can always be replaced.

use sha2::{Digest, Sha256};
use std::io;
use std::path::{Path, PathBuf};

pub const EFFECT: &str = "rustudio_apo.dll";
const COPIES: &str = "Audio";

pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// One version of the effect: its file and its COM identifier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effect {
    pub class: String,
    pub dll: PathBuf,
}

/// Copy of the effect Windows has to load, made when it is missing.
pub fn effect(folder: &Path) -> io::Result<Effect> {
    let bytes = std::fs::read(folder.join(EFFECT))?;
    let digest = digest(&bytes);
    let dir = folder.join(COPIES).join(&digest[..16]);
    let file = dir.join(EFFECT);
    let effect = Effect { class: rustudio_link::class_of(&digest), dll: file.clone() };
    if !std::fs::read(&file).is_ok_and(|b| b == bytes) {
        std::fs::create_dir_all(&dir)?;
        // Windows never sees a half-written file.
        rustudio_core::store::replace(&file, &bytes)?;
    }
    Ok(effect)
}

/// Removes the copies Windows does not use any more, those of Rustudio 6 included.
pub fn clean(folder: &Path) {
    let Ok(current) = effect(folder) else { return };
    for entry in std::fs::read_dir(folder.join(COPIES)).into_iter().flatten().flatten() {
        if !current.dll.starts_with(entry.path()) {
            // A file still open in Windows resists: it goes next time.
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}
