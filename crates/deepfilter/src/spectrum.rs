//! From sound to spectrum and back, and what the network is shown of it.

use crate::FRAME;
use crate::network::{BANDS, DEEP};
use realfft::num_complex::Complex32;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::f64::consts::PI;
use std::sync::Arc;

/// Length of a window: two frames.
pub const WINDOW: usize = 2 * FRAME;
/// Frequencies of a spectrum, 50 Hz apart.
pub const BINS: usize = WINDOW / 2 + 1;

pub type Spectrum = [Complex32; BINS];

/// Short-time Fourier transform with half-overlapping Vorbis windows: untouched, a spectrum gives
/// the original sound back.
pub struct Transform {
    forward: Arc<dyn RealToComplex<f32>>,
    inverse: Arc<dyn ComplexToReal<f32>>,
    scratch: Box<[Complex32]>,
    window: [f32; WINDOW],
    time: [f32; WINDOW],
    /// Previous frame of the input, and second half of the last window of the output.
    before: [f32; FRAME],
    overlap: [f32; FRAME],
}

impl Transform {
    pub fn new() -> Self {
        let mut planner = RealFftPlanner::new();
        let (forward, inverse) = (planner.plan_fft_forward(WINDOW), planner.plan_fft_inverse(WINDOW));
        let scratch = forward.get_scratch_len().max(inverse.get_scratch_len());
        Self {
            forward,
            inverse,
            scratch: vec![Complex32::ZERO; scratch].into(),
            window: std::array::from_fn(|i| {
                let slope = (0.5 * PI * (i as f64 + 0.5) / FRAME as f64).sin();
                (0.5 * PI * slope * slope).sin() as f32
            }),
            time: [0.; WINDOW],
            before: [0.; FRAME],
            overlap: [0.; FRAME],
        }
    }

    pub fn reset(&mut self) {
        self.before.fill(0.);
        self.overlap.fill(0.);
    }

    pub fn analyze(&mut self, input: &[f32; FRAME], spectrum: &mut Spectrum) {
        for i in 0..FRAME {
            self.time[i] = self.before[i] * self.window[i];
            self.time[FRAME + i] = input[i] * self.window[FRAME + i];
        }
        self.before = *input;
        // The sizes are those of the plan: there is no other cause of error.
        let _ = self.forward.process_with_scratch(&mut self.time, spectrum, &mut self.scratch);
        spectrum.iter_mut().for_each(|x| *x *= 1. / WINDOW as f32);
    }

    /// Uses `spectrum` as working space.
    pub fn synthesize(&mut self, spectrum: &mut Spectrum, output: &mut [f32; FRAME]) {
        // Both ends of the spectrum of a real sound are real numbers.
        spectrum[0].im = 0.;
        spectrum[BINS - 1].im = 0.;
        let _ = self.inverse.process_with_scratch(spectrum, &mut self.time, &mut self.scratch);
        for i in 0..FRAME {
            output[i] = self.time[i] * self.window[i] + self.overlap[i];
            self.overlap[i] = self.time[FRAME + i] * self.window[FRAME + i];
        }
    }
}

/// Width of each band, in frequencies of the spectrum. They are spaced like the ear does (equivalent
/// rectangular bandwidth), with at least two frequencies each.
fn bands() -> [usize; BANDS] {
    let to_erb = |hz: f32| 9.265 * (hz / (24.7 * 9.265)).ln_1p();
    let to_hz = |erb: f32| 24.7 * 9.265 * ((erb / 9.265).exp() - 1.);
    let step = to_erb(24_000.) / BANDS as f32;
    let (mut end, mut late) = (0, 0);
    let mut widths = std::array::from_fn(|i| {
        let next = (to_hz((i + 1) as f32 * step) / 50.).round() as i32;
        let width = next - end - late;
        // A band widened to two frequencies takes them from the following ones.
        late = (2 - width).max(0);
        end = next;
        width.max(2) as usize
    });
    let others: usize = widths[..BANDS - 1].iter().sum();
    widths[BANDS - 1] = BINS - others;
    widths
}

/// What the network sees: the energy of each band and the lowest frequencies, both relative to their
/// average over the last second. The level of the microphone does not matter.
pub struct Features {
    pub widths: [usize; BANDS],
    pub energy: [f32; BANDS],
    pub real: [f32; DEEP],
    pub imaginary: [f32; DEEP],
    energy_mean: [f32; BANDS],
    size_mean: [f32; DEEP],
}

/// Share of the past kept in the averages at each frame: one second.
const KEPT: f32 = 0.99;

impl Features {
    pub fn new() -> Self {
        let mut features = Self {
            widths: bands(),
            energy: [0.; BANDS],
            real: [0.; DEEP],
            imaginary: [0.; DEEP],
            energy_mean: [0.; BANDS],
            size_mean: [0.; DEEP],
        };
        features.reset();
        features
    }

    /// Back to the averages the network was trained to start from.
    pub fn reset(&mut self) {
        let slope = |from: f32, to: f32, n: usize, i: usize| from + i as f32 * ((to - from) / (n - 1) as f32);
        self.energy_mean = std::array::from_fn(|i| slope(-60., -90., BANDS, i));
        self.size_mean = std::array::from_fn(|i| slope(0.001, 0.0001, DEEP, i));
    }

    pub fn update(&mut self, spectrum: &Spectrum) {
        let mut rest = &spectrum[..];
        for (i, &width) in self.widths.iter().enumerate() {
            let (band, others) = rest.split_at(width);
            rest = others;
            let share = 1. / width as f32;
            let power = band.iter().fold(0., |sum, x| sum + x.norm_sqr() * share);
            let db = (power + 1e-10).log10() * 10.;
            let mean = &mut self.energy_mean[i];
            *mean = db * (1. - KEPT) + *mean * KEPT;
            self.energy[i] = (db - *mean) / 40.;
        }
        for (i, x) in spectrum[..DEEP].iter().enumerate() {
            let mean = &mut self.size_mean[i];
            // Never zero: silence would divide zero by zero.
            *mean = (x.norm() * (1. - KEPT) + *mean * KEPT).max(2. * f32::MIN_POSITIVE);
            let size = mean.sqrt();
            (self.real[i], self.imaginary[i]) = (x.re / size, x.im / size);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spectrum_gives_the_sound_back_one_frame_later() {
        let mut transform = Transform::new();
        let mut spectrum = [Complex32::ZERO; BINS];
        let sound: Vec<f32> =
            (0..10 * FRAME).map(|i| (i as f32 * 0.071).sin() * (i as f32 * 0.0013).cos()).collect();
        let mut result = vec![0.; sound.len()];
        for (input, output) in sound.as_chunks().0.iter().zip(result.as_chunks_mut().0) {
            transform.analyze(input, &mut spectrum);
            transform.synthesize(&mut spectrum, output);
        }
        for (x, y) in sound.iter().zip(&result[FRAME..]) {
            assert!((x - y).abs() < 1e-5, "{x} became {y}");
        }
    }

    #[test]
    fn bands_cover_the_whole_spectrum() {
        let widths = bands();
        assert_eq!(widths.iter().sum::<usize>(), BINS);
        assert!(widths.iter().all(|w| *w >= 2) && widths.is_sorted());
        // The values of the original model.
        assert_eq!(widths[12..], [2, 5, 5, 7, 7, 8, 10, 12, 13, 15, 18, 20, 24, 28, 31, 37, 42, 50, 56, 67]);
    }
}
