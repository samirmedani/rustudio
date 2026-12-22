//! Chain of an output: gain, headphone correction, equalizer, leveling, balance, limiter. When it
//! is off, the sound goes through untouched, without delay.

use crate::dynamics::{Compressor, CompressorParams, Glide, Leveler, LevelerParams};
use crate::eq::Equalizer;
use crate::level::Meter;
use crate::limiter::Limiter;
use crate::params::{OUTPUT_BANDS, OutputParams};
use crate::{MAX_CHANNELS, TICK, bounded, db_to_gain};

/// Levels shown by the interface, in decibels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OutputMeters {
    /// Left and right peaks of the output (the only channel in mono).
    pub left: f32,
    pub right: f32,
    /// Reduction by the limiter, positive.
    pub limiter: f32,
    /// Action of the leveling, signed.
    pub leveler: f32,
    /// Loudness of what is playing, in LUFS.
    pub loudness: f32,
}

pub struct Output {
    channels: usize,
    wanted: OutputParams,
    phase: usize,
    preamp: Glide,
    correction: Equalizer<OUTPUT_BANDS>,
    eq: Equalizer<OUTPUT_BANDS>,
    leveler: Leveler,
    compressor: Compressor,
    /// Left-right matrix: shares of the channel itself and of the opposite channel.
    own: [Glide; 2],
    other: [Glide; 2],
    limiter: Limiter,
    ceiling: f32,
    engaged: f32,
    step: f32,
    peaks: [f32; 2],
    meters: [Meter; 2],
    limited: f32,
    fall: f32,
}

/// Side of a channel in the channel order of Windows: left, right, or nothing for the middle.
fn side(channel: usize, channels: usize) -> Option<usize> {
    // The front pair comes first, then the middle channels (centre, bass, back centre), then pairs.
    let middle = match channels {
        1 => return None,
        2 | 4 => 0,
        3 | 5 => 1,
        7 => 3,
        _ => 2,
    };
    match channel {
        0 | 1 => Some(channel),
        _ if channel < 2 + middle => None,
        _ => Some((channel - middle) % 2),
    }
}

impl Output {
    pub fn new(rate: u32, channels: usize, params: OutputParams) -> Option<Self> {
        if !crate::RATES.contains(&rate) || !(1..=MAX_CHANNELS).contains(&channels) {
            return None;
        }
        let p = params.sanitized();
        let mut output = Self {
            channels,
            wanted: p,
            phase: 0,
            preamp: Glide::default(),
            correction: Equalizer::new(rate, &p.correction),
            eq: Equalizer::new(rate, &p.eq),
            leveler: Leveler::new(rate, 2.5, 14., 700.),
            compressor: Compressor::new(rate, &CompressorParams::default()),
            own: [Glide::default(); 2],
            other: [Glide::default(); 2],
            limiter: Limiter::new(rate),
            ceiling: db_to_gain(p.ceiling),
            engaged: if p.on { 1. } else { 0. },
            step: 1_000. / (10. * rate as f32),
            peaks: [0.; 2],
            meters: [Meter::new(rate); 2],
            limited: 0.,
            fall: 40. * TICK as f32 / rate as f32,
        };
        output.preamp.jump(db_to_gain(p.preamp));
        for (i, (own, other)) in output.matrix().into_iter().enumerate() {
            output.own[i].jump(own);
            output.other[i].jump(other);
        }
        Some(output)
    }

    pub fn set(&mut self, params: OutputParams) {
        self.wanted = params.sanitized();
    }

    /// Delay added by the current settings, in frames.
    pub fn latency(&self) -> usize {
        if self.wanted.on { self.limiter.latency() } else { 0 }
    }

    fn matrix(&self) -> [(f32, f32); 2] {
        let p = &self.wanted;
        let gains = [(1. - p.balance).min(1.), (1. + p.balance).min(1.)];
        // Mono only applies to stereo: a 5.1 mix keeps its channels.
        let mono = p.mono && self.channels == 2;
        gains.map(|g| if mono { (g * 0.5, g * 0.5) } else { (g, 0.) })
    }

    /// Processes interleaved frames, in place.
    pub fn process(&mut self, buffer: &mut [f32]) {
        match self.channels {
            1 => self.run::<1>(buffer),
            2 => self.run::<2>(buffer),
            3 => self.run::<3>(buffer),
            4 => self.run::<4>(buffer),
            5 => self.run::<5>(buffer),
            6 => self.run::<6>(buffer),
            7 => self.run::<7>(buffer),
            _ => self.run::<8>(buffer),
        }
    }

    fn run<const L: usize>(&mut self, buffer: &mut [f32]) {
        let mut frames = buffer.as_chunks_mut::<L>().0;
        while !frames.is_empty() {
            let n = (TICK - self.phase).min(frames.len());
            let (now, later) = std::mem::take(&mut frames).split_at_mut(n);
            frames = later;
            self.segment(now);
            self.phase += n;
            if self.phase == TICK {
                self.phase = 0;
                self.tick();
            }
        }
    }

    fn segment<const L: usize>(&mut self, io: &mut [[f32; L]]) {
        let on = self.wanted.on;
        if on || self.engaged > 0. {
            let mut buffer = [[0f32; L]; TICK];
            let frames = &mut buffer[..io.len()];
            frames.copy_from_slice(io);
            for x in frames.as_flattened_mut() {
                *x = if x.is_finite() { x.clamp(-16., 16.) } else { 0. };
            }
            self.preamp.run(frames);
            self.correction.run(frames);
            self.eq.run(frames);
            self.leveler.listen(frames);
            self.leveler.run(frames);
            self.compressor.listen(frames);
            self.compressor.run(frames);
            self.balance(frames);
            self.limiter.run(frames, self.ceiling);
            if on && self.engaged == 1. {
                io.copy_from_slice(frames);
            } else {
                for (frame, wet) in io.iter_mut().zip(frames.iter()) {
                    self.engaged = if on {
                        (self.engaged + self.step).min(1.)
                    } else {
                        (self.engaged - self.step).max(0.)
                    };
                    for (x, y) in frame.iter_mut().zip(wet) {
                        let dry = if x.is_finite() { *x } else { 0. };
                        *x = dry * (1. - self.engaged) + y * self.engaged;
                    }
                }
            }
        }
        for frame in io.iter() {
            for (ch, x) in frame.iter().enumerate() {
                match side(ch, L) {
                    Some(s) => self.peaks[s] = self.peaks[s].max(x.abs()),
                    None => self.peaks = self.peaks.map(|p| p.max(x.abs())),
                }
            }
        }
    }

    fn balance<const L: usize>(&mut self, frames: &mut [[f32; L]]) {
        let idle = self.own.iter().all(Glide::is_unity) && self.other.iter().all(Glide::is_zero);
        if idle || L == 1 {
            return;
        }
        for frame in frames {
            let own = [self.own[0].advance(), self.own[1].advance()];
            let other = [self.other[0].advance(), self.other[1].advance()];
            if L == 2 {
                let (l, r) = (frame[0], frame[1]);
                frame[0] = l * own[0] + r * other[0];
                frame[1] = r * own[1] + l * other[1];
            } else {
                for (ch, x) in frame.iter_mut().enumerate() {
                    if let Some(s) = side(ch, L) {
                        *x *= own[s];
                    }
                }
            }
        }
    }

    fn tick(&mut self) {
        let p = self.wanted;
        self.preamp.aim_softly(db_to_gain(p.preamp));
        self.correction.set(&p.correction);
        self.correction.tick();
        self.eq.set(&p.eq);
        self.eq.tick();
        // Leveling: a slow correction towards a common loudness, and a gentle compressor for sudden
        // loud sounds. Silence and very quiet ambiences are not raised.
        let amount = p.leveling / 100.;
        let audible = self.leveler.lufs() > -52.;
        self.leveler.tick(&LevelerParams { on: amount > 0., target: -22., range: 12. * amount }, audible);
        self.compressor.tick(&CompressorParams {
            on: amount > 0.,
            threshold: -20.,
            ratio: 1. + 3. * amount,
            knee: 12.,
            attack: 10.,
            release: 240.,
            makeup: 0.,
        });
        for (i, (own, other)) in self.matrix().into_iter().enumerate() {
            self.own[i].aim_softly(own);
            self.other[i].aim_softly(other);
        }
        self.ceiling += (db_to_gain(p.ceiling) - self.ceiling) * 0.1;
        for (meter, top) in self.meters.iter_mut().zip(&mut self.peaks) {
            meter.tick(std::mem::take(top));
        }
        self.limited = self.limiter.take_reduction().max(self.limited - self.fall);
    }

    pub fn meters(&self) -> OutputMeters {
        OutputMeters {
            left: self.meters[0].db(),
            right: self.meters[1].db(),
            limiter: self.limited,
            leveler: self.leveler.correction() - self.compressor.reduction(),
            loudness: bounded(self.leveler.lufs(), -120., 12., -120.),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eq::Band;
    use crate::gain_to_db;
    use crate::svf::Shape;
    use std::f32::consts::TAU;

    fn tone(hz: f32, level: f32, n: usize, channels: usize) -> Vec<f32> {
        (0..n)
            .flat_map(|i| std::iter::repeat_n((TAU * hz * i as f32 / 48_000.).sin() * level, channels))
            .collect()
    }

    fn top(x: &[f32]) -> f32 {
        gain_to_db(x.iter().fold(0f32, |m, v| m.max(v.abs())))
    }

    #[test]
    fn when_off_the_output_is_identical_to_the_bit() {
        for channels in 1..=8 {
            let mut output = Output::new(48_000, channels, OutputParams::default()).unwrap();
            let mut buffer = tone(500., 0.7, 2_000, channels);
            let before = buffer.clone();
            output.process(&mut buffer);
            assert_eq!(buffer, before);
        }
    }

    #[test]
    fn the_equalizer_acts_on_every_channel_and_the_ceiling_holds() {
        let mut p = OutputParams { on: true, ..OutputParams::default() };
        p.eq[0] = Band::new(Shape::Bell, 1_000., 6., 1.);
        p.correction[0] = Band::new(Shape::Bell, 1_000., 3., 1.);
        for channels in [1, 2, 6, 8] {
            let mut output = Output::new(48_000, channels, p).unwrap();
            let mut quiet = tone(1_000., 0.1, 24_000, channels);
            output.process(&mut quiet);
            for ch in 0..channels {
                let lane: Vec<f32> = quiet.iter().skip(ch).step_by(channels).copied().collect();
                assert!((top(&lane[12_000..]) - (-20. + 9.)).abs() < 0.1, "channel {ch}/{channels}");
            }
            let mut loud = tone(1_000., 0.9, 24_000, channels);
            output.process(&mut loud);
            assert!(top(&loud) <= -0.5 + 1e-3);
            assert!(output.meters().limiter > 5.);
        }
    }

    #[test]
    fn every_channel_has_its_side() {
        let sides = |channels| -> String {
            let name = |ch| side(ch, channels).map_or('-', |s| ['L', 'R'][s]);
            (0..channels).map(name).collect()
        };
        let all: Vec<String> = (1..=MAX_CHANNELS).map(sides).collect();
        assert_eq!(all, ["-", "LR", "LR-", "LRLR", "LR-LR", "LR--LR", "LR---LR", "LR--LRLR"]);
    }

    #[test]
    fn balance_and_mono_distribute_the_channels() {
        let p = OutputParams { on: true, balance: -1., ..OutputParams::default() };
        let mut output = Output::new(48_000, 2, p).unwrap();
        let mut buffer = tone(400., 0.5, 9_600, 2);
        output.process(&mut buffer);
        assert!(buffer.as_chunks::<2>().0.iter().all(|f| f[1] == 0.));
        output.set(OutputParams { on: true, mono: true, ..OutputParams::default() });
        let mut buffer: Vec<f32> =
            (0..48_000).flat_map(|i| [(TAU * 400. * i as f32 / 48_000.).sin() * 0.5, 0.]).collect();
        output.process(&mut buffer);
        let tail = &buffer[48_000..];
        assert!(tail.as_chunks::<2>().0.iter().all(|f| (f[0] - f[1]).abs() < 1e-6));
        assert!((top(tail) + 12.04).abs() < 0.05);
    }

    #[test]
    fn leveling_brings_loud_and_quiet_passages_closer() {
        let p = OutputParams { on: true, leveling: 100., ..OutputParams::default() };
        let gap = |p: OutputParams| {
            let mut output = Output::new(48_000, 2, p).unwrap();
            let mut quiet = tone(700., 0.02, 480_000, 2);
            output.process(&mut quiet);
            let mut loud = tone(700., 0.6, 480_000, 2);
            output.process(&mut loud);
            top(&loud[900_000..]) - top(&quiet[900_000..])
        };
        let (before, after) = (gap(OutputParams { leveling: 0., ..p }), gap(p));
        assert!((before - 29.5).abs() < 0.2, "{before}");
        assert!(after < before - 15., "{after} instead of {before}");
    }

    #[test]
    fn turning_it_on_and_off_makes_no_click() {
        let mut p = OutputParams { on: true, preamp: -6., ..OutputParams::default() };
        p.eq[2] = Band::new(Shape::LowShelf, 150., 9., 0.7);
        let mut output = Output::new(48_000, 2, OutputParams::default()).unwrap();
        let mut buffer = tone(150., 0.3, 48_000, 2);
        for (i, block) in buffer.chunks_mut(2 * 480).enumerate() {
            output.set(if (i / 20) % 2 == 0 { OutputParams::default() } else { p });
            output.process(block);
        }
        let lane: Vec<f32> = buffer.iter().step_by(2).copied().collect();
        for pair in lane.windows(2) {
            assert!((pair[1] - pair[0]).abs() < 0.015);
        }
    }
}
