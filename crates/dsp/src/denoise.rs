//! Noise reduction by a neural network, at 48 kHz, in frames of 10 ms.
//!
//! Two networks: DeepFilterNet3, precise, answers after 30 ms; RNNoise, quick, after 10 ms. A
//! processor too old for the first gets the second.
//!
//! Windows chooses the size of its blocks. When they hold whole frames, the delay is that of the
//! network alone; otherwise the first block to run short brings the smallest reserve that is enough for
//! all the next ones, 10 ms at most.

use crate::resample::Resampler;
use crate::{Fade, db_to_gain, longest_block};
use nnnoiseless::DenoiseState;
use rustudio_deepfilter::DeepFilter;
use std::collections::VecDeque;

const FRAME: usize = rustudio_deepfilter::FRAME;
const RATE: u32 = 48_000;
/// Delay of each network, in frames.
const PRECISE: usize = rustudio_deepfilter::DELAY / FRAME;
const QUICK: usize = 1;

/// One channel, frame by frame.
struct Cleaner {
    precise: Option<Box<DeepFilter>>,
    quick: Box<DenoiseState<'static>>,
    use_quick: bool,
    /// Frames before this one, latest first: the network answers for an older one.
    past: [[f32; FRAME]; PRECISE],
    speech: f32,
    /// Quick network: frames left before a sentence counts as finished, and gain between sentences.
    hold: u32,
    gain: f32,
}

impl Cleaner {
    fn new(quick: bool) -> Self {
        let precise = DeepFilter::new().map(Box::new);
        Self {
            use_quick: quick || precise.is_none(),
            precise,
            quick: DenoiseState::new(),
            past: [[0.; FRAME]; PRECISE],
            speech: 0.,
            hold: 0,
            gain: 1.,
        }
    }

    /// Delay in frames.
    fn delay(&self) -> usize {
        if self.use_quick { QUICK } else { PRECISE }
    }

    fn clean(&mut self, frame: &mut [f32; FRAME], strength: f32) {
        let input = *frame;
        match &mut self.precise {
            Some(network) if !self.use_quick => {
                let ratio = network.process(&input, frame);
                self.speech = ((ratio + 5.) / 15.).clamp(0., 1.);
            }
            _ => self.clean_quickly(&input, frame, strength),
        }
        // Share of the original sound that stays: from -8 dB (light) to nothing (strongest). It keeps
        // the natural air of the room and hides the artefacts of the network.
        let kept = if strength >= 100. { 0. } else { db_to_gain(-8. - strength * 0.34) };
        for (x, before) in frame.iter_mut().zip(&self.past[self.delay() - 1]) {
            *x += (before - *x) * kept;
        }
        self.past.rotate_right(1);
        self.past[0] = input;
    }

    fn clean_quickly(&mut self, input: &[f32; FRAME], output: &mut [f32; FRAME], strength: f32) {
        // This network counts in 16-bit integers.
        let scaled = input.map(|x| x.clamp(-1., 1.) * 32_768.);
        self.speech = self.quick.process_frame(output, &scaled).clamp(0., 1.);
        self.hold = if self.speech > 0.35 { 25 } else { self.hold.saturating_sub(1) };
        // Between sentences, it leaves some hiss: that goes down further, without ever cutting a
        // syllable.
        let target = if self.hold > 0 { 1. } else { db_to_gain(-0.16 * strength) };
        let speed = if target > self.gain { 1. } else { 0.12 };
        let step = (target - self.gain) * speed / FRAME as f32;
        for x in output {
            self.gain += step;
            *x *= self.gain / 32_768.;
        }
    }
}

struct Conversion {
    up: Resampler,
    down: Resampler,
}

/// One channel, by blocks of any size and at any rate.
struct Channel {
    rate: u32,
    conversion: Option<Conversion>,
    cleaner: Cleaner,
    frame: [f32; FRAME],
    filled: usize,
    /// Clean samples not given back yet.
    ready: VecDeque<f32>,
    /// Silence added in front of them, because a block asked for more than there was.
    reserve: usize,
    /// How many times this happened.
    short: u32,
}

impl Channel {
    fn new(rate: u32, quick: bool) -> Self {
        Self {
            rate,
            conversion: (rate != RATE)
                .then(|| Conversion { up: Resampler::new(rate, RATE), down: Resampler::new(RATE, rate) }),
            cleaner: Cleaner::new(quick),
            frame: [0.; FRAME],
            filled: 0,
            ready: VecDeque::with_capacity(4 * longest_block(rate) + 64),
            reserve: 0,
            short: 0,
        }
    }

    /// Starts a new sound, with the network asked for.
    fn restart(&mut self, quick: bool) {
        let cleaner = &mut self.cleaner;
        cleaner.use_quick = quick || cleaner.precise.is_none();
        if let Some(network) = &mut cleaner.precise {
            network.reset();
        }
        cleaner.past.as_flattened_mut().fill(0.);
        (cleaner.speech, cleaner.hold, cleaner.gain) = (0., 0, 1.);
        self.filled = 0;
        self.ready.clear();
        (self.reserve, self.short) = (0, 0);
    }

    /// Delay in samples.
    fn latency(&self) -> usize {
        let filters = if self.conversion.is_some() { Resampler::DELAY } else { 0 };
        let inside = (self.cleaner.delay() * FRAME + filters) as u32;
        self.reserve + filters + (inside * self.rate).div_ceil(RATE) as usize
    }

    /// Cleans a block in place.
    fn run(&mut self, block: &mut [f32], strength: f32) {
        let Self { conversion, cleaner, frame, filled, ready, .. } = self;
        // Takes a sample at 48 kHz; the last one of a frame brings a clean frame out.
        let mut add = |x: f32, out: &mut dyn FnMut(&[f32; FRAME])| {
            frame[*filled] = x;
            *filled += 1;
            if *filled == FRAME {
                *filled = 0;
                cleaner.clean(frame, strength);
                out(frame);
            }
        };
        match conversion {
            None => block.iter().for_each(|x| add(*x, &mut |clean| ready.extend(clean))),
            Some(Conversion { up, down }) => {
                let mut out =
                    |clean: &[f32; FRAME]| clean.iter().for_each(|x| down.push(*x, |x| ready.push_back(x)));
                block.iter().for_each(|x| up.push(*x, |x| add(x, &mut out)));
            }
        }
        let n = block.len();
        if self.ready.len() < n {
            self.refill(n);
        }
        for (x, clean) in block.iter_mut().zip(self.ready.drain(..n)) {
            *x = clean;
        }
    }
    /// Adds the silence that blocks of `n` samples will need: if they all have this size, the worst
    /// case is known at once. The second time, they do not: a whole frame covers everything.
    fn refill(&mut self, n: usize) {
        let frame = longest_block(self.rate);
        let enough = if self.short == 0 { frame - common_divisor(n, frame) } else { frame };
        let missing = (n - self.ready.len()).max(enough.saturating_sub(self.reserve));
        for _ in 0..missing {
            self.ready.push_front(0.);
        }
        self.reserve += missing;
        self.short += 1;
    }
}

fn common_divisor(a: usize, b: usize) -> usize {
    if b == 0 { a } else { common_divisor(b, a % b) }
}

/// Noise reduction of a voice of one or two channels, which starts, stops and changes network without
/// a click.
pub struct NoiseReduction {
    channels: Box<[Channel]>,
    /// One channel of the block under way.
    block: Box<[f32]>,
    /// Share of the clean voice in the result.
    mix: Fade,
    /// Samples heard since the start. A network hears 100 ms before being heard: its first answers are
    /// worth nothing.
    heard: usize,
    warm_up: usize,
}

impl NoiseReduction {
    pub fn new(rate: u32, channels: usize, strength: f32, quick: bool) -> Self {
        let mut unit = Self {
            channels: (0..channels.min(2)).map(|_| Channel::new(rate, quick)).collect(),
            block: vec![0.; longest_block(rate)].into(),
            mix: Fade::new(0., 20., rate),
            heard: 0,
            warm_up: rate as usize / 10,
        };
        unit.begin(strength, quick);
        unit
    }

    /// Starts a new sound. If it must be clean, it is from its first sample.
    pub fn begin(&mut self, strength: f32, quick: bool) {
        self.channels.iter_mut().for_each(|c| c.restart(quick));
        let on = strength > 0.;
        self.mix.value = if on { 1. } else { 0. };
        self.heard = if on { self.warm_up } else { 0 };
    }

    /// The voice goes round the networks: they will start again from nothing.
    pub fn stop(&mut self) {
        self.mix.value = 0.;
        self.heard = 0;
    }

    /// Cleans a block of at most [`longest_block`] frames, in place. `strength` goes from 0 to 100.
    pub fn run<const W: usize>(&mut self, frames: &mut [[f32; W]], strength: f32, quick: bool) {
        // Either off, or on the way to the other network.
        let cleaner = &self.channels[0].cleaner;
        let leaving = strength <= 0. || cleaner.use_quick != (quick || cleaner.precise.is_none());
        if leaving && self.mix.value == 0. {
            self.heard = 0;
            if strength <= 0. {
                return;
            }
        }
        if self.heard == 0 {
            self.channels.iter_mut().for_each(|c| c.restart(quick));
        }
        let audible = !leaving && self.heard >= self.warm_up;
        let start = self.mix;
        for (i, channel) in self.channels.iter_mut().take(W).enumerate() {
            let block = &mut self.block[..frames.len()];
            for (x, frame) in block.iter_mut().zip(frames.iter()) {
                *x = frame[i];
            }
            channel.run(block, strength.max(1.));
            self.mix = start;
            for (clean, frame) in block.iter().zip(frames.iter_mut()) {
                let mix = self.mix.toward(audible);
                frame[i] = if mix == 1. { *clean } else { frame[i] + (clean - frame[i]) * mix };
            }
        }
        self.heard = self.heard.saturating_add(frames.len());
    }

    /// Delay in frames.
    pub fn latency(&self) -> usize {
        self.channels[0].latency()
    }

    /// Probability that someone is speaking, from 0 to 1.
    pub fn speech(&self) -> Option<f32> {
        self.channels.iter().map(|c| c.cleaner.speech).reduce(f32::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gain_to_db;

    fn noise(seed: &mut u32) -> f32 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 17;
        *seed ^= *seed << 5;
        *seed as f32 / u32::MAX as f32 * 2. - 1.
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    fn hiss(n: usize, level: f32) -> Vec<f32> {
        let mut seed = 5;
        (0..n).map(|_| noise(&mut seed) * level).collect()
    }

    /// Cleans a whole sound at once. Windows hands it over by blocks whose sizes come in turn; the voice
    /// chain cuts the longest ones.
    fn clean(
        unit: &mut NoiseReduction,
        sound: &[f32],
        strength: f32,
        quick: bool,
        sizes: &[usize],
    ) -> Vec<f32> {
        let mut result = sound.to_vec();
        let longest = unit.block.len();
        let mut rest = &mut result[..];
        for size in sizes.iter().cycle() {
            let (block, others) = rest.split_at_mut((*size).min(rest.len()));
            for block in block.chunks_mut(longest) {
                unit.run(block.as_chunks_mut::<1>().0, strength, quick);
            }
            rest = others;
            if rest.is_empty() {
                break;
            }
        }
        result
    }

    #[test]
    fn a_steady_hiss_is_clearly_reduced_at_every_rate() {
        for rate in [16_000, 44_100, 48_000, 96_000] {
            for quick in [false, true] {
                let mut unit = NoiseReduction::new(rate, 1, 90., quick);
                let sound = hiss(rate as usize * 3, 0.003);
                let result = clean(&mut unit, &sound, 90., quick, &[rate as usize / 100]);
                let last = rate as usize * 2..;
                let gain = gain_to_db(rms(&result[last.clone()]) / rms(&sound[last]));
                assert!(gain < if quick { -16. } else { -36. }, "{rate} Hz, quick {quick}: {gain} dB");
            }
        }
    }

    #[test]
    fn the_announced_delay_is_the_real_one() {
        // At the lowest strength, enough of the original sound remains to find it again.
        for (rate, blocks) in
            [(48_000, 480), (48_000, 448), (48_000, 128), (44_100, 441), (44_100, 448), (96_000, 960)]
        {
            for quick in [false, true] {
                let mut unit = NoiseReduction::new(rate, 1, 1., quick);
                let sound = hiss(rate as usize, 0.05);
                let result = clean(&mut unit, &sound, 1., quick, &[blocks]);
                let told = unit.latency();
                let likeness = |lag: usize| -> f32 {
                    sound[4_000..24_000].iter().zip(&result[4_000 + lag..]).map(|(a, b)| a * b).sum()
                };
                let best = (told.saturating_sub(40)..told + 40)
                    .max_by(|a, b| likeness(*a).total_cmp(&likeness(*b)))
                    .unwrap();
                assert!(best.abs_diff(told) <= 1, "{rate} Hz, {blocks}, quick {quick}: {best}, not {told}");
            }
        }
    }

    #[test]
    fn whole_frames_add_no_reserve_and_others_as_little_as_possible() {
        let delay = |rate: u32, sizes: &[usize], quick| {
            let mut unit = NoiseReduction::new(rate, 1, 50., quick);
            clean(&mut unit, &hiss(rate as usize / 2, 0.01), 50., quick, sizes);
            unit.latency()
        };
        assert_eq!(delay(48_000, &[480], false), 1_440);
        assert_eq!(delay(48_000, &[480], true), 480);
        assert_eq!(delay(48_000, &[240], true), 480 + 240);
        assert_eq!(delay(48_000, &[448], true), 480 + 448);
        assert_eq!(delay(48_000, &[128], true), 480 + 448);
        assert!(delay(48_000, &[100, 37, 211, 480, 1], true) <= 480 + 480);
        // 10 ms at 44.1 kHz: only the conversion filters, 15 samples on each side, and one for rounding.
        assert!(delay(44_100, &[441], true) <= 441 + 15 + 14 + 2);
        assert!(delay(44_100, &[448], true) <= 441 + 15 + 14 + 2 + 434);
    }

    #[test]
    fn the_size_of_the_blocks_only_changes_the_delay() {
        let sound = hiss(48_000, 0.02);
        for quick in [false, true] {
            let render = |sizes: &[usize]| {
                let mut unit = NoiseReduction::new(48_000, 1, 70., quick);
                let result = clean(&mut unit, &sound, 70., quick, sizes);
                result[unit.latency()..][..40_000].to_vec()
            };
            let wanted = render(&[480]);
            for sizes in [&[1][..], &[128], &[441], &[448], &[7, 300, 480]] {
                assert!(render(sizes) == wanted, "blocks of {sizes:?}, quick {quick}");
            }
        }
    }

    #[test]
    fn starting_stopping_and_changing_network_never_clicks() {
        let sound: Vec<f32> = (0..6 * 38_400)
            .map(|i| (std::f32::consts::TAU * 200. * i as f32 / 48_000.).sin() * 0.2)
            .collect();
        let mut unit = NoiseReduction::new(48_000, 1, 0., false);
        let steps = [(0., false), (60., false), (60., true), (0., true), (80., true), (30., false)];
        let mut result = Vec::new();
        for (part, (strength, quick)) in sound.chunks(38_400).zip(steps) {
            result.extend(clean(&mut unit, part, strength, quick, &[480]));
        }
        // Untouched as long as it is off, once the fade is over.
        assert!(result[..38_400] == sound[..38_400] && result[117_000..153_600] == sound[117_000..153_600]);
        // The steepest slope of this sine is 0.0052 per sample.
        for (i, pair) in result.windows(2).enumerate() {
            assert!((pair[1] - pair[0]).abs() < 0.012, "jump at {i}: {pair:?}");
        }
    }
}
