//! Look-ahead limiter, with all the channels linked: the output never exceeds the ceiling.
//!
//! The gain each sample needs is held for the whole look-ahead window (sliding minimum), then
//! smoothed by an average of the same length. The average therefore reaches the gain needed exactly
//! when the sample comes out of the delay: no overshoot, no click.

use crate::{MAX_CHANNELS, gain_to_db};

pub struct Limiter {
    delay: Box<[[f32; MAX_CHANNELS]]>,
    /// Sliding minimum: monotonic queue of (rank, gain).
    queue: Box<[(u64, f32)]>,
    head: usize,
    len: usize,
    /// Last gains held, and their sum.
    held: Box<[f32]>,
    sum: f64,
    pos: usize,
    count: u64,
    envelope: f32,
    release: f32,
    /// Samples in a row without any reduction under way.
    idle: usize,
    lowest: f32,
}

impl Limiter {
    /// Looks 1.5 ms ahead.
    pub fn new(rate: u32) -> Self {
        let size = Self::window(rate);
        Self {
            delay: vec![[0.; MAX_CHANNELS]; size].into(),
            queue: vec![(0, 1.); size].into(),
            head: 0,
            len: 0,
            held: vec![1.; size].into(),
            sum: size as f64,
            pos: 0,
            count: 0,
            envelope: 1.,
            release: crate::smoothing(70., 1, rate as f32),
            idle: size,
            lowest: 1.,
        }
    }

    fn window(rate: u32) -> usize {
        ((rate as f32 * 0.0015).round() as usize).max(2)
    }

    /// Added delay, in frames.
    pub fn latency(&self) -> usize {
        self.delay.len() - 1
    }

    /// Sliding minimum of the last `size` gains asked for.
    fn hold(&mut self, gain: f32) -> f32 {
        let size = self.queue.len();
        if self.len > 0 && self.queue[self.head].0 + size as u64 <= self.count {
            self.head = (self.head + 1) % size;
            self.len -= 1;
        }
        while self.len > 0 && self.queue[(self.head + self.len - 1) % size].1 >= gain {
            self.len -= 1;
        }
        self.queue[(self.head + self.len) % size] = (self.count, gain);
        self.len += 1;
        self.count += 1;
        self.queue[self.head].1
    }

    pub fn run<const L: usize>(&mut self, frames: &mut [[f32; L]], ceiling: f32) {
        let size = self.delay.len();
        for frame in frames {
            let mut peak = 0f32;
            for x in frame.iter_mut() {
                if !x.is_finite() {
                    *x = 0.;
                }
                peak = peak.max(x.abs());
            }
            let wanted = if peak > ceiling { ceiling / peak } else { 1. };
            let gain = if wanted == 1. && self.idle >= size {
                self.count += 1;
                self.len = 0;
                1.
            } else {
                let held = self.hold(wanted);
                self.envelope = held.min(self.envelope + (1. - self.envelope) * self.release);
                // The release ends 0.004 dB early, before single precision can freeze it.
                if self.envelope > 0.999_5 && held == 1. {
                    self.envelope = 1.;
                }
                self.sum += f64::from(self.envelope) - f64::from(self.held[self.pos]);
                self.held[self.pos] = self.envelope;
                self.idle = if self.envelope == 1. { self.idle + 1 } else { 0 };
                if self.idle >= size {
                    self.sum = size as f64;
                }
                (self.sum / size as f64) as f32
            };
            self.lowest = self.lowest.min(gain);
            for (ch, x) in frame.iter_mut().enumerate() {
                self.delay[self.pos][ch] = std::mem::replace(x, self.delay[(self.pos + 1) % size][ch]);
                // Rounding can push the average too high by one last bit: the ceiling stays strict.
                *x = (*x * gain).clamp(-ceiling, ceiling);
            }
            self.pos = (self.pos + 1) % size;
        }
    }

    /// Strongest reduction since the last call, in decibels (positive).
    pub fn take_reduction(&mut self) -> f32 {
        -gain_to_db(std::mem::replace(&mut self.lowest, 1.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(seed: &mut u32) -> f32 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 17;
        *seed ^= *seed << 5;
        *seed as f32 / u32::MAX as f32 * 2. - 1.
    }

    #[test]
    fn the_output_never_exceeds_the_ceiling() {
        let mut seed = 7;
        for rate in [44_100, 48_000, 192_000] {
            let mut limiter = Limiter::new(rate);
            for block in 0..400 {
                let boost = if block % 7 == 0 { 9. } else { 0.4 };
                let mut frames: Vec<[f32; 2]> =
                    (0..97).map(|_| [noise(&mut seed) * boost, noise(&mut seed) * boost]).collect();
                limiter.run(&mut frames, 0.891);
                assert!(frames.as_flattened().iter().all(|x| x.abs() <= 0.891));
            }
            assert!(limiter.take_reduction() > 12.);
        }
    }

    #[test]
    fn below_the_ceiling_the_signal_is_only_delayed() {
        let mut seed = 3;
        let mut limiter = Limiter::new(48_000);
        let source: Vec<[f32; 2]> = (0..4_000).map(|_| [noise(&mut seed) * 0.8, 0.1]).collect();
        let mut out = source.clone();
        limiter.run(&mut out, 0.9);
        let late = limiter.latency();
        assert_eq!(late, 71);
        assert_eq!(out[late..], source[..4_000 - late]);
        assert_eq!(limiter.take_reduction(), 0.);
    }

    #[test]
    fn the_gain_comes_back_to_exactly_one_after_a_peak() {
        let mut limiter = Limiter::new(48_000);
        let mut frames = vec![[0.25f32]; 96_000];
        frames[1_000] = [4.];
        limiter.run(&mut frames, 0.9);
        assert_eq!(frames[95_999], [0.25]);
        assert!(limiter.take_reduction() > 12.);
        // No audible step in the gain, once the delay is full.
        for pair in frames[100..].windows(2).filter(|p| p[0][0] < 0.26 && p[1][0] < 0.26) {
            assert!((pair[1][0] - pair[0][0]).abs() < 0.006);
        }
    }

    #[test]
    fn a_sample_that_is_not_finite_does_not_spoil_the_rest() {
        let mut limiter = Limiter::new(48_000);
        let mut frames = vec![[0.5f32]; 2_000];
        frames[10] = [f32::NAN];
        frames[20] = [f32::INFINITY];
        limiter.run(&mut frames, 0.9);
        assert!(frames.iter().all(|f| f[0].is_finite()));
        assert_eq!(frames[1_999], [0.5]);
    }
}
