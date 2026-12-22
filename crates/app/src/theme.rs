//! Colours, sizes and letters of the window.

use gpui::{App, FontFeatures, Global, Hsla, Pixels, px, rgb};
use rustudio_core::look::{BRASS, RUST, STEEL, VERDIGRIS};
use std::sync::{Arc, LazyLock};

pub const FONT: &str = "Sofia Sans";

/// Sizes of the letters. Five are enough.
pub const SMALL: Pixels = px(12.);
pub const BODY: Pixels = px(14.);
pub const LARGE: Pixels = px(16.);
pub const TITLE: Pixels = px(22.);
pub const HUGE: Pixels = px(34.);

/// Rounding of plates and rows, of buttons, then of panels.
pub const TIGHT: Pixels = px(4.);
pub const SOFT: Pixels = px(6.);
pub const ROUND: Pixels = px(10.);

pub struct Theme {
    pub dark: bool,
    /// From the back to the front.
    pub window: Hsla,
    pub surface: Hsla,
    pub raised: Hsla,
    pub hover: Hsla,
    /// Hollows: grooves, fields, meters at rest.
    pub well: Hsla,
    pub line: Hsla,
    pub strong_line: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    /// Main action of a page. Only one at a time.
    pub action: Hsla,
    pub on_action: Hsla,
    /// Ink of the plates, whatever the theme: they keep their colour.
    pub on_plate: Hsla,
    /// The choice in use among tiles: the opposite of the theme.
    pub chosen: Hsla,
    pub on_chosen: Hsla,
    pub shadow: Hsla,
}

static DARK: LazyLock<Theme> = LazyLock::new(|| Theme {
    dark: true,
    window: rgb(0x141312).into(),
    surface: rgb(0x1b1a18).into(),
    raised: rgb(0x262421).into(),
    hover: rgb(0x2f2c29).into(),
    well: rgb(0x0e0d0c).into(),
    line: rgb(0x2e2b28).into(),
    strong_line: rgb(0x403c37).into(),
    text: rgb(0xefebe4).into(),
    muted: rgb(0xa89f93).into(),
    faint: rgb(0x787065).into(),
    action: rgb(0xc94a26).into(),
    on_action: rgb(0xfff6ee).into(),
    on_plate: rgb(0x1d1b19).into(),
    chosen: rgb(0xe4ddd0).into(),
    on_chosen: rgb(0x1d1b19).into(),
    shadow: Hsla { h: 0., s: 0., l: 0., a: 0.45 },
});

static LIGHT: LazyLock<Theme> = LazyLock::new(|| Theme {
    dark: false,
    window: rgb(0xeeebe5).into(),
    surface: rgb(0xfaf8f4).into(),
    raised: rgb(0xffffff).into(),
    hover: rgb(0xebe7df).into(),
    well: rgb(0xe3dfd6).into(),
    line: rgb(0xdfdad0).into(),
    strong_line: rgb(0xc6bfb2).into(),
    text: rgb(0x1d1b19).into(),
    muted: rgb(0x655e54).into(),
    faint: rgb(0x8a8276).into(),
    action: rgb(0xc94a26).into(),
    on_action: rgb(0xfff6ee).into(),
    on_plate: rgb(0x1d1b19).into(),
    chosen: rgb(0x35302b).into(),
    on_chosen: rgb(0xf8f4ec).into(),
    shadow: Hsla { h: 0.08, s: 0.2, l: 0.2, a: 0.18 },
});

struct Dark(bool);

impl Global for Dark {}

pub fn theme(cx: &App) -> &'static Theme {
    if cx.global::<Dark>().0 { &DARK } else { &LIGHT }
}

pub fn set_dark(dark: bool, cx: &mut App) {
    cx.set_global(Dark(dark));
}

impl Theme {
    /// A metal used for lines, letters and meters: deeper on a light background.
    pub fn ink(&self, color: u32) -> Hsla {
        let mut color: Hsla = rgb(color).into();
        if !self.dark {
            color.l *= 0.76;
        }
        color
    }

    /// Colour of a level on every meter, in dBFS: steel for almost nothing, verdigris, brass when it
    /// gets loud, rust near the ceiling.
    pub fn level(&self, db: f32) -> Hsla {
        self.ink(match db {
            db if db < -42. => STEEL,
            db if db < -12. => VERDIGRIS,
            db if db < -3. => BRASS,
            _ => RUST,
        })
    }

    pub fn good(&self) -> Hsla {
        self.ink(VERDIGRIS)
    }

    pub fn careful(&self) -> Hsla {
        self.ink(BRASS)
    }

    pub fn bad(&self) -> Hsla {
        self.ink(RUST)
    }
}

/// A plate: always its own colour, with dark letters.
pub fn plate(color: u32) -> Hsla {
    rgb(color).into()
}

/// Digits of the same width, for values that move.
pub fn digits() -> FontFeatures {
    static DIGITS: LazyLock<Arc<Vec<(String, u32)>>> = LazyLock::new(|| Arc::new(vec![("tnum".into(), 1)]));
    FontFeatures(DIGITS.clone())
}
