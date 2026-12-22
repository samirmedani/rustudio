//! Parametric equalizer with free bands. Every setting glides to its new value; a band without any
//! effect costs no computation.

use crate::svf::{self, Coefs, Shape, State};
use crate::{TICK, bounded, smoothing};

/// Settings of a band.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Band {
    pub on: bool,
    pub shape: Shape,
    pub hz: f32,
    pub db: f32,
    pub q: f32,
}

impl Band {
    pub const OFF: Self = Self { on: false, shape: Shape::Bell, hz: 1_000., db: 0., q: 1. };

    pub const fn new(shape: Shape, hz: f32, db: f32, q: f32) -> Self {
        Self { on: true, shape, hz, db, q }
    }

    pub fn sanitized(self) -> Self {
        Self {
            hz: bounded(self.hz, 20., 20_000., 1_000.),
            db: bounded(self.db, -24., 24., 0.),
            q: bounded(self.q, 0.1, 18., 1.),
            ..self
        }
    }

    /// A band without gain changes nothing, unless it is a cut.
    pub fn is_audible(&self) -> bool {
        self.on && (!self.shape.has_gain() || self.db.abs() > 0.01)
    }

    pub fn coefs(&self, rate: f64) -> Coefs {
        let b = self.sanitized();
        Coefs::new(b.shape, b.hz.into(), b.db.into(), b.q.into(), rate)
    }
}

impl Default for Band {
    fn default() -> Self {
        Self::OFF
    }
}

/// Band being computed.
#[derive(Clone, Copy)]
struct Lane {
    target: Band,
    shape: Shape,
    // The frequency and the width glide in octaves, the gain in decibels.
    octave: f32,
    db: f32,
    width: f32,
    mix: f32,
    /// Coefficients of the current frame, those to reach at the next step, and change per frame.
    coefs: Coefs,
    next: Coefs,
    step: Coefs,
    state: State,
    moving: bool,
    ramping: bool,
}

impl Lane {
    fn new(band: Band, rate: f32) -> Self {
        let mut lane = Self {
            target: Band::OFF,
            shape: Shape::Bell,
            octave: 0.,
            db: 0.,
            width: 0.,
            mix: 0.,
            coefs: Coefs::BYPASS,
            next: Coefs::BYPASS,
            step: Coefs::BYPASS,
            state: State::default(),
            moving: false,
            ramping: false,
        };
        // When the stream opens, the band is in its place at once.
        let band = band.sanitized();
        lane.target = band;
        lane.shape = band.shape;
        lane.place(band);
        if band.is_audible() {
            lane.mix = 1.;
            lane.coefs = band.coefs(rate.into());
            lane.next = lane.coefs;
        }
        lane
    }

    fn place(&mut self, band: Band) {
        self.octave = band.hz.log2();
        self.db = band.db;
        self.width = band.q.log2();
    }

    fn set(&mut self, band: Band) {
        let band = band.sanitized();
        if band != self.target {
            self.target = band;
            self.moving = true;
        }
    }

    /// Moves one control step towards the requested settings.
    fn tick(&mut self, glide: f32, fade: f32, rate: f32) {
        self.coefs = self.next;
        self.ramping = false;
        if !self.moving {
            return;
        }
        // Another shape, or a band turned off: the effect fades out before its nature changes.
        let audible = self.target.is_audible() && self.shape == self.target.shape;
        if audible {
            if self.mix == 0. {
                // A band that appears starts directly from its place.
                self.state = State::default();
                self.place(self.target);
            }
            self.mix = (self.mix + fade).min(1.);
        } else if self.mix > 0. {
            self.mix = (self.mix - fade).max(0.);
        } else {
            self.shape = self.target.shape;
            self.moving = self.target.is_audible();
            return;
        }
        let near = |value: &mut f32, target: f32, step: f32| {
            *value += (target - *value) * glide;
            if (target - *value).abs() < step {
                *value = target;
            }
            *value == target
        };
        let still = near(&mut self.octave, self.target.hz.log2(), 0.002)
            & near(&mut self.db, self.target.db, 0.005)
            & near(&mut self.width, self.target.q.log2(), 0.002);
        self.moving = !(still && self.mix == 1. && audible);
        self.next = Coefs::new(
            self.shape,
            self.octave.exp2().into(),
            self.db.into(),
            self.width.exp2().into(),
            rate.into(),
        )
        .mixed(self.mix);
        if self.coefs == Coefs::BYPASS {
            // First step of a band: the filter is in place, still without effect on the signal.
            self.coefs = self.next.mixed(0.);
        }
        self.step = self.coefs.step_to(&self.next, TICK);
        self.ramping = true;
    }
}

/// Equalizer of up to `N` bands, on interleaved frames.
pub struct Equalizer<const N: usize> {
    lanes: [Lane; N],
    rate: f32,
    glide: f32,
    fade: f32,
}

impl<const N: usize> Equalizer<N> {
    pub fn new(rate: u32, bands: &[Band; N]) -> Self {
        let rate = rate as f32;
        Self {
            lanes: bands.map(|band| Lane::new(band, rate)),
            rate,
            glide: smoothing(12., TICK, rate),
            fade: (TICK as f32 / (0.012 * rate)).min(1.),
        }
    }

    pub fn set(&mut self, bands: &[Band; N]) {
        for (lane, band) in self.lanes.iter_mut().zip(bands) {
            lane.set(*band);
        }
    }

    /// To be called every [`TICK`] frames.
    pub fn tick(&mut self) {
        for lane in &mut self.lanes {
            lane.tick(self.glide, self.fade, self.rate);
        }
    }

    #[inline]
    pub fn run<const L: usize>(&mut self, frames: &mut [[f32; L]]) {
        for lane in self.lanes.iter_mut().filter(|l| l.mix > 0. || l.ramping) {
            if lane.ramping {
                svf::run_moving(&mut lane.coefs, &lane.step, &mut lane.state, frames);
            } else {
                svf::run(&lane.coefs, &mut lane.state, frames);
            }
        }
    }

    /// True if no band changes the signal.
    pub fn is_flat(&self) -> bool {
        self.lanes.iter().all(|l| l.mix == 0. && !l.moving && !l.ramping)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play<const N: usize>(eq: &mut Equalizer<N>, frames: &mut [[f32; 2]]) {
        for chunk in frames.chunks_mut(TICK) {
            eq.run(chunk);
            eq.tick();
        }
    }

    fn sine(hz: f32, n: usize) -> Vec<[f32; 2]> {
        (0..n).map(|i| [(std::f32::consts::TAU * hz * i as f32 / 48_000.).sin() * 0.5; 2]).collect()
    }

    #[test]
    fn a_flat_equalizer_is_transparent_to_the_bit() {
        let mut eq = Equalizer::<4>::new(48_000, &[Band::new(Shape::Bell, 400., 0., 1.); 4]);
        let mut frames = sine(440., 4_800);
        let before = frames.clone();
        play(&mut eq, &mut frames);
        assert!(eq.is_flat());
        assert_eq!(frames, before);
    }

    #[test]
    fn a_sudden_change_makes_no_click() {
        let mut eq = Equalizer::<2>::new(48_000, &[Band::OFF; 2]);
        let mut frames = sine(200., 48_000);
        let changes = [
            Band::new(Shape::Bell, 200., 12., 1.),
            Band::new(Shape::Bell, 4_000., -12., 4.),
            Band::new(Shape::LowShelf, 300., 9., 0.7),
            Band::new(Shape::LowCut, 120., 0., 0.7),
            Band::OFF,
            Band::new(Shape::HighShelf, 6_000., -18., 0.7),
        ];
        for (i, chunk) in frames.chunks_mut(8_000).enumerate() {
            eq.set(&[changes[i], Band::OFF]);
            play(&mut eq, chunk);
        }
        // Steepest slope of a 200 Hz sine at +12 dB, margin included.
        let limit = 0.5 * 4. * std::f32::consts::TAU * 200. / 48_000. * 1.3;
        for pair in frames.windows(2) {
            let jump = (pair[1][0] - pair[0][0]).abs();
            assert!(jump < limit, "a jump of {jump}");
        }
    }

    #[test]
    fn the_final_curve_is_reached() {
        let band = Band::new(Shape::Bell, 1_000., 6., 1.);
        let mut eq = Equalizer::<1>::new(48_000, &[Band::OFF]);
        eq.set(&[band]);
        let mut frames = sine(1_000., 24_000);
        play(&mut eq, &mut frames);
        let peak = frames[20_000..].iter().fold(0f32, |m, f| m.max(f[0].abs()));
        assert!((crate::gain_to_db(peak / 0.5) - 6.).abs() < 0.05);
    }

    #[test]
    fn absurd_settings_stay_stable() {
        let wild = [f32::NAN, f32::INFINITY, -1e30, 1e30, 0.];
        let mut eq = Equalizer::<1>::new(48_000, &[Band::OFF]);
        let mut frames = sine(500., 4_800);
        for a in wild {
            for shape in Shape::ALL {
                eq.set(&[Band::new(shape, a, a, a)]);
                play(&mut eq, &mut frames);
                assert!(frames.iter().all(|f| f[0].is_finite()));
                frames = sine(500., 4_800);
            }
        }
    }
}
