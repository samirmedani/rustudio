//! The sound of Windows, through its standard interfaces: devices, programs and streams. Nothing
//! here depends on a brand of hardware.
#![cfg(windows)]

pub mod com;
pub mod decode;
pub mod device;
pub mod policy;
pub mod session;
pub mod stream;

pub use device::{Device, Devices, Flow, Level, Role};
pub use windows::core::{Error, GUID, Result};
