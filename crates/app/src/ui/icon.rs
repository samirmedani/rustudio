//! Icons, drawn in the colour of the text around them.

use gpui::{AssetSource, Hsla, Pixels, SharedString, Styled, Svg, svg};
use std::borrow::Cow;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Icon(&'static str);

/// Every icon of the window. One that nobody uses is a warning of the compiler.
macro_rules! icons {
    ($($constant:ident $file:literal,)*) => {
        impl Icon {
            $(pub const $constant: Self = Self($file);)*
        }

        fn load(file: &str) -> Option<&'static [u8]> {
            match file {
                $($file => Some(include_bytes!(concat!("../../../../assets/icons/", $file, ".svg"))),)*
                _ => None,
            }
        }

        #[cfg(test)]
        const FILES: &[&str] = &[$($file),*];
    };
}

icons! {
    ADD "plus",
    AGAIN "arrow-clockwise",
    ALERT "warning-circle",
    CHAT "chat-circle-dots",
    CHECK "check",
    CHECKED "check-circle",
    CLOSE "x",
    COPY "copy",
    DELETE "trash",
    DIAGNOSTIC "stethoscope",
    DIGITAL "plugs-connected",
    DOWN "caret-down",
    DOWNLOAD "download-simple",
    EDIT "pencil-simple",
    EFFECTS "sliders-horizontal",
    FADERS "faders",
    FOLDER "folder-open",
    GAMES "game-controller",
    GUIDE "magic-wand",
    HEADPHONES "headphones",
    HEADSET "headset",
    INFO "info",
    KEYBOARD "keyboard",
    MEDIA "music-notes",
    MICROPHONE "microphone",
    MICROPHONE_OFF "microphone-slash",
    MORE "dots-three",
    NEXT "caret-right",
    OTHER "squares-four",
    OUTSIDE "arrow-square-out",
    PLAY "play",
    POWER "power",
    PRIVATE "shield-check",
    RECORD "record",
    REPEAT "repeat",
    RESET "arrow-counter-clockwise",
    SAVE "floppy-disk",
    SCREEN "monitor",
    SEARCH "magnifying-glass",
    SETTINGS "gear-six",
    SPEAKER "speaker-high",
    SPEAKER_OFF "speaker-slash",
    SPEAKERS "speaker-hifi",
    STOP "stop",
    WARNING "warning",
    WINDOW_CLOSE "window-close",
    WINDOW_MAXIMIZE "window-maximize",
    WINDOW_MINIMIZE "window-minimize",
    WINDOW_RESTORE "window-restore",
}

impl Icon {
    pub fn show(self, size: Pixels, color: Hsla) -> Svg {
        svg().path(self.0).size(size).flex_none().text_color(color)
    }
}

/// Files inside the program.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(load(path).map(Cow::Borrowed))
    }

    fn list(&self, _: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_icon_file_is_left_over() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons");
        for file in std::fs::read_dir(folder).unwrap() {
            let name = file.unwrap().file_name().into_string().unwrap();
            if let Some(name) = name.strip_suffix(".svg") {
                assert!(FILES.contains(&name), "{name} is not used");
            }
        }
        assert!(load("nothing").is_none());
    }
}
