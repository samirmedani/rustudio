//! Identity shared by the window, the tray icon and the message on screen.
//!
//! The colours are those of metals as they age: iron turns to rust, copper to verdigris, then brass
//! and steel. Together, they are also the scale of a level meter.

use crate::settings::Group;

pub const RUST: u32 = 0xe8603a;
pub const VERDIGRIS: u32 = 0x3fa88f;
pub const BRASS: u32 = 0xdca13c;
pub const STEEL: u32 = 0x8f99a8;

pub fn group(group: Group) -> u32 {
    match group {
        Group::Games => RUST,
        Group::Chat => VERDIGRIS,
        Group::Media => BRASS,
        Group::Other => STEEL,
    }
}

/// Colours a person can give to a profile or to a sound.
pub const PALETTE: [u32; 8] = [RUST, BRASS, 0xa3b04c, VERDIGRIS, 0x4d9fc4, 0x7f86d6, 0xc46fa3, STEEL];

pub fn color(index: u8) -> u32 {
    PALETTE[usize::from(index) % PALETTE.len()]
}

/// The mark, on a square of 64: an R made of the segments of a level meter.
pub mod mark {
    /// Rows, from the top, and what each segment covers: its left side, then its right side.
    pub const ROWS: [&[[f32; 2]]; 5] = [
        &[[12., 44.]],
        &[[12., 25.8], [33.5, 50.6]],
        &[[12., 46.2]],
        &[[12., 25.8], [30.2, 45.1]],
        &[[12., 25.8], [36.2, 52.8]],
    ];
    /// Top of the first row, and left side of them all.
    pub const TOP: f32 = 9.;
    pub const LEFT: f32 = 12.;
    pub const WIDTH: f32 = 40.8;
    pub const HEIGHT: f32 = 46.;
    /// Height of a segment, and from the top of a row to the next one.
    pub const THICKNESS: f32 = 7.4;
    pub const STEP: f32 = 9.65;
    pub const RADIUS: f32 = 1.4;
}
