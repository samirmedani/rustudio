//! Display tools: the curve of an equalizer, and a spectrum analyzer.

use crate::eq::Band;
use std::f32::consts::{PI, TAU};

/// Total response of a series of bands at the frequency `hz`, in decibels.
pub fn response_db(bands: &[Band], hz: f64, rate: f64) -> f64 {
    bands.iter().filter(|b| b.is_audible()).map(|b| b.coefs(rate).response_db(hz, rate)).sum()
}

/// Highest gain of a series of bands between 20 Hz and 20 kHz: the headroom to leave before them.
pub fn peak_boost_db(bands: &[Band], rate: f64) -> f64 {
    let coefs: Vec<_> = bands.iter().filter(|b| b.is_audible()).map(|b| b.coefs(rate)).collect();
    (0..=240)
        .map(|i| {
            let hz = 20. * 1_000f64.powf(f64::from(i) / 240.);
            coefs.iter().map(|c| c.response_db(hz, rate)).sum::<f64>()
        })
        .fold(0., f64::max)
}

/// Position of a frequency on a logarithmic scale from 20 Hz (0) to 20 kHz (1).
pub fn log_position(hz: f32) -> f32 {
    (hz / 20.).log10() / 3.
}

/// Frequency at a position on the logarithmic scale.
pub fn log_frequency(position: f32) -> f32 {
    20. * 10f32.powf(position * 3.)
}

/// Fourier transform analyzer with a Hann window, for display.
pub struct Analyzer {
    window: Vec<f32>,
    twiddles: Vec<(f32, f32)>,
    work: Vec<(f32, f32)>,
}

impl Analyzer {
    pub const SIZE: usize = 4_096;

    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        let n = Self::SIZE;
        Self {
            window: (0..n).map(|i| 0.5 - 0.5 * (TAU * i as f32 / n as f32).cos()).collect(),
            twiddles: (0..n / 2)
                .map(|i| {
                    let a = -2. * PI * i as f32 / n as f32;
                    (a.cos(), a.sin())
                })
                .collect(),
            work: vec![(0., 0.); n],
        }
    }

    /// Transform of the last [`Self::SIZE`] samples.
    fn transform(&mut self, samples: &[f32]) {
        let n = Self::SIZE;
        let bits = n.trailing_zeros();
        for (i, (x, w)) in samples[samples.len() - n..].iter().zip(&self.window).enumerate() {
            let x = if x.is_finite() { *x } else { 0. };
            self.work[(i as u32).reverse_bits() as usize >> (32 - bits)] = (x * w, 0.);
        }
        let mut size = 2;
        while size <= n {
            let stride = n / size;
            for block in self.work.chunks_exact_mut(size) {
                let (low, high) = block.split_at_mut(size / 2);
                for (k, (a, b)) in low.iter_mut().zip(high).enumerate() {
                    let (c, s) = self.twiddles[k * stride];
                    let t = (b.0 * c - b.1 * s, b.0 * s + b.1 * c);
                    *b = (a.0 - t.0, a.1 - t.1);
                    *a = (a.0 + t.0, a.1 + t.1);
                }
            }
            size *= 2;
        }
    }

    /// Adds the power of each bin to `power`, from 0 to half the sample rate. The bins of a signal
    /// add up to its mean power.
    pub fn add_power(&mut self, samples: &[f32], power: &mut [f32]) {
        self.transform(samples);
        // Hann window: a mean power of 3/8, and half of the energy in the negative frequencies.
        let scale = 2. / (Self::SIZE as f32 * Self::SIZE as f32 * 0.375);
        for (out, (re, im)) in power.iter_mut().zip(&self.work[..Self::SIZE / 2]) {
            *out += (re * re + im * im) * scale;
        }
    }

    /// Fills `bands` with the level (dBFS, full-scale sine = 0 dB) of bands evenly spaced on the
    /// logarithmic scale. `samples` holds the last [`Self::SIZE`] samples, from the oldest to the
    /// newest.
    pub fn run(&mut self, samples: &[f32], rate: f32, bands: &mut [f32]) {
        let n = Self::SIZE;
        if samples.len() < n || bands.is_empty() {
            bands.fill(-120.);
            return;
        }
        self.transform(samples);
        // The factor 4/n gives 0 dB for a full-scale sine through the Hann window.
        let level = |bin: usize| {
            let (re, im) = self.work[bin.clamp(1, n / 2 - 1)];
            re.hypot(im) * 4. / n as f32
        };
        let step = 1. / bands.len() as f32;
        for (i, out) in bands.iter_mut().enumerate() {
            let edge = |p: f32| log_frequency(p) * n as f32 / rate;
            let (from, to) = (edge(i as f32 * step), edge((i + 1) as f32 * step));
            let value = if to - from < 1. {
                // Bass: several bands per bin, with a smooth interpolation between neighbours.
                let at = (from + to) / 2.;
                let f = at.fract();
                level(at as usize) * (1. - f) + level(at as usize + 1) * f
            } else {
                (from as usize..=to as usize).map(level).fold(0., f32::max)
            };
            *out = crate::gain_to_db(value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svf::Shape;

    #[test]
    fn a_sine_appears_in_its_place_and_at_its_level() {
        let mut analyzer = Analyzer::new();
        for (hz, db) in [(120., -6.), (1_000., 0.), (9_000., -30.)] {
            let samples: Vec<f32> = (0..Analyzer::SIZE)
                .map(|i| (TAU * hz * i as f32 / 48_000.).sin() * crate::db_to_gain(db))
                .collect();
            let mut bands = [0f32; 96];
            analyzer.run(&samples, 48_000., &mut bands);
            let (at, top) = bands.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap();
            assert!((at as f32 / 96. - log_position(hz)).abs() < 0.03, "{hz} Hz at {at}");
            assert!((top - db).abs() < 1.5, "{hz} Hz: {top} dB");
        }
    }

    #[test]
    fn the_headroom_covers_the_highest_boost() {
        let bands = [Band::new(Shape::Bell, 100., 6., 1.), Band::new(Shape::Bell, 4_000., -9., 1.)];
        assert!((peak_boost_db(&bands, 48_000.) - 6.).abs() < 0.1);
        assert_eq!(peak_boost_db(&bands[1..], 48_000.), 0.);
        assert!((response_db(&bands, 100., 48_000.) - 6.).abs() < 0.1);
    }

    #[test]
    fn the_bins_add_up_to_the_power_of_the_signal() {
        let mut a = Analyzer::new();
        let sine: Vec<f32> =
            (0..Analyzer::SIZE).map(|i| 0.5 * (TAU * 1_000. * i as f32 / 48_000.).sin()).collect();
        let mut power = vec![0.; Analyzer::SIZE / 2];
        a.add_power(&sine, &mut power);
        let total: f32 = power.iter().sum();
        assert!((total / 0.125 - 1.).abs() < 0.01, "{total}");
        let peak = power.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        assert_eq!(peak, (1_000. * Analyzer::SIZE as f32 / 48_000.).round() as usize);
    }
}
