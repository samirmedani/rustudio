//! What every Rustudio program shares: settings, profiles, presets, messages and translations.
//! Nothing here talks to Windows, so everything can be tested on any system.

pub mod apps;
pub mod archive;
pub mod devices;
pub mod doctor;
pub mod guide;
pub mod headphones;
pub mod keys;
pub mod legacy;
pub mod look;
pub mod notes;
pub mod presets;
pub mod protocol;
pub mod release;
pub mod settings;
pub mod store;
pub mod text;
pub mod wav;

pub use keys::Keys;
pub use settings::{Group, Settings};
pub use text::{t, tf};
