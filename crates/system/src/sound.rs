//! What other settings of Windows, and other programs, say about sound.

use std::io;
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

const CONSENT: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";

/// The privacy settings of Windows keep the microphone away from desktop programs. They then
/// receive silence, without any error.
pub fn microphone_denied() -> bool {
    [(HKEY_LOCAL_MACHINE, ""), (HKEY_CURRENT_USER, ""), (HKEY_CURRENT_USER, r"\NonPackaged")].iter().any(
        |(root, part)| {
            let key = RegKey::predef(*root).open_subkey(format!("{CONSENT}{part}"));
            key.and_then(|k| k.get_value::<String, _>("Value")).is_ok_and(|v| v.eq_ignore_ascii_case("deny"))
        },
    )
}

/// What Windows does with the other sounds during a call. Three means nothing.
const DURING_CALLS: (&str, &str) = (r"Software\Microsoft\Multimedia\Audio", "UserDuckingPreference");
const NOTHING: u32 = 3;

/// Windows makes everything else quieter as soon as a call starts, unless it was told not to.
pub fn lowers_during_calls() -> bool {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(DURING_CALLS.0);
    key.and_then(|k| k.get_value::<u32, _>(DURING_CALLS.1)).unwrap_or_default() != NOTHING
}

pub fn keep_volumes_during_calls() -> io::Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(DURING_CALLS.0)?;
    key.set_value(DURING_CALLS.1, &NOTHING)
}

/// Equalizer APO is installed on this device: both effects add up.
pub fn has_equalizer_apo(guid: &str) -> bool {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(format!(r"SOFTWARE\EqualizerAPO\Child APOs\{guid}"))
        .is_ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_unknown_device_has_no_equalizer_apo() {
        assert!(!super::has_equalizer_apo("{00000000-0000-0000-0000-000000000000}"));
        super::microphone_denied();
        super::lowers_during_calls();
    }
}
