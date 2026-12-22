//! DeepFilterNet3: separates a voice from the noise around it, at 48 kHz, 10 ms at a time.
//!
//! The network looks at the sound twice: a gain for each of 32 bands removes most of the noise, then
//! the lowest 96 frequencies, those of the voice, are rebuilt from five successive frames.
//!
//! Only construction allocates. Origin of the network, of its weights and of this code: README.md.

mod kernels;
mod network;
mod spectrum;
mod weights;

use network::{BANDS, DEEP, Network, TAPS};
use realfft::num_complex::Complex32;
use spectrum::{BINS, Features, Spectrum, Transform};

/// Samples in a frame, 10 ms.
pub const FRAME: usize = 480;
/// Frames heard by the network after the one it gives back.
const AHEAD: usize = 2;
/// Samples between a sound and its cleaned version: the overlap of the windows and the frames ahead.
pub const DELAY: usize = FRAME * (1 + AHEAD);

/// Cleans one voice.
pub struct DeepFilter {
    transform: Transform,
    features: Features,
    network: Network,
    /// The last five, oldest first.
    spectra: [Spectrum; TAPS],
    clean: Spectrum,
    gains: [f32; BANDS],
    filters: Box<[[[f32; 2]; TAPS]; DEEP]>,
}

impl DeepFilter {
    /// Whether this processor has the instructions the network needs.
    pub fn is_supported() -> bool {
        kernels::Cpu::detect().is_some()
    }

    /// Nothing on a processor without AVX2, FMA and F16C, where it would be far too slow.
    pub fn new() -> Option<Self> {
        Some(Self {
            network: Network::new()?,
            transform: Transform::new(),
            features: Features::new(),
            spectra: [[Complex32::ZERO; BINS]; TAPS],
            clean: [Complex32::ZERO; BINS],
            gains: [0.; BANDS],
            filters: Box::new([[[0.; 2]; TAPS]; DEEP]),
        })
    }

    /// Forgets the past.
    pub fn reset(&mut self) {
        self.transform.reset();
        self.features.reset();
        self.network.reset();
        self.spectra.as_flattened_mut().fill(Complex32::ZERO);
    }

    /// Cleans a frame of finite samples; the result comes [`DELAY`] samples later. Returns the ratio of
    /// the voice to the noise, from -15 to 35 dB.
    pub fn process(&mut self, input: &[f32; FRAME], output: &mut [f32; FRAME]) -> f32 {
        self.spectra.rotate_left(1);
        let newest = &mut self.spectra[TAPS - 1];
        self.transform.analyze(input, newest);
        self.features.update(newest);
        let ratio = self.network.encode(&self.features.energy, &self.features.real, &self.features.imaginary);

        self.network.gains(&mut self.gains);
        let noisy = &self.spectra[TAPS - 1 - AHEAD];
        let bins =
            self.features.widths.iter().zip(&self.gains).flat_map(|(n, gain)| std::iter::repeat_n(gain, *n));
        for ((clean, noisy), gain) in self.clean.iter_mut().zip(noisy).zip(bins) {
            *clean = noisy * gain;
        }
        self.network.filters(&mut self.filters);
        for (f, (clean, filter)) in self.clean.iter_mut().zip(self.filters.iter()).enumerate() {
            *clean =
                self.spectra.iter().zip(filter).fold(Complex32::ZERO, |sum, (frame, [re, im])| {
                    sum + frame[f] * Complex32::new(*re, *im)
                });
        }
        self.transform.synthesize(&mut self.clean, output);
        ratio
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    /// A second of made-up voice in some noise.
    fn sound() -> Vec<f32> {
        let mut seed = 1_u32;
        (0..100 * FRAME)
            .map(|i| {
                let t = i as f32 / 48_000.;
                let pitch = 120. + 12. * (TAU * 0.7 * t).sin();
                let voice: f32 = (1..30).map(|h| (TAU * pitch * h as f32 * t).sin() / h as f32).sum();
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let noise = seed as f32 / u32::MAX as f32 * 2. - 1.;
                voice * (TAU * 3.5 * t).sin().max(0.) * 0.1 + noise * 0.01
            })
            .collect()
    }

    /// Results of `DeepFilterNet3_onnx.tar.gz`, the model published by its authors, run by ONNX Runtime
    /// on the same sound: a sample out of 1543, and the ratio of a frame out of 9.
    #[test]
    fn the_result_is_that_of_the_original_model() {
        const SAMPLES: [f32; 31] = [
            -0.000629, 0.009451, 0.002156, -0.028087, -0.020121, 0.00016, 0.000902, 0.000106, -0.000271,
            -0.007788, -0.126355, 0.080523, 0.013146, -0.000651, -0.000394, 0.000142, 0.000007, -0.000237,
            -0.021298, -0.106327, -0.124326, -0.060384, 0.001242, -0.000906, 0.000206, -0.000616, -0.000327,
            -0.045521, 0.001665, 0.124426, -0.054256,
        ];
        const RATIOS: [f32; 12] =
            [-0.81, 24.68, -8.28, -11.81, 25.92, 0.52, -11.86, 26.38, 14.63, -8.49, 21.76, 22.26];
        let Some(mut filter) = DeepFilter::new() else { return };
        let sound = sound();
        // The second time, after a reset, nothing must be left of the first.
        for _ in 0..2 {
            let mut result = vec![0.; sound.len()];
            let frames = sound.as_chunks().0.iter().zip(result.as_chunks_mut().0);
            let ratios: Vec<f32> = frames.map(|(input, output)| filter.process(input, output)).collect();
            for (x, wanted) in result[DELAY + 211..].iter().step_by(1_543).zip(SAMPLES) {
                assert!((x - wanted).abs() < 3e-5, "{x}, not {wanted}");
            }
            for (x, wanted) in ratios.iter().step_by(9).zip(RATIOS) {
                assert!((x - wanted).abs() < 0.02, "{x} dB, not {wanted}");
            }
            filter.reset();
        }
    }

    #[test]
    fn the_announced_delay_is_the_real_one() {
        let Some(mut filter) = DeepFilter::new() else { return };
        let sound = sound();
        let mut result = vec![0.; sound.len()];
        for (input, output) in sound.as_chunks().0.iter().zip(result.as_chunks_mut().0) {
            filter.process(input, output);
        }
        let likeness = |lag: usize| -> f32 { sound.iter().zip(&result[lag..]).map(|(x, y)| x * y).sum() };
        let best = (0..4 * FRAME).max_by(|a, b| likeness(*a).total_cmp(&likeness(*b))).unwrap();
        assert!(best.abs_diff(DELAY) <= 1, "{best} samples, not {DELAY}");
    }
}
