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

/// The mark, on a square of 64: the stem of the R is a fader, its bowl a knob, its leg the pointer.
/// Lines have round ends: two points, then a width.
pub mod mark {
    pub const STEM: ([f32; 2], [f32; 2], f32) = ([17., 12.], [17., 52.], 9.);
    pub const KNOB: ([f32; 2], f32) = ([36., 25.], 15.5);
    pub const LEG: ([f32; 2], [f32; 2], f32) = ([36., 25.], [49.5, 52.], 9.);
    /// Cut out of the knob.
    pub const SLOT: ([f32; 2], [f32; 2], f32) = ([36., 25.], [42.2, 37.4], 4.);
}
