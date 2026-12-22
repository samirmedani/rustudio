//! The equalizer of an output on a web page: the code that runs inside Windows, compiled for the
//! browser. The demonstration of <https://yatofix.com/rustudio> uses it.
//!
//!     cargo build --release -p rustudio-web --target wasm32-unknown-unknown
//!
//! The page keeps what `open` returns, and gives it back to every other function.

use rustudio_dsp::params::OUTPUT_BANDS;
use rustudio_dsp::{Band, Output, OutputParams, Shape};

/// Frames a browser asks for at a time.
const BLOCK: usize = 128;

pub struct Equalizer {
    params: OutputParams,
    output: Output,
    /// Left and right in turn.
    sound: [f32; BLOCK * 2],
}

/// Nothing when the sample rate is out of range.
#[unsafe(no_mangle)]
pub extern "C" fn open(rate: u32) -> Option<Box<Equalizer>> {
    let params = OutputParams { on: true, ..OutputParams::default() };
    let output = Output::new(rate, 2, params)?;
    Some(Box::new(Equalizer { params, output, sound: [0.; BLOCK * 2] }))
}

/// Where the page writes a block, and reads it once it is processed.
#[unsafe(no_mangle)]
pub extern "C" fn sound(eq: &mut Equalizer) -> *mut f32 {
    eq.sound.as_mut_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn process(eq: &mut Equalizer) {
    eq.output.process(&mut eq.sound);
}

#[unsafe(no_mangle)]
pub extern "C" fn turn(eq: &mut Equalizer, on: bool) {
    eq.params.on = on;
    eq.output.set(eq.params);
}

/// Evens out loud and quiet passages, from 0 to 100.
#[unsafe(no_mangle)]
pub extern "C" fn level(eq: &mut Equalizer, amount: f32) {
    eq.params.leveling = amount;
    eq.output.set(eq.params);
}

/// Changes a band of the equalizer, or of the correction of the headphones.
#[unsafe(no_mangle)]
pub extern "C" fn band(
    eq: &mut Equalizer,
    correction: bool,
    index: usize,
    shape: u32,
    hz: f32,
    db: f32,
    q: f32,
) {
    let bands = if correction { &mut eq.params.correction } else { &mut eq.params.eq };
    if index < OUTPUT_BANDS {
        bands[index] = Band::new(Shape::from_id(shape), hz, db, q);
        eq.output.set(eq.params);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_band_is_heard_until_the_equalizer_is_turned_off() {
        let mut eq = open(48_000).unwrap();
        let heard = |eq: &mut Equalizer| {
            let mut peak = 0f32;
            for block in 0..200 {
                for i in 0..BLOCK {
                    let x = ((block * BLOCK + i) as f32 * std::f32::consts::TAU / 48.).sin() * 0.1;
                    eq.sound[2 * i..2 * i + 2].fill(x);
                }
                process(eq);
                if block > 100 {
                    peak = eq.sound.iter().fold(peak, |m, x| m.max(x.abs()));
                }
            }
            peak
        };
        assert!((heard(&mut eq) - 0.1).abs() < 0.001);
        band(&mut eq, false, 0, Shape::Bell as u32, 1_000., 6., 1.);
        assert!((heard(&mut eq) - 0.2).abs() < 0.002);
        level(&mut eq, 100.);
        (0..20).for_each(|_| _ = heard(&mut eq));
        assert!((heard(&mut eq) - 0.2).abs() > 0.01);
        turn(&mut eq, false);
        assert!((heard(&mut eq) - 0.1).abs() < 0.001);
        assert!(open(1).is_none());
    }
}
