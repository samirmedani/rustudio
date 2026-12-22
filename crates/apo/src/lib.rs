//! Audio effect of Rustudio. Windows loads it into `audiodg.exe` and hands it the sound of every
//! connected device: microphones and outputs, whatever the hardware.
//!
//! One rule: whatever happens, the sound goes through. Without settings, without a shared file or
//! after a computation error, the effect copies its input.
#![cfg(windows)]

mod aggregate;
pub mod chain;
mod effect;
