//! Dynamics of the voice: gate, compressor, de-esser and automatic level.
//!
//! The detectors read the signal at every frame and compute their control values every [`TICK`]
//! frames; the gain is interpolated between two of these values. The channels of a stereo
//! microphone always get the same gain: the image does not move.

use crate::level::Loudness;
use crate::svf::{self, Coefs, Shape, State};
use crate::{MAX_CHANNELS, TICK, gain_to_db, smoothing};

/// Gain that goes to its target in a straight line, step after step.
#[derive(Clone, Copy, Debug)]
pub struct Glide {
    gain: f32,
    step: f32,
}

impl Default for Glide {
    fn default() -> Self {
        Self { gain: 1., step: 0. }
    }
}

impl Glide {
    #[inline]
    pub fn aim(&mut self, target: f32) {
        // Starting again from the exact value avoids any drift from rounding.
        if (target - self.gain).abs() < 1e-6 {
            (self.gain, self.step) = (target, 0.);
        } else {
            self.step = (target - self.gain) / TICK as f32;
        }
    }

    /// Like [`Self::aim`], in about thirty steps: for a change the user asks for.
    pub fn aim_softly(&mut self, target: f32) {
        let next = self.gain + (target - self.gain) * 0.12;
        self.aim(if (target - next).abs() < 1e-4 { target } else { next });
    }

    pub fn is_zero(&self) -> bool {
        self.gain == 0. && self.step == 0.
    }

    /// Sets the gain without a transition, when a stream opens.
    pub fn jump(&mut self, gain: f32) {
        (self.gain, self.step) = (gain, 0.);
    }

    /// Next value of the gain.
    #[inline]
    pub fn advance(&mut self) -> f32 {
        self.gain += self.step;
        self.gain
    }

    pub fn is_unity(&self) -> bool {
        self.gain == 1. && self.step == 0.
    }

    #[inline]
    pub fn run<const L: usize>(&mut self, frames: &mut [[f32; L]]) {
        if self.is_unity() {
            return;
        }
        for frame in frames {
            let g = self.advance();
            for x in frame {
                *x *= g;
            }
        }
    }
}

/// Gate: lowers the background between sentences, without cutting off the start or end of words.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct GateParams {
    pub on: bool,
    /// Level at which the gate opens, in dBFS.
    pub threshold: f32,
    /// Attenuation when nobody speaks, in decibels.
    pub depth: f32,
    /// How long the gate stays open after the last syllable, in ms.
    pub hold: f32,
    /// How long it takes to close, in ms.
    pub release: f32,
}

impl Default for GateParams {
    fn default() -> Self {
        Self { on: false, threshold: -45., depth: 24., hold: 180., release: 140. }
    }
}

pub struct Gate {
    side: [Coefs; 2],
    memory: [[State; 2]; 1],
    peak: f32,
    envelope: f32,
    fall: f32,
    open: bool,
    held: f32,
    /// Current attenuation, in decibels.
    reduction: f32,
    glide: Glide,
    rate: f32,
}

impl Gate {
    pub fn new(rate: u32) -> Self {
        let r = f64::from(rate);
        Self {
            // The detection ignores hiss and knocks on the desk: it listens to the voice.
            side: [
                Coefs::new(Shape::LowCut, 120., 0., 0.707, r),
                Coefs::new(Shape::HighCut, 7_000., 0., 0.707, r),
            ],
            memory: [[State::default(); 2]],
            peak: 0.,
            envelope: 0.,
            fall: smoothing(25., TICK, rate as f32),
            open: false,
            held: 0.,
            reduction: 0.,
            glide: Glide::default(),
            rate: rate as f32,
        }
    }

    /// Listens to the signal without changing it.
    #[inline]
    pub fn listen<const L: usize>(&mut self, frames: &[[f32; L]]) {
        for frame in frames {
            let mono = frame.iter().sum::<f32>() / L as f32;
            let a = svf::run_one(&self.side[0], &mut self.memory[0][0], mono);
            let b = svf::run_one(&self.side[1], &mut self.memory[0][1], a);
            self.peak = self.peak.max(b.abs());
        }
    }

    pub fn tick(&mut self, p: &GateParams) {
        let peak = std::mem::take(&mut self.peak);
        self.envelope =
            if peak > self.envelope { peak } else { self.envelope + (peak - self.envelope) * self.fall };
        let level = gain_to_db(self.envelope);
        let ms = TICK as f32 * 1_000. / self.rate;
        if level >= p.threshold {
            self.open = true;
            self.held = p.hold;
        } else if self.open && level < p.threshold - 4. {
            // It closes four decibels lower: a voice right at the threshold cannot make it flutter.
            self.held -= ms;
            self.open = self.held > 0.;
        }
        let target = if !p.on || self.open { 0. } else { p.depth };
        if target < self.reduction {
            // Fully open in 2 ms.
            self.reduction = (self.reduction - p.depth.max(1.) * ms / 2.).max(target);
        } else {
            let k = 1. - (-ms / (p.release.max(1.) / 3.)).exp();
            self.reduction += (target - self.reduction) * k;
            if (target - self.reduction).abs() < 0.01 {
                self.reduction = target;
            }
        }
        self.glide.aim(crate::db_to_gain(-self.reduction));
    }

    #[inline]
    pub fn run<const L: usize>(&mut self, frames: &mut [[f32; L]]) {
        self.glide.run(frames);
    }

    pub fn reduction(&self) -> f32 {
        self.reduction
    }

    pub fn is_open(&self) -> bool {
        self.open
    }
}

/// Compressor: brings whispers and shouts closer together.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct CompressorParams {
    pub on: bool,
    pub threshold: f32,
    pub ratio: f32,
    pub knee: f32,
    pub attack: f32,
    pub release: f32,
    pub makeup: f32,
}

impl Default for CompressorParams {
    fn default() -> Self {
        Self { on: false, threshold: -22., ratio: 3., knee: 8., attack: 6., release: 110., makeup: 0. }
    }
}

impl CompressorParams {
    /// Steady-state gain reduction (positive) for an input level, knee included.
    pub fn reduction_at(&self, db: f32) -> f32 {
        let slope = 1. - 1. / self.ratio.max(1.);
        let over = db - self.threshold;
        let half = self.knee.max(0.01) / 2.;
        if over <= -half {
            0.
        } else if over >= half {
            over * slope
        } else {
            (over + half).powi(2) / (4. * half) * slope
        }
    }
}

pub struct Compressor {
    peak: f32,
    /// Smoothed reduction: release alone, then attack (decoupled detector, no pumping).
    released: f32,
    reduction: f32,
    glide: Glide,
    makeup: f32,
    slow: f32,
    rate: f32,
}

impl Compressor {
    pub fn new(rate: u32, p: &CompressorParams) -> Self {
        let mut glide = Glide::default();
        let makeup = if p.on { p.makeup } else { 0. };
        glide.gain = crate::db_to_gain(makeup);
        Self {
            peak: 0.,
            released: 0.,
            reduction: 0.,
            glide,
            makeup,
            slow: smoothing(15., TICK, rate as f32),
            rate: rate as f32,
        }
    }

    #[inline]
    pub fn listen<const L: usize>(&mut self, frames: &[[f32; L]]) {
        self.peak = self.peak.max(crate::level::peak(frames));
    }

    pub fn tick(&mut self, p: &CompressorParams) {
        let level = gain_to_db(std::mem::take(&mut self.peak));
        let wanted = if p.on { p.reduction_at(level) } else { 0. };
        let release = smoothing(p.release, TICK, self.rate);
        let attack = smoothing(p.attack, TICK, self.rate);
        self.released = wanted.max(self.released + (wanted - self.released) * release);
        self.reduction += (self.released - self.reduction) * attack;
        if self.reduction < 0.002 && wanted == 0. {
            (self.reduction, self.released) = (0., 0.);
        }
        let makeup = if p.on { p.makeup } else { 0. };
        self.makeup += (makeup - self.makeup) * self.slow;
        if (makeup - self.makeup).abs() < 0.01 {
            self.makeup = makeup;
        }
        self.glide.aim(crate::db_to_gain(self.makeup - self.reduction));
    }

    #[inline]
    pub fn run<const L: usize>(&mut self, frames: &mut [[f32; L]]) {
        self.glide.run(frames);
    }

    pub fn reduction(&self) -> f32 {
        self.reduction
    }
}

/// De-esser: softens "s" and "sh" sounds with a high shelf that only goes down for as long as the
/// sibilant lasts.
pub struct DeEsser {
    detect: Coefs,
    detect_memory: State,
    shelf: Coefs,
    next: Coefs,
    step: Coefs,
    memory: State,
    high: f32,
    full: f32,
    envelopes: [f32; 2],
    reduction: f32,
    ramping: bool,
    attack: f32,
    release: f32,
    window: f32,
    rate: f32,
}

impl DeEsser {
    const SPLIT: f64 = 5_200.;

    pub fn new(rate: u32) -> Self {
        Self {
            detect: Coefs::new(Shape::LowCut, Self::SPLIT, 0., 0.707, rate.into()),
            detect_memory: State::default(),
            shelf: Coefs::BYPASS,
            next: Coefs::BYPASS,
            step: Coefs::BYPASS,
            memory: State::default(),
            high: 0.,
            full: 0.,
            envelopes: [0.; 2],
            reduction: 0.,
            ramping: false,
            attack: smoothing(1.5, TICK, rate as f32),
            release: smoothing(45., TICK, rate as f32),
            window: smoothing(8., TICK, rate as f32),
            rate: rate as f32,
        }
    }

    #[inline]
    pub fn listen<const L: usize>(&mut self, frames: &[[f32; L]]) {
        for frame in frames {
            let mono = frame.iter().sum::<f32>() / L as f32;
            let high = svf::run_one(&self.detect, &mut self.detect_memory, mono);
            self.high += high * high;
            self.full += mono * mono;
        }
    }

    /// `amount`: from 0 (off) to 100.
    pub fn tick(&mut self, amount: f32) {
        self.shelf = self.next;
        let powers = [std::mem::take(&mut self.high), std::mem::take(&mut self.full)];
        for (envelope, power) in self.envelopes.iter_mut().zip(powers) {
            *envelope += (power / TICK as f32 - *envelope) * self.window;
        }
        let db = |power: f32| 10. * power.max(1e-12).log10();
        let (high, full) = (db(self.envelopes[0]), db(self.envelopes[1]));
        // Almost all the energy of a sibilant is in the treble; a vowel has 15 to 30 dB less there.
        let excess = high - full + 9.;
        let wanted = if amount > 0. && high > -58. && excess > 0. {
            (excess * 1.4).min(9.) * (amount / 100.) * 1.3
        } else {
            0.
        };
        let k = if wanted > self.reduction { self.attack } else { self.release };
        self.reduction += (wanted - self.reduction) * k;
        if self.reduction < 0.02 && wanted == 0. {
            self.reduction = 0.;
        }
        let idle = self.reduction == 0.;
        if idle && self.next == Coefs::BYPASS {
            self.ramping = false;
            return;
        }
        let shelf =
            Coefs::new(Shape::HighShelf, Self::SPLIT, (-self.reduction).into(), 0.71, self.rate.into());
        if self.shelf == Coefs::BYPASS {
            self.memory = State::default();
            self.shelf = shelf.mixed(0.);
        }
        self.next = if idle { Coefs::BYPASS } else { shelf };
        self.step = self.shelf.step_to(&self.next, TICK);
        self.ramping = true;
    }

    #[inline]
    pub fn run<const L: usize>(&mut self, frames: &mut [[f32; L]]) {
        if self.ramping {
            svf::run_moving(&mut self.shelf, &self.step, &mut self.memory, frames);
        } else if self.shelf != Coefs::BYPASS {
            svf::run(&self.shelf, &mut self.memory, frames);
        }
    }

    pub fn reduction(&self) -> f32 {
        self.reduction
    }
}

/// Automatic level: slowly brings the voice to a target loudness, and never raises the background
/// when nobody speaks.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct LevelerParams {
    pub on: bool,
    /// Target loudness, in LUFS.
    pub target: f32,
    /// Largest correction in each direction, in decibels.
    pub range: f32,
}

impl Default for LevelerParams {
    fn default() -> Self {
        Self { on: false, target: -20., range: 12. }
    }
}

pub struct Leveler {
    loudness: Loudness,
    /// Correction, in decibels.
    correction: f32,
    glide: Glide,
    up: f32,
    down: f32,
}

impl Leveler {
    /// `up` and `down`: speeds, in decibels per second.
    pub fn new(rate: u32, up: f32, down: f32, window: f32) -> Self {
        let step = TICK as f32 / rate as f32;
        Self {
            loudness: Loudness::new(rate, window, window),
            correction: 0.,
            glide: Glide::default(),
            up: up * step,
            down: down * step,
        }
    }

    #[inline]
    pub fn listen<const L: usize>(&mut self, frames: &[[f32; L]]) {
        for frame in frames {
            self.loudness.push(frame.iter().sum::<f32>() / L as f32);
        }
    }

    /// `active`: true during speech; the correction is frozen the rest of the time.
    pub fn tick(&mut self, p: &LevelerParams, active: bool) {
        self.loudness.tick();
        let loudness = self.loudness.lufs();
        let wanted = if !p.on {
            0.
        } else if active && loudness > -60. {
            (p.target - loudness).clamp(-p.range, p.range)
        } else {
            self.correction
        };
        let gap = wanted - self.correction;
        self.correction += gap.clamp(-self.down, self.up);
        if gap.abs() < 0.01 {
            self.correction = wanted;
        }
        self.glide.aim(crate::db_to_gain(self.correction));
    }

    #[inline]
    pub fn run<const L: usize>(&mut self, frames: &mut [[f32; L]]) {
        self.glide.run(frames);
    }

    pub fn correction(&self) -> f32 {
        self.correction
    }

    pub fn lufs(&self) -> f32 {
        self.loudness.lufs()
    }
}

const _: () = assert!(MAX_CHANNELS >= 2);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db_to_gain;
    use std::f32::consts::TAU;

    const RATE: u32 = 48_000;

    fn tone(hz: f32, db: f32, n: usize) -> Vec<[f32; 1]> {
        (0..n).map(|i| [(TAU * hz * i as f32 / RATE as f32).sin() * db_to_gain(db)]).collect()
    }

    fn top(frames: &[[f32; 1]]) -> f32 {
        gain_to_db(crate::level::peak(frames))
    }

    #[test]
    fn the_gate_lowers_the_background_and_lets_the_voice_through() {
        let p = GateParams { on: true, threshold: -40., depth: 30., hold: 100., release: 100. };
        let mut gate = Gate::new(RATE);
        let mut run = |frames: &mut Vec<[f32; 1]>| {
            for chunk in frames.chunks_mut(TICK) {
                gate.listen(chunk);
                gate.run(chunk);
                gate.tick(&p);
            }
        };
        let mut hum = tone(300., -55., 48_000);
        run(&mut hum);
        assert!((top(&hum[40_000..]) + 85.).abs() < 0.5);
        let mut voice = tone(300., -20., 24_000);
        run(&mut voice);
        // Open in less than 5 ms, then transparent.
        assert!((top(&voice[240..]) + 20.).abs() < 0.1);
        let mut tail = tone(300., -55., 48_000);
        run(&mut tail);
        // The hold keeps the end of a sentence intact for at least 80 ms.
        assert!((top(&tail[..3_800]) + 55.).abs() < 1.);
        assert!((top(&tail[44_000..]) + 85.).abs() < 0.5);
    }

    #[test]
    fn the_compressor_follows_its_curve_in_the_steady_state() {
        let p = CompressorParams {
            on: true,
            threshold: -24.,
            ratio: 4.,
            knee: 6.,
            attack: 5.,
            release: 80.,
            makeup: 3.,
        };
        for (input, output) in [(-40., -37.), (-12., -18.), (-4., -16.)] {
            let mut comp = Compressor::new(RATE, &p);
            let mut frames = tone(1_000., input, 48_000);
            for chunk in frames.chunks_mut(TICK) {
                comp.listen(chunk);
                comp.run(chunk);
                comp.tick(&p);
            }
            let got = top(&frames[40_000..]);
            assert!((got - output).abs() < 0.35, "{input} dB gives {got}, expected {output}");
        }
    }

    #[test]
    fn the_de_esser_only_touches_sibilants() {
        let run = |hz: f32| {
            let mut unit = DeEsser::new(RATE);
            let mut frames = tone(hz, -20., 24_000);
            for chunk in frames.chunks_mut(TICK) {
                unit.listen(chunk);
                unit.run(chunk);
                unit.tick(60.);
            }
            top(&frames[20_000..])
        };
        assert!((run(400.) + 20.).abs() < 0.05);
        assert!(run(7_500.) < -23.);
    }

    #[test]
    fn the_automatic_level_reaches_its_target_without_raising_the_background() {
        let p = LevelerParams { on: true, target: -20., range: 12. };
        let mut leveler = Leveler::new(RATE, 4., 8., 400.);
        let mut frames = tone(1_000., -27., 480_000);
        for chunk in frames.chunks_mut(TICK) {
            leveler.listen(chunk);
            leveler.run(chunk);
            leveler.tick(&p, true);
        }
        // -27 dBFS in mono measures -30 LUFS: +10 dB to reach -20 LUFS.
        assert!((leveler.correction() - 10.).abs() < 0.3, "{}", leveler.correction());
        let before = leveler.correction();
        for chunk in tone(1_000., -70., 48_000).chunks(TICK) {
            leveler.listen(chunk);
            leveler.tick(&p, false);
        }
        assert_eq!(leveler.correction(), before);
    }
}
