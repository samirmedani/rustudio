//! Keyboard shortcuts, written as people read them: « Ctrl+Alt+F13 ».

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

/// A key and its modifiers. `code` is the Windows virtual-key code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Keys {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub code: u8,
}

const NAMES: [(u8, &str); 56] = [
    (0x04, "Mouse3"),
    (0x05, "Mouse4"),
    (0x06, "Mouse5"),
    (0x08, "Backspace"),
    (0x09, "Tab"),
    (0x0c, "Clear"),
    (0x0d, "Enter"),
    (0x13, "Pause"),
    (0x14, "CapsLock"),
    (0x1b, "Escape"),
    (0x20, "Space"),
    (0x21, "PageUp"),
    (0x22, "PageDown"),
    (0x23, "End"),
    (0x24, "Home"),
    (0x25, "Left"),
    (0x26, "Up"),
    (0x27, "Right"),
    (0x28, "Down"),
    (0x2c, "PrintScreen"),
    (0x2d, "Insert"),
    (0x2e, "Delete"),
    (0x5d, "Menu"),
    (0x6a, "NumMultiply"),
    (0x6b, "NumAdd"),
    (0x6c, "NumSeparator"),
    (0x6d, "NumSubtract"),
    (0x6e, "NumDecimal"),
    (0x6f, "NumDivide"),
    (0x90, "NumLock"),
    (0x91, "ScrollLock"),
    (0xa0, "LeftShift"),
    (0xa1, "RightShift"),
    (0xa2, "LeftCtrl"),
    (0xa3, "RightCtrl"),
    (0xa4, "LeftAlt"),
    (0xa5, "RightAlt"),
    (0xad, "VolumeMute"),
    (0xae, "VolumeDown"),
    (0xaf, "VolumeUp"),
    (0xb0, "NextTrack"),
    (0xb1, "PreviousTrack"),
    (0xb2, "StopTrack"),
    (0xb3, "PlayPause"),
    (0xba, "Oem1"),
    (0xbb, "Plus"),
    (0xbc, "Comma"),
    (0xbd, "Minus"),
    (0xbe, "Period"),
    (0xbf, "Oem2"),
    (0xc0, "Oem3"),
    (0xdb, "Oem4"),
    (0xdc, "Oem5"),
    (0xdd, "Oem6"),
    (0xde, "Oem7"),
    (0xe2, "Oem102"),
];

/// Name of a key, without its modifiers.
pub fn name(code: u8) -> String {
    match code {
        b'0'..=b'9' | b'A'..=b'Z' => (code as char).to_string(),
        0x60..=0x69 => format!("Num{}", code - 0x60),
        0x70..=0x87 => format!("F{}", code - 0x6f),
        _ => NAMES
            .iter()
            .find(|(c, _)| *c == code)
            .map_or_else(|| format!("Key{code}"), |(_, name)| (*name).to_owned()),
    }
}

fn code(name: &str) -> Option<u8> {
    let upper = name.to_ascii_uppercase();
    let number = |prefix: &str| upper.strip_prefix(prefix).and_then(|n| n.parse::<u8>().ok());
    match name.as_bytes() {
        [c] if c.is_ascii_alphanumeric() => return Some(c.to_ascii_uppercase()),
        _ => {}
    }
    if let Some((code, _)) = NAMES.iter().find(|(_, n)| n.eq_ignore_ascii_case(name)) {
        return Some(*code);
    }
    match (number("NUM"), number("F"), number("KEY")) {
        (Some(n @ 0..=9), ..) => Some(0x60 + n),
        (_, Some(n @ 1..=24), _) => Some(0x6f + n),
        (.., Some(n @ 1..)) => Some(n),
        _ => None,
    }
}

impl Keys {
    /// Mouse buttons can only be watched, not reserved.
    pub fn is_mouse(self) -> bool {
        matches!(self.code, 0x01..=0x06)
    }

    /// True for a key people type with: reserving it alone would take it away from every program.
    pub fn is_typed(self) -> bool {
        let modified = self.ctrl || self.alt || self.win;
        !modified
            && matches!(self.code, 0x08 | 0x09 | 0x0d | 0x20 | 0x25..=0x28 | 0x2e | 0x30..=0x5a | 0x60..=0x6f | 0xba..=0xe2)
    }
}

impl fmt::Display for Keys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (on, text) in
            [(self.ctrl, "Ctrl+"), (self.alt, "Alt+"), (self.shift, "Shift+"), (self.win, "Win+")]
        {
            if on {
                f.write_str(text)?;
            }
        }
        f.write_str(&name(self.code))
    }
}

impl FromStr for Keys {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let mut keys = Self::default();
        for part in text.split('+').map(str::trim) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" => keys.ctrl = true,
                "alt" => keys.alt = true,
                "shift" => keys.shift = true,
                "win" => keys.win = true,
                _ if keys.code == 0 => {
                    keys.code = code(part).ok_or_else(|| format!("unknown key: {part}"))?;
                }
                _ => return Err(format!("several keys: {text}")),
            }
        }
        if keys.code == 0 { Err(format!("no key: {text}")) } else { Ok(keys) }
    }
}

impl Serialize for Keys {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Keys {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d)?.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_can_be_written_and_read_back() {
        for code in 1..=255 {
            for ctrl in [false, true] {
                let keys = Keys { ctrl, shift: !ctrl, code, ..Keys::default() };
                assert_eq!(keys.to_string().parse(), Ok(keys), "{keys}");
            }
        }
    }

    #[test]
    fn reads_what_people_write() {
        assert_eq!(
            "ctrl + alt + f13".parse(),
            Ok(Keys { ctrl: true, alt: true, code: 0x7c, ..Keys::default() })
        );
        assert_eq!("m".parse(), Ok(Keys { code: b'M', ..Keys::default() }));
        for bad in ["", "Ctrl", "Ctrl+", "A+B", "F25", "Banana"] {
            assert!(bad.parse::<Keys>().is_err(), "{bad}");
        }
    }

    #[test]
    fn typing_keys_are_recognised() {
        for (text, typed) in [
            ("V", true),
            ("Space", true),
            ("Ctrl+V", false),
            ("F13", false),
            ("Shift+V", true),
            ("Mouse4", false),
        ] {
            assert_eq!(text.parse::<Keys>().unwrap().is_typed(), typed, "{text}");
        }
    }
}
