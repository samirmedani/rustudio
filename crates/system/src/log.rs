//! Journal of a program: a small file, and the one before it.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use windows::Win32::System::SystemInformation::GetLocalTime;

static FILE: OnceLock<PathBuf> = OnceLock::new();
const LIMIT: u64 = 256 << 10;

/// Chooses the file of this program, such as « engine.log ».
pub fn open(file: &Path) {
    let _ = file.parent().map(std::fs::create_dir_all);
    if std::fs::metadata(file).is_ok_and(|m| m.len() > LIMIT) {
        let _ = std::fs::rename(file, file.with_extension("previous.log"));
    }
    let _ = FILE.set(file.to_path_buf());
}

/// Date and time of this place, as Windows shows them.
fn now() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

pub fn write(text: &str) {
    println!("{text}");
    let Some(path) = FILE.get() else { return };
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{} {text}", now());
    }
}

/// Writes a line in the journal, with the date.
#[macro_export]
macro_rules! log {
    ($($text:tt)*) => { $crate::log::write(&format!($($text)*)) };
}
