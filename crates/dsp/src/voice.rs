//! The whole chain of a microphone.
//!
//! Gain, low cut, noise reduction, gate, equalizer, de-esser, compressor, automatic level, output,
//! added sounds, limiter. Chain off: the microphone goes through untouched, without any delay.

use crate::denoise::NoiseReduction;
use crate::dynamics::{Compressor, DeEsser, Gate, Glide, Leveler};
use crate::eq::{Band, Equalizer};
use crate::level::{Meter, peak};
use crate::limiter::Limiter;
use crate::params::{Source, VOICE_BANDS, VoiceParams};
use crate::svf::Shape;
use crate::{Fade, TICK, bounded, db_to_gain, longest_block};
use std::ops::Range;

/// Levels shown by the window, in decibels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VoiceMeters {
    pub input: f32,
    pub output: f32,
    /// Reductions, in positive decibels.
    pub gate: f32,
    pub compressor: f32,
    pub deesser: f32,
    pub limiter: f32,
    /// Correction of the automatic level, either way.
    pub leveler: f32,
    /// Loudness of the processed voice, in LUFS.
    pub loudness: f32,
    /// Probability that someone is speaking, from 0 to 1.
    pub speech: f32,
}

pub struct Voice {
    rate: u32,
    channels: usize,
    wanted: VoiceParams,
    /// Settings in use: those wanted, or the neutral chain when it is off.
    params: VoiceParams,
    source: Source,
    /// Frames since the last tick.
    phase: usize,
    /// Block under way, one or two channels of voice.
    scratch: Vec<f32>,
    gain: Glide,
    low_cut: Equalizer<2>,
    noise: NoiseReduction,
    gate: Gate,
    eq: Equalizer<VOICE_BANDS>,
    deesser: DeEsser,
    compressor: Compressor,
    leveler: Leveler,
    output: Glide,
    limiter: Limiter,
    ceiling: f32,
    /// Share of the processed signal in the result.
    engaged: Fade,
    /// Opening of the microphone: 0 during a cut or a change of source.
    open: Fade,
    /// Frames left during which added sounds keep the chain on.
    injecting: usize,
    peaks: [f32; 2],
    meters: [Meter; 2],
    limited: f32,
}

fn low_cut_bands(hz: f32) -> [Band; 2] {
    // Two Butterworth stages: 24 dB per octave, without a bump.
    [0.541_196, 1.306_563].map(|q| Band { on: hz > 0., ..Band::new(Shape::LowCut, hz.max(20.), 0., q) })
}

/// Cuts `n` frames at every tick, `phase` frames after the last one. Each part says if a tick ends it.
fn ticks(phase: usize, n: usize) -> impl Iterator<Item = (Range<usize>, bool)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let from = at;
        let left = if from == 0 { TICK - phase } else { TICK };
        at = (from + left).min(n);
        (from < n).then_some((from..at, at - from == left))
    })
}

/// A sample that is a number, and a sensible one.
#[inline]
fn clean(x: f32) -> f32 {
    if x.is_finite() { x.clamp(-16., 16.) } else { 0. }
}

impl Voice {
    pub fn new(rate: u32, channels: usize, params: VoiceParams) -> Option<Self> {
        if !crate::RATES.contains(&rate) || !(1..=crate::MAX_CHANNELS).contains(&channels) {
            return None;
        }
        let wanted = params.sanitized();
        let p = if wanted.on { wanted } else { wanted.neutral() };
        let mut gain = Glide::default();
        gain.jump(db_to_gain(p.gain));
        let mut output = Glide::default();
        output.jump(db_to_gain(p.output));
        Some(Self {
            rate,
            channels,
            wanted,
            params: p,
            source: p.source,
            phase: 0,
            scratch: vec![0.; 2 * longest_block(rate)],
            gain,
            low_cut: Equalizer::new(rate, &low_cut_bands(p.low_cut)),
            noise: NoiseReduction::new(rate, channels, p.denoise, p.denoise_quick),
            gate: Gate::new(rate),
            eq: Equalizer::new(rate, &p.eq),
            deesser: DeEsser::new(rate),
            compressor: Compressor::new(rate, &p.compressor),
            leveler: Leveler::new(rate, 3., 9., 500.),
            output,
            limiter: Limiter::new(rate),
            ceiling: db_to_gain(p.ceiling),
            engaged: Fade::new(if wanted.on || wanted.muted { 1. } else { 0. }, 10., rate),
            open: Fade::new(if wanted.muted { 0. } else { 1. }, 4., rate),
            injecting: 0,
            peaks: [0.; 2],
            meters: [Meter::new(rate); 2],
            limited: 0.,
        })
    }

    pub fn set(&mut self, params: VoiceParams) {
        self.wanted = params.sanitized();
        self.params = if self.wanted.on { self.wanted } else { self.wanted.neutral() };
    }

    /// Delay added by the current settings, in frames.
    pub fn latency(&self) -> usize {
        if !self.wanted.on {
            return 0;
        }
        self.limiter.latency() + if self.wanted.denoise > 0. { self.noise.latency() } else { 0 }
    }

    /// Processes interleaved frames, in place. `inject` holds one mono sample per frame to add to the
    /// voice (soundboard, sound of a program), or nothing.
    pub fn process(&mut self, buffer: &mut [f32], inject: &[f32]) {
        let channels = self.channels;
        let longest = longest_block(self.rate);
        let whole = buffer.len() / channels * channels;
        let mut inject = inject.chunks(longest);
        let mut scratch = std::mem::take(&mut self.scratch);
        for block in buffer[..whole].chunks_mut(longest * channels) {
            let sounds = inject.next().unwrap_or(&[]);
            if self.source != self.params.source && (self.open.value == 0. || self.engaged.value == 0.) {
                // The source changes while nobody can hear it.
                self.source = self.params.source;
                self.noise.begin(self.params.denoise, self.params.denoise_quick);
            }
            if self.source == Source::Stereo && channels >= 2 {
                self.block(block, sounds, scratch.as_chunks_mut::<2>().0);
            } else {
                self.block(block, sounds, scratch.as_chunks_mut::<1>().0);
            }
        }
        self.scratch = scratch;
    }

    fn block<const W: usize>(&mut self, io: &mut [f32], sounds: &[f32], scratch: &mut [[f32; W]]) {
        let channels = self.channels;
        let n = io.len() / channels;
        let frames = &mut scratch[..n];
        if sounds.iter().any(|x| *x != 0.) {
            self.injecting = self.rate as usize / 2;
        }
        let wanted = self.wanted.on || self.wanted.muted || self.injecting > 0;
        // Chain off: the voice leaves as it came. Only the meters go on.
        let off = !wanted && self.engaged.value == 0.;

        for (frame, voice) in io.chunks_exact(channels).zip(frames.iter_mut()) {
            if W == 2 {
                *voice = std::array::from_fn(|i| clean(frame[i]));
            } else {
                *voice = [match self.source {
                    Source::Left => clean(frame[0]),
                    Source::Right if channels > 1 => clean(frame[1]),
                    _ => frame.iter().map(|x| clean(*x)).sum::<f32>() / channels as f32,
                }; W];
            }
        }
        for (part, tick) in ticks(self.phase, n) {
            let frames = &mut frames[part];
            self.peaks[0] = self.peaks[0].max(peak(frames));
            if !off {
                self.gain.run(frames);
                self.low_cut.run(frames);
            }
            if tick {
                self.tick_before();
            }
        }

        // On the whole block at once: a frame that comes complete leaves without waiting.
        if off {
            self.noise.stop();
        } else {
            self.noise.run(frames, self.params.denoise, self.params.denoise_quick);
        }

        let open = !self.wanted.muted && (self.source == self.params.source || !wanted);
        for (part, tick) in ticks(self.phase, n) {
            let frames = &mut frames[part.clone()];
            if !off {
                self.shape(frames);
                for (frame, i) in frames.iter_mut().zip(part.clone()) {
                    let opening = self.open.toward(open);
                    let sound = sounds.get(i).map_or(0., |x| clean(*x));
                    frame.iter_mut().for_each(|x| *x = *x * opening + sound);
                }
                self.limiter.run(frames, self.ceiling);
                let io = io[part.start * channels..part.end * channels].chunks_exact_mut(channels);
                for (io, frame) in io.zip(frames.iter()) {
                    let mix = self.engaged.toward(wanted);
                    for (i, x) in io.iter_mut().enumerate() {
                        let wet = frame[i % W];
                        *x = if mix == 1. { wet } else { clean(*x) * (1. - mix) + wet * mix };
                    }
                }
            }
            self.peaks[1] = self.peaks[1].max(peak(frames));
            if tick {
                self.tick_after();
            }
        }
        self.phase = (self.phase + n) % TICK;
        self.injecting = self.injecting.saturating_sub(n);
    }

    /// From the gate to the output gain.
    fn shape<const W: usize>(&mut self, frames: &mut [[f32; W]]) {
        self.gate.listen(frames);
        self.gate.run(frames);
        self.eq.run(frames);
        self.deesser.listen(frames);
        self.deesser.run(frames);
        self.compressor.listen(frames);
        self.compressor.run(frames);
        self.leveler.listen(frames);
        self.leveler.run(frames);
        self.output.run(frames);
    }

    /// Moves the controls of what comes before the noise reduction.
    fn tick_before(&mut self) {
        self.gain.aim_softly(db_to_gain(self.params.gain));
        self.low_cut.set(&low_cut_bands(self.params.low_cut));
        self.low_cut.tick();
        self.meters[0].tick(std::mem::take(&mut self.peaks[0]));
    }

    /// Moves the controls of what comes after.
    fn tick_after(&mut self) {
        let p = &self.params;
        self.gate.tick(&p.gate);
        self.eq.set(&p.eq);
        self.eq.tick();
        self.deesser.tick(p.deesser);
        self.compressor.tick(&p.compressor);
        self.leveler.tick(&p.leveler, self.gate.is_open());
        self.output.aim_softly(db_to_gain(p.output));
        self.ceiling += (db_to_gain(p.ceiling) - self.ceiling) * 0.1;
        self.meters[1].tick(std::mem::take(&mut self.peaks[1]));
        // Falls by 40 dB per second, to stay readable.
        let fall = 40. * TICK as f32 / self.rate as f32;
        self.limited = self.limiter.take_reduction().max(self.limited - fall);
    }

    pub fn meters(&self) -> VoiceMeters {
        let heard = if self.gate.is_open() { 1. } else { 0. };
        VoiceMeters {
            input: self.meters[0].db(),
            output: self.meters[1].db(),
            gate: self.gate.reduction(),
            compressor: self.compressor.reduction(),
            deesser: self.deesser.reduction(),
            limiter: self.limited,
            leveler: self.leveler.correction(),
            loudness: bounded(self.leveler.lufs(), -120., 12., -120.),
            speech: if self.params.denoise > 0. { self.noise.speech().unwrap_or(heard) } else { heard },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dynamics::{CompressorParams, GateParams, LevelerParams};
    use crate::gain_to_db;
    use std::f32::consts::TAU;

    fn full() -> VoiceParams {
        let mut p = VoiceParams {
            on: true,
            gain: 6.,
            low_cut: 80.,
            denoise: 80.,
            gate: GateParams { on: true, ..GateParams::default() },
            deesser: 40.,
            compressor: CompressorParams { on: true, makeup: 4., ..CompressorParams::default() },
            leveler: LevelerParams { on: true, ..LevelerParams::default() },
            ..VoiceParams::default()
        };
        p.eq[3].db = 3.;
        p
    }

    /// Made-up voice: a moving pitch, harmonics and syllables.
    fn speech(n: usize, rate: f32) -> Vec<f32> {
        (0..n)
            .map(|i| {
                let t = i as f32 / rate;
                let syllable = (TAU * 3.5 * t).sin().max(0.);
                let f0 = 120. + 12. * (TAU * 0.7 * t).sin();
                (1..18).map(|h| (TAU * f0 * h as f32 * t).sin() / h as f32).sum::<f32>() * syllable * 0.08
            })
            .collect()
    }

    fn stereo(mono: &[f32]) -> Vec<f32> {
        mono.iter().flat_map(|x| [*x, *x * 0.5]).collect()
    }

    #[test]
    fn switched_off_the_chain_gives_the_signal_back_to_the_last_bit() {
        let mut voice = Voice::new(48_000, 2, VoiceParams::default()).unwrap();
        let mut buffer = stereo(&speech(9_600, 48_000.));
        let before = buffer.clone();
        for block in buffer.chunks_mut(2 * 137) {
            voice.process(block, &[]);
        }
        assert_eq!(buffer, before);
        assert_eq!(voice.latency(), 0);
    }

    #[test]
    fn the_result_does_not_depend_on_how_blocks_are_cut() {
        let source = stereo(&speech(24_000, 48_000.));
        let render = |block: usize| {
            // The delay of the noise reduction does depend on it: see its own tests.
            let mut voice = Voice::new(48_000, 2, VoiceParams { denoise: 0., ..full() }).unwrap();
            let mut buffer = source.clone();
            for part in buffer.chunks_mut(2 * block) {
                voice.process(part, &[]);
            }
            buffer
        };
        let reference = render(480);
        for block in [1, 7, 128, 441, 4_800] {
            assert_eq!(render(block), reference, "blocks of {block} frames");
        }
    }

    #[test]
    fn the_output_stays_finite_and_below_the_ceiling_whatever_happens() {
        for rate in [16_000, 44_100, 48_000, 192_000] {
            let mut voice = Voice::new(rate, 1, full()).unwrap();
            let mut buffer: Vec<f32> =
                speech(rate as usize / 2, rate as f32).iter().map(|x| x * 40.).collect();
            buffer[100] = f32::NAN;
            buffer[200] = f32::INFINITY;
            buffer[300] = -1e30;
            for block in buffer.chunks_mut(rate as usize / 100) {
                voice.process(block, &[]);
            }
            let top = buffer[rate as usize / 50..].iter().fold(0f32, |m, x| m.max(x.abs()));
            assert!(buffer.iter().all(|x| x.is_finite()));
            assert!(top <= db_to_gain(-1.) + 1e-6, "{rate} Hz: {}", gain_to_db(top));
        }
    }

    #[test]
    fn switching_on_off_and_to_another_source_never_clicks() {
        let mut voice = Voice::new(48_000, 2, VoiceParams::default()).unwrap();
        let mut buffer: Vec<f32> = (0..96_000)
            .flat_map(|i| {
                let x = (TAU * 220. * i as f32 / 48_000.).sin() * 0.2;
                [x, x]
            })
            .collect();
        let steps = [
            VoiceParams::default(),
            VoiceParams { on: true, gain: 3., ..VoiceParams::default() },
            VoiceParams { on: true, gain: 3., source: Source::Left, ..VoiceParams::default() },
            VoiceParams { on: true, gain: 3., source: Source::Left, muted: true, ..VoiceParams::default() },
            VoiceParams { on: true, gain: 3., denoise: 5., ..VoiceParams::default() },
            VoiceParams { on: false, muted: true, ..VoiceParams::default() },
            VoiceParams::default(),
            full(),
        ];
        for (block, p) in buffer.chunks_mut(2 * 12_000).zip(steps) {
            voice.set(p);
            for part in block.chunks_mut(2 * 480) {
                voice.process(part, &[]);
            }
        }
        let left: Vec<f32> = buffer.as_chunks::<2>().0.iter().map(|f| f[0]).collect();
        // The slope of the loudest sine is 0.018 per sample.
        for (i, pair) in left.windows(2).enumerate() {
            let jump = (pair[1] - pair[0]).abs();
            assert!(jump < 0.04, "jump of {jump} at step {}, frame {}", i / 12_000, i % 12_000);
        }
    }

    #[test]
    fn an_added_sound_goes_through_even_with_the_chain_off() {
        let mut voice = Voice::new(48_000, 1, VoiceParams::default()).unwrap();
        let mut buffer = vec![0f32; 60_000];
        let sound: Vec<f32> = (0..24_000).map(|i| (TAU * 440. * i as f32 / 48_000.).sin() * 0.3).collect();
        for (i, block) in buffer.chunks_mut(480).enumerate() {
            voice.process(block, sound.get(i * 480..(i + 1) * 480).unwrap_or(&[]));
        }
        let top = |x: &[f32]| x.iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!((top(&buffer[2_000..20_000]) - 0.3).abs() < 0.01);
        assert_eq!(top(&buffer[26_000..]), 0.);
        assert_eq!(voice.engaged.value, 0.);
    }

    #[test]
    fn the_left_channel_alone_is_heard_on_both_sides() {
        let p = VoiceParams { on: true, source: Source::Left, ..VoiceParams::default() };
        let mut voice = Voice::new(48_000, 2, p).unwrap();
        let mut buffer: Vec<f32> =
            (0..4_800).flat_map(|i| [(TAU * 300. * i as f32 / 48_000.).sin() * 0.4, 0.]).collect();
        voice.process(&mut buffer, &[]);
        assert!(buffer.as_chunks::<2>().0.iter().all(|f| f[0] == f[1]));
        assert!(buffer.iter().fold(0f32, |m, x| m.max(*x)) > 0.39);
    }
}
