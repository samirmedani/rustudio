//! The audio processing of Rustudio, without any tie to the system.
//!
//! The same functions run in the effect loaded by Windows, in the window (curves and analyser) and on
//! the website (WebAssembly). Rules for the whole crate:
//!
//! - no allocation, no lock and no system call once built;
//! - the result does not depend on how Windows cuts the sound into blocks (the delay of the noise
//!   reduction is the only exception);
//! - a setting out of range or a sample that is not a number can neither crash nor spread;
//! - every change of a setting is smoothed: no click.

pub mod analysis;
#[cfg_attr(not(feature = "denoise"), path = "denoise_off.rs")]
pub mod denoise;
pub mod dynamics;
pub mod eq;
pub mod level;
pub mod limiter;
pub mod output;
pub mod params;
pub mod resample;
pub mod svf;
pub mod voice;

pub use dynamics::{CompressorParams, GateParams, LevelerParams};
pub use eq::Band;
pub use output::{Output, OutputMeters};
pub use params::{Flow, OutputParams, Source, VoiceParams};
pub use svf::Shape;
pub use voice::{Voice, VoiceMeters};

/// Most channels processed (7.1).
pub const MAX_CHANNELS: usize = 8;
/// Step of the control signals, in frames: 0.33 ms at 48 kHz.
pub const TICK: usize = 16;
/// Accepted sample rates.
pub const RATES: std::ops::RangeInclusive<u32> = 8_000..=384_000;

/// Whether this processor is fast enough for the precise noise reduction. True since about 2013.
pub fn can_be_precise() -> bool {
    #[cfg(target_arch = "x86_64")]
    return is_x86_feature_detected!("avx2")
        && is_x86_feature_detected!("fma")
        && is_x86_feature_detected!("f16c");
    #[cfg(not(target_arch = "x86_64"))]
    false
}

/// Decibels to linear gain.
#[inline]
pub fn db_to_gain(db: f32) -> f32 {
    (db * (std::f32::consts::LN_10 / 20.)).exp()
}

/// Linear gain to decibels, never below -120 dB.
#[inline]
pub fn gain_to_db(gain: f32) -> f32 {
    20. * gain.max(1e-6).log10()
}

/// Coefficient of an exponential smoothing of constant `ms`, moved every `step` samples.
pub(crate) fn smoothing(ms: f32, step: usize, rate: f32) -> f32 {
    if ms <= 0. { 1. } else { 1. - (-(step as f32) / (ms * 0.001 * rate)).exp() }
}

/// Brings a setting back into its range; one that is not a number takes the default value.
pub(crate) fn bounded(value: f32, min: f32, max: f32, default: f32) -> f32 {
    if value.is_finite() { value.clamp(min, max) } else { default }
}

/// Longest block the voice chain works on at once, in frames: 10 ms, the usual block of Windows and
/// the frame of the noise reduction.
pub(crate) fn longest_block(rate: u32) -> usize {
    rate.div_ceil(100) as usize
}

/// Linear fade between 0 and 1.
#[derive(Clone, Copy)]
pub(crate) struct Fade {
    pub value: f32,
    step: f32,
}

impl Fade {
    /// `ms` is the time from one end to the other.
    pub fn new(value: f32, ms: f32, rate: u32) -> Self {
        Self { value, step: 1_000. / (ms * rate as f32) }
    }

    #[inline]
    pub fn toward(&mut self, on: bool) -> f32 {
        self.value = if on { (self.value + self.step).min(1.) } else { (self.value - self.step).max(0.) };
        self.value
    }
}

/// Turns on "flush to zero" and "denormals are zero" during the processing, then gives the previous
/// state back. Without it, the tail of a filter over silence can cost a hundred times more.
pub struct FlushDenormals {
    #[cfg(target_arch = "x86_64")]
    previous: u32,
}

impl FlushDenormals {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        #[cfg(target_arch = "x86_64")]
        {
            let mut previous = 0u32;
            // MXCSR belongs to the current thread; `Drop` gives the original value back.
            unsafe {
                std::arch::asm!("stmxcsr [{}]", in(reg) &mut previous, options(nostack));
                let flushed = previous | 0x8040;
                std::arch::asm!("ldmxcsr [{}]", in(reg) &flushed, options(nostack, readonly));
            }
            Self { previous }
        }
        #[cfg(not(target_arch = "x86_64"))]
        Self {}
    }
}

impl Drop for FlushDenormals {
    fn drop(&mut self) {
        #[cfg(target_arch = "x86_64")]
        unsafe {
            std::arch::asm!("ldmxcsr [{}]", in(reg) &self.previous, options(nostack, readonly));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decibels_go_both_ways() {
        for db in [-90., -20., -6., 0., 3., 12.] {
            assert!((gain_to_db(db_to_gain(db)) - db).abs() < 1e-3);
        }
        assert_eq!(gain_to_db(0.), -120.);
    }

    #[test]
    fn denormals_are_flushed_then_the_mode_is_given_back() {
        let tiny = std::hint::black_box(1.0e-39f32);
        assert!(std::hint::black_box(tiny * 0.5) != 0.);
        {
            let _flush = FlushDenormals::new();
            assert_eq!(std::hint::black_box(tiny) * std::hint::black_box(0.5), 0.);
        }
        assert!(std::hint::black_box(tiny) * std::hint::black_box(0.5) != 0.);
    }
}
