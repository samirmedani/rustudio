//! What Rustudio needs from Windows apart from audio. Each module is small and stands alone.
#![cfg(windows)]

pub mod desktop;
pub mod http;
pub mod log;
pub mod pipe;
pub mod process;
pub mod security;
pub mod service;
pub mod shell;
pub mod sound;
pub mod user;

/// Turns a Windows error into the one of the standard library, which then knows its kind.
pub fn os(error: windows::core::Error) -> std::io::Error {
    let code = windows::Win32::Foundation::WIN32_ERROR::from_error(&error);
    std::io::Error::from_raw_os_error(code.map_or(error.code().0, |c| c.0 as i32))
}

/// Version of Windows, as in « 26H1, 28000.3501 ».
pub fn windows_version() -> String {
    let key = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let Ok(key) = key else { return String::new() };
    let text = |name| key.get_value::<String, _>(name).unwrap_or_default();
    let patch = key.get_value::<u32, _>("UBR").unwrap_or_default();
    format!("{}, {}.{patch}", text("DisplayVersion"), text("CurrentBuildNumber"))
}

/// Text for a function that keeps the pointer only while it runs.
pub(crate) fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    text.as_ref().encode_wide().chain(Some(0)).collect()
}
