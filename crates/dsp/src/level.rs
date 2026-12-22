//! Measurement of levels: meters and perceived loudness.

use crate::svf::{Coefs, Shape, State, run_one};
use crate::{TICK, gain_to_db, smoothing};

/// Peak meter: rises at once, falls by 24 dB per second. It can therefore be read much less often
/// than it is computed without missing a peak.
#[derive(Clone, Copy, Debug)]
pub struct Meter {
    value: f32,
    fall: f32,
}

impl Meter {
    pub fn new(rate: u32) -> Self {
        Self { value: 0., fall: crate::db_to_gain(-24. * TICK as f32 / rate as f32) }
    }

    /// Moves one step forward with the peak (linear) found during that step.
    #[inline]
    pub fn tick(&mut self, peak: f32) {
        self.value = (self.value * self.fall).max(peak);
    }

    pub fn db(&self) -> f32 {
        gain_to_db(self.value)
    }
}

/// Absolute peak of interleaved frames. A NaN is ignored; an infinite sample makes the whole group
/// count as silence.
#[inline]
pub fn peak<const L: usize>(frames: &[[f32; L]]) -> f32 {
    let mut top = 0f32;
    for x in frames.as_flattened() {
        // `max` ignores a NaN on the right.
        top = top.max(x.abs());
    }
    if top.is_finite() { top } else { 0. }
}

/// The K weighting: the effect of the head, then a low cut. The ear, in short.
struct Weighting {
    shelf: Coefs,
    cut: Coefs,
    memory: [State; 2],
}

impl Weighting {
    fn new(rate: u32) -> Self {
        let r = f64::from(rate);
        Self {
            // The standard gives the frequency of the poles (1,682 Hz); here, it is the middle of the
            // slope.
            shelf: Coefs::new(Shape::HighShelf, 1_499.06, 3.999_84, 0.7072, r),
            cut: Coefs::new(Shape::LowCut, 38.135, 0., 0.5003, r),
            memory: [State::default(); 2],
        }
    }

    #[inline]
    fn run(&mut self, x: f32) -> f32 {
        let a = run_one(&self.shelf, &mut self.memory[0], x);
        run_one(&self.cut, &mut self.memory[1], a)
    }
}

/// Loudness of a power, in LUFS.
fn lufs(power: f32) -> f32 {
    -0.691 + 10. * power.max(1e-12).log10()
}

/// Loudness of a whole sound (ITU-R BS.1770-4), in LUFS: silences and very quiet passages do not
/// count.
pub fn integrated(sound: &[[f32; 2]], rate: u32) -> f32 {
    let mut sides = [Weighting::new(rate), Weighting::new(rate)];
    let mut power = |frame: &[f32; 2]| {
        sides
            .iter_mut()
            .zip(frame)
            .map(|(side, x)| side.run(*x).powi(2))
            .filter(|p| p.is_finite())
            .sum::<f32>()
    };
    let mean = |values: &[f32]| values.iter().sum::<f32>() / values.len().max(1) as f32;
    let tenths: Vec<f32> = sound
        .chunks(rate as usize / 10)
        .map(|chunk| chunk.iter().map(&mut power).sum::<f32>() / chunk.len() as f32)
        .collect();
    let blocks: Vec<f32> =
        if tenths.len() < 4 { vec![mean(&tenths)] } else { tenths.windows(4).map(mean).collect() };
    let above = |floor: f32| {
        let kept: Vec<f32> = blocks.iter().copied().filter(|p| lufs(*p) > floor).collect();
        mean(&kept)
    };
    lufs(above(lufs(above(-70.)) - 10.))
}

/// Running K-weighted loudness (ITU-R BS.1770) of a mono signal, in LUFS.
pub struct Loudness {
    ear: Weighting,
    sum: f32,
    mean: f32,
    rise: f32,
    fall: f32,
}

impl Loudness {
    /// `rise` and `fall`: time constants on the way up and on the way down, in milliseconds.
    pub fn new(rate: u32, rise: f32, fall: f32) -> Self {
        Self {
            ear: Weighting::new(rate),
            sum: 0.,
            mean: 0.,
            rise: smoothing(rise, TICK, rate as f32),
            fall: smoothing(fall, TICK, rate as f32),
        }
    }

    #[inline]
    pub fn push(&mut self, x: f32) {
        self.sum += self.ear.run(x).powi(2);
    }

    #[inline]
    pub fn tick(&mut self) {
        let power = std::mem::take(&mut self.sum) / TICK as f32;
        if power.is_finite() {
            let k = if power > self.mean { self.rise } else { self.fall };
            self.mean += (power - self.mean) * k;
        } else {
            self.ear.memory = [State::default(); 2];
        }
    }

    pub fn lufs(&self) -> f32 {
        lufs(self.mean)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    #[test]
    fn a_reference_sine_gives_the_expected_loudness() {
        // BS.1770: a mono sine of 997 Hz at 0 dBFS measures -3.01 LUFS.
        let mut meter = Loudness::new(48_000, 100., 100.);
        for i in 0..96_000 {
            meter.push((TAU * 997. * i as f32 / 48_000.).sin());
            if i % TICK == TICK - 1 {
                meter.tick();
            }
        }
        assert!((meter.lufs() + 3.01).abs() < 0.1, "{}", meter.lufs());
    }

    #[test]
    fn silences_do_not_count_in_the_loudness_of_a_sound() {
        let sine = |seconds: f32, level: f32| {
            (0..(seconds * 48_000.) as usize).map(move |i| {
                let x = level * (TAU * 997. * i as f32 / 48_000.).sin();
                [x, x]
            })
        };
        // Both channels at -20 dBFS: -23.01 LUFS each, twice the power together.
        let steady: Vec<_> = sine(3., 0.1).collect();
        assert!((integrated(&steady, 48_000) + 20.).abs() < 0.1, "{}", integrated(&steady, 48_000));
        let cut: Vec<_> = sine(3., 0.1).chain(sine(6., 0.)).chain(sine(3., 0.001)).collect();
        assert!((integrated(&cut, 48_000) + 20.).abs() < 0.4, "{}", integrated(&cut, 48_000));
        let short: Vec<_> = sine(0.05, 0.1).collect();
        assert!((integrated(&short, 48_000) + 20.).abs() < 0.5, "{}", integrated(&short, 48_000));
        assert!(integrated(&[], 48_000) < -100. && integrated(&[[0.; 2]; 9_600], 48_000) < -100.);
    }

    #[test]
    fn the_meter_catches_the_peak_and_falls_back() {
        let mut meter = Meter::new(48_000);
        meter.tick(1.);
        assert_eq!(meter.db(), 0.);
        for _ in 0..48_000 / TICK {
            meter.tick(0.);
        }
        assert!((meter.db() + 24.).abs() < 0.1);
        assert_eq!(peak(&[[0.2, -0.7], [f32::NAN, 0.1]]), 0.7);
    }
}
