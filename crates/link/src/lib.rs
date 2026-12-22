//! Memory shared by the audio effect (in the audio engine of Windows), the agent and the interface.
//!
//! One file per connected device. It outlives the agent: the sound keeps its settings even when
//! Rustudio is closed. The effect trusts none of the bytes it reads there.
#![cfg_attr(not(windows), allow(dead_code))]

mod layout;
#[cfg(windows)]
mod map;

pub use layout::{RING, Shared, Status, Tap, now_ms};
#[cfg(windows)]
pub use map::{FILE_ACCESS, Link, folder, path_of};

/// Start of the COM identifier of the effect. The end changes with every version: Windows then
/// loads the new one next to the old one, without restarting the audio.
pub const CLASS_PREFIX: &str = "{06BEBA90-CAD9-441A-";

/// COM identifier of a version of the effect, from the digest of its file (at least 16 hexadecimal
/// digits).
pub fn class_of(digest: &str) -> String {
    format!("{CLASS_PREFIX}{}-{}}}", &digest[..4], &digest[4..16]).to_ascii_uppercase()
}

/// True for the identifier of any version of the effect.
pub fn is_effect(guid: &str) -> bool {
    is_guid(guid) && guid[..CLASS_PREFIX.len()].eq_ignore_ascii_case(CLASS_PREFIX)
}

/// True for a Windows identifier of the form `{8-4-4-4-12}`, in hexadecimal.
pub fn is_guid(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 38
        && b[0] == b'{'
        && b[37] == b'}'
        && b[1..37].iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_version_has_a_recognisable_identifier() {
        let class = class_of("957543f53190f105aabbcc");
        assert_eq!(class, "{06BEBA90-CAD9-441A-9575-43F53190F105}");
        assert!(is_effect(&class) && is_effect(&class.to_lowercase()));
        assert!(!is_effect("{EACD2258-FCAC-4FF4-B36D-419E924A6D79}") && !is_effect(""));
    }

    #[test]
    fn an_identifier_cannot_leave_the_folder() {
        assert!(is_guid("{e9f27e25-7491-481d-b936-bba6e916ca24}"));
        for bad in [
            "",
            "{}",
            "..\\..\\x",
            "{e9f27e25-7491-481d-b936-bba6e916ca2/}",
            "e9f27e25-7491-481d-b936-bba6e916ca24",
        ] {
            assert!(!is_guid(bad), "{bad}");
        }
    }
}
