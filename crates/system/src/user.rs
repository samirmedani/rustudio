//! Choices the person made in Windows: language, dark mode, programs started with the session.

use std::io;
use std::path::{Path, PathBuf};
use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};
use windows::core::{BOOL, PWSTR};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where the task manager writes the programs it keeps from starting.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const THEME: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

/// Language Windows is written in, such as « fr-FR ». Its dates may follow another one.
pub fn language() -> String {
    let mut buffer = [0u16; 256];
    let (mut count, mut length) = (0, buffer.len() as u32);
    let list = Some(PWSTR(buffer.as_mut_ptr()));
    // The preferred one comes first. An error leaves the buffer empty.
    let _ = unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, list, &mut length) };
    String::from_utf16_lossy(buffer.split(|c| *c == 0).next().unwrap_or_default())
}

fn theme(value: &str) -> bool {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(THEME);
    key.and_then(|k| k.get_value::<u32, _>(value)).is_ok_and(|light| light == 0)
}

/// Dark mode for windows.
pub fn is_dark() -> bool {
    theme("AppsUseLightTheme")
}

/// Dark mode for the taskbar, which can differ.
pub fn is_taskbar_dark() -> bool {
    theme("SystemUsesLightTheme")
}

/// The person asked Windows not to move things around: « Animation effects » is off.
pub fn wants_stillness() -> bool {
    let mut animates = BOOL(1);
    let answer = Some((&raw mut animates).cast());
    let asked = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, answer, Default::default()) };
    asked.is_ok() && !animates.as_bool()
}

/// Settings and sounds of the person, on this computer only: devices differ on another one.
pub fn folder() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join("Rustudio")
}

/// Date of today, such as « 2027-01-31 »: names that hold it sort themselves.
pub fn today() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}

/// Command run when the session opens. None as well when the task manager was told to skip it.
pub fn startup(name: &str) -> Option<String> {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let approved = user.open_subkey(APPROVED).and_then(|key| key.get_raw_value(name));
    // The first byte is odd for a program that must not start.
    let skipped = approved.is_ok_and(|value| value.bytes.first().is_some_and(|b| b % 2 == 1));
    user.open_subkey(RUN).ok()?.get_value(name).ok().filter(|_| !skipped)
}

/// Starts a program with the session, or stops doing so.
pub fn set_startup(name: &str, program: Option<&Path>) -> io::Result<()> {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let forget = |key: &str| match user
        .open_subkey_with_flags(key, KEY_READ | KEY_WRITE)
        .and_then(|key| key.delete_value(name))
    {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    };
    // What the task manager was told before gives way to this choice.
    forget(APPROVED)?;
    match program {
        Some(path) => user.create_subkey(RUN)?.0.set_value(name, &format!("\"{}\"", path.display())),
        None => forget(RUN),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winreg::RegValue;
    use winreg::enums::REG_BINARY;

    #[test]
    fn windows_has_a_language() {
        assert!(language().len() >= 2, "{}", language());
    }

    #[test]
    fn a_day_has_a_date() {
        let today = today();
        assert!(today.len() == 10 && today.starts_with("20"), "{today}");
    }

    #[test]
    fn a_program_can_start_with_the_session_and_stop_doing_so() {
        let name = format!("RustudioTest{}", std::process::id());
        assert_eq!(startup(&name), None);
        set_startup(&name, Some(Path::new(r"C:\Some Folder\x.exe"))).unwrap();
        assert_eq!(startup(&name).as_deref(), Some(r#""C:\Some Folder\x.exe""#));
        // As the task manager does.
        let approved = RegKey::predef(HKEY_CURRENT_USER).create_subkey(APPROVED).unwrap().0;
        let value = |first: u8| RegValue {
            bytes: vec![first, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0].into(),
            vtype: REG_BINARY,
        };
        approved.set_raw_value(&name, &value(3)).unwrap();
        assert_eq!(startup(&name), None);
        set_startup(&name, Some(Path::new(r"C:\Some Folder\x.exe"))).unwrap();
        assert!(startup(&name).is_some() && approved.get_raw_value(&name).is_err());
        approved.set_raw_value(&name, &value(2)).unwrap();
        assert!(startup(&name).is_some());
        set_startup(&name, None).unwrap();
        set_startup(&name, None).unwrap();
        assert_eq!(startup(&name), None);
    }
}
