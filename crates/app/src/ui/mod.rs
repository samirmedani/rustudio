//! Pieces every page is made of.

pub mod button;
pub mod control;
pub mod dial;
pub mod dialog;
pub mod equalizer;
pub mod fader;
pub mod graph;
pub mod icon;
pub mod input;
pub mod knob;
pub mod menu;
pub mod meter;
pub mod picture;
pub mod toggle;
pub mod tooltip;

pub use button::{button, icon_button};
pub use dial::{Range, dial};
pub use equalizer::Equalizer;
pub use fader::{fader, slider};
pub use icon::Icon;
pub use menu::{Dropdown, Item, Menu, select};
pub use toggle::{segments, toggle};

use crate::theme::{self, theme};
use gpui::{App, Div, FontWeight, Styled, div};

pub const REGULAR: FontWeight = FontWeight::NORMAL;
pub const MEDIUM: FontWeight = FontWeight::MEDIUM;
pub const STRONG: FontWeight = FontWeight::SEMIBOLD;
pub const HEAVY: FontWeight = FontWeight::BOLD;

/// Elements side by side.
pub fn row() -> Div {
    div().flex().items_center()
}

/// Elements on top of each other.
pub fn column() -> Div {
    div().flex().flex_col()
}

/// Second line of an explanation, in small letters.
pub fn hint(cx: &App) -> Div {
    div().text_size(theme::SMALL).text_color(theme(cx).muted).line_height(gpui::relative(1.35))
}
