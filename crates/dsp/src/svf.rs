//! Second-order "state variable" filter (Andrew Simper, Cytomic): stable while its settings move,
//! and precise at low frequencies in single precision.
//!
//! The curves follow those of analog filters up to 20 kHz. The usual bilinear transform cramps
//! them near half the sample rate: here, the poles come from impulse invariance and the gain is
//! matched at three points (method of Martin Vicanek, matched second-order filters).

use crate::MAX_CHANNELS;
use std::f64::consts::PI;

/// Shape of an equalizer band.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Shape {
    #[default]
    Bell = 0,
    LowShelf = 1,
    HighShelf = 2,
    /// Low cut, 12 dB per octave.
    LowCut = 3,
    /// High cut, 12 dB per octave.
    HighCut = 4,
    Notch = 5,
}

impl Shape {
    pub const ALL: [Self; 6] =
        [Self::Bell, Self::LowShelf, Self::HighShelf, Self::LowCut, Self::HighCut, Self::Notch];

    /// Shape from its number in the shared memory; an unknown number gives a bell.
    pub fn from_id(id: u32) -> Self {
        Self::ALL.get(id as usize).copied().unwrap_or_default()
    }

    /// True if the gain in decibels has an effect on this shape.
    pub fn has_gain(self) -> bool {
        matches!(self, Self::Bell | Self::LowShelf | Self::HighShelf)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coefs {
    a1: f32,
    a2: f32,
    a3: f32,
    m0: f32,
    m1: f32,
    m2: f32,
}

/// Analog prototype: numerator and denominator in s², s and 1, with the frequency brought to 1.
struct Analog {
    num: [f64; 3],
    den: [f64; 3],
}

impl Analog {
    fn new(shape: Shape, db: f64, q: f64) -> Self {
        let a = 10f64.powf(db / 40.);
        let r = a.sqrt() / q;
        let (num, den) = match shape {
            Shape::Bell => ([1., a / q, 1.], [1., 1. / (a * q), 1.]),
            Shape::LowShelf => ([a, a * r, a * a], [a, r, 1.]),
            Shape::HighShelf => ([a * a, a * r, a], [1., r, a]),
            Shape::LowCut => ([1., 0., 0.], [1., 1. / q, 1.]),
            Shape::HighCut => ([0., 0., 1.], [1., 1. / q, 1.]),
            Shape::Notch => ([1., 0., 1.], [1., 1. / q, 1.]),
        };
        Self { num, den }
    }

    /// Squared magnitude at the relative frequency `x`.
    fn power(&self, x: f64) -> f64 {
        let part = |p: &[f64; 3]| (p[2] - p[0] * x * x).powi(2) + (p[1] * x).powi(2);
        part(&self.num) / part(&self.den)
    }
}

/// Second-order digital filter, with a normalised denominator.
struct Direct {
    b: [f64; 3],
    a1: f64,
    a2: f64,
}

impl Direct {
    /// Poles from impulse invariance, numerator matched to the analog magnitude.
    fn matched(shape: Shape, analog: &Analog, hz: f64, rate: f64) -> Option<Self> {
        let w0 = 2. * PI * hz / rate;
        let [d2, d1, d0] = analog.den;
        let pole = (d0 / d2).sqrt();
        let damping = d1 / d2 / (2. * pole);
        let wp = w0 * pole;
        // Beyond that, impulse invariance would fold the poles back.
        if wp > 0.95 * PI {
            return None;
        }
        let decay = (-damping * wp).exp();
        let a1 = -2.
            * decay
            * if damping <= 1. {
                ((1. - damping * damping).sqrt() * wp).cos()
            } else {
                ((damping * damping - 1.).sqrt() * wp).cosh()
            };
        let a2 = decay * decay;
        let (dc, nyquist) = (1. + a1 + a2, 1. - a1 + a2);
        // |A|² at the frequency `w`, on the basis (cos², sin², 4·cos²·sin²) of w/2.
        let phi = |w: f64| {
            let s = (w / 2.).sin().powi(2);
            (1. - s, s, 4. * (1. - s) * s)
        };
        let power = |(p0, p1, p2): (f64, f64, f64)| dc * dc * p0 + nyquist * nyquist * p1 - 4. * a2 * p2;
        let b = match shape {
            // The zeros stay exactly at 0 Hz, to remove any DC offset and vibrations.
            Shape::LowCut => {
                let at = phi(w0);
                let gain = (analog.power(1.) * power(at)).sqrt() / (4. * at.1);
                [gain, -2. * gain, gain]
            }
            // The zeros stay exactly on the rejected frequency.
            Shape::Notch => {
                let c = -2. * w0.cos();
                let gain = dc / (2. + c);
                [gain, gain * c, gain]
            }
            _ => {
                let w = w0.min(0.8 * PI);
                let at = phi(w);
                let r0 = analog.power(0.).sqrt() * dc;
                let r1 = analog.power(PI / w0).sqrt() * nyquist;
                let b2 = (analog.power(w / w0) * power(at) - r0 * r0 * at.0 - r1 * r1 * at.1) / at.2;
                let half = (r0 + r1) / 2.;
                let root = half * half + b2;
                if root < 0. {
                    return None;
                }
                let b0 = (half + root.sqrt()) / 2.;
                [b0, (r0 - r1) / 2., -b2 / (4. * b0)]
            }
        };
        Some(Self { b, a1, a2 })
    }

    /// Inverse filter, if it is stable.
    fn inverted(self) -> Option<Self> {
        let [b0, b1, b2] = self.b;
        let (a1, a2) = (b1 / b0, b2 / b0);
        (a2.abs() < 0.9999 && a1.abs() < (1. + a2) * 0.999_999_9).then_some(Self {
            b: [1. / b0, self.a1 / b0, self.a2 / b0],
            a1,
            a2,
        })
    }
}

/// Gain of the analog reference filter, in decibels.
pub fn analog_db(shape: Shape, hz: f64, db: f64, q: f64, at: f64) -> f64 {
    10. * Analog::new(shape, db, q).power(at / hz).max(1e-15).log10()
}

impl Coefs {
    /// Lets the signal through unchanged.
    pub const BYPASS: Self = Self { a1: 1., a2: 0., a3: 0., m0: 1., m1: 0., m2: 0. };

    /// Computes a filter. The settings must already be within their bounds; the frequency is kept
    /// below half the sample rate.
    pub fn new(shape: Shape, hz: f64, db: f64, q: f64, rate: f64) -> Self {
        let hz = hz.min(rate * 0.46);
        // An attenuation is the exact inverse of the opposite gain. The one of the two with the
        // lowest poles is computed: that is where the method is the most accurate.
        let inverse = match shape {
            Shape::Bell | Shape::LowShelf => db < 0.,
            Shape::HighShelf => db > 0.,
            _ => false,
        };
        let analog = Analog::new(shape, if inverse { -db } else { db }, q);
        Direct::matched(shape, &analog, hz, rate)
            .and_then(|d| if inverse { d.inverted() } else { Some(d) })
            .and_then(Self::from_direct)
            .unwrap_or_else(|| Self::bilinear(&Analog::new(shape, db, q), hz, rate))
    }

    /// From the direct form to the state variables.
    fn from_direct(d: Direct) -> Option<Self> {
        let Direct { b, a1, a2 } = d;
        let (dc, nyquist) = (1. + a1 + a2, 1. - a1 + a2);
        let g = (dc / nyquist).sqrt();
        let gk = 2. * (1. - a2) / nyquist;
        let m0 = (b[0] - b[1] + b[2]) / nyquist;
        let m2 = (b[0] + b[1] + b[2]) / dc - m0;
        let m1 = (b[0] - b[2] - m0 * (1. - a2)) * 2. / (nyquist * g);
        let c = Self::state_variable(g, gk / g, [m0, m1, m2]);
        c.is_finite().then_some(c)
    }

    fn bilinear(analog: &Analog, hz: f64, rate: f64) -> Self {
        let [d2, d1, d0] = analog.den;
        let pole = (d0 / d2).sqrt();
        let g = (PI * hz / rate).tan() * pole;
        let k = d1 / d2 / pole;
        // High-pass, band-pass and low-pass outputs, recombined according to the numerator.
        let hp = analog.num[0] / d2;
        let bp = analog.num[1] / d2 / pole;
        let lp = analog.num[2] / d0;
        Self::state_variable(g, k, [hp, bp - k * hp, lp - hp])
    }

    fn state_variable(g: f64, k: f64, m: [f64; 3]) -> Self {
        let a1 = 1. / (1. + g * (g + k));
        let a2 = g * a1;
        Self {
            a1: a1 as f32,
            a2: a2 as f32,
            a3: (g * a2) as f32,
            m0: m[0] as f32,
            m1: m[1] as f32,
            m2: m[2] as f32,
        }
    }

    fn is_finite(&self) -> bool {
        [self.a1, self.a2, self.a3, self.m0, self.m1, self.m2].iter().all(|x| x.is_finite())
    }

    /// Sets how much of the filter is applied: 0 makes it transparent, 1 applies it in full.
    pub fn mixed(mut self, amount: f32) -> Self {
        self.m0 = 1. + (self.m0 - 1.) * amount;
        self.m1 *= amount;
        self.m2 *= amount;
        self
    }

    /// Step to add at every frame to reach `next` in `frames` frames.
    pub fn step_to(&self, next: &Self, frames: usize) -> Self {
        let n = frames as f32;
        Self {
            a1: (next.a1 - self.a1) / n,
            a2: (next.a2 - self.a2) / n,
            a3: (next.a3 - self.a3) / n,
            m0: (next.m0 - self.m0) / n,
            m1: (next.m1 - self.m1) / n,
            m2: (next.m2 - self.m2) / n,
        }
    }

    fn advance(&mut self, step: &Self) {
        self.a1 += step.a1;
        self.a2 += step.a2;
        self.a3 += step.a3;
        self.m0 += step.m0;
        self.m1 += step.m1;
        self.m2 += step.m2;
    }

    /// Exact magnitude of the digital response, in decibels.
    pub fn response_db(&self, hz: f64, rate: f64) -> f64 {
        let (a1, a2) = (f64::from(self.a1), f64::from(self.a2));
        let g = a2 / a1;
        let k = (1. / a1 - 1.) / g - g;
        // s = i·tan(w/2), with the variables divided by g.
        let x = (PI * hz / rate).tan() / g;
        let (dr, di) = (1. - x * x, k * x);
        let (m0, m1, m2) = (f64::from(self.m0), f64::from(self.m1), f64::from(self.m2));
        let (nr, ni) = (m0 * dr + m2, m0 * di + m1 * x);
        10. * ((nr * nr + ni * ni) / (dr * dr + di * di)).max(1e-15).log10()
    }
}

/// Memory of a filter, for every channel.
#[derive(Clone, Copy, Debug, Default)]
pub struct State {
    s1: [f32; MAX_CHANNELS],
    s2: [f32; MAX_CHANNELS],
}

/// Filters interleaved frames of `L` channels.
#[inline]
pub fn run<const L: usize>(c: &Coefs, state: &mut State, frames: &mut [[f32; L]]) {
    let mut s1: [f32; L] = std::array::from_fn(|i| state.s1[i]);
    let mut s2: [f32; L] = std::array::from_fn(|i| state.s2[i]);
    for frame in frames {
        for i in 0..L {
            let v0 = frame[i];
            let v3 = v0 - s2[i];
            let v1 = c.a1 * s1[i] + c.a2 * v3;
            let v2 = s2[i] + c.a2 * s1[i] + c.a3 * v3;
            s1[i] = 2. * v1 - s1[i];
            s2[i] = 2. * v2 - s2[i];
            frame[i] = c.m0 * v0 + c.m1 * v1 + c.m2 * v2;
        }
    }
    state.s1[..L].copy_from_slice(&s1);
    state.s2[..L].copy_from_slice(&s2);
}

/// Like [`run`], while a setting moves: the coefficients advance at every frame.
#[inline]
pub fn run_moving<const L: usize>(c: &mut Coefs, step: &Coefs, state: &mut State, frames: &mut [[f32; L]]) {
    for frame in frames {
        run(c, state, std::slice::from_mut(frame));
        c.advance(step);
    }
}

/// A single sample of a single channel, for the detection circuits.
#[inline]
pub fn run_one(c: &Coefs, state: &mut State, x: f32) -> f32 {
    let mut frame = [[x]];
    run::<1>(c, state, &mut frame);
    frame[0][0]
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRID: [f64; 10] = [30., 80., 200., 500., 1_000., 2_500., 5_000., 8_000., 12_000., 18_000.];

    /// Measures the gain of a settled sine, through the real processing path.
    fn measured_db(c: &Coefs, hz: f64, rate: f64) -> f64 {
        let mut state = State::default();
        let settle = (rate * 0.5) as usize;
        let n = settle + (rate * 0.25) as usize;
        let (mut re, mut im, mut count) = (0., 0., 0.);
        for i in 0..n {
            let phase = 2. * PI * hz * i as f64 / rate;
            let y = f64::from(run_one(c, &mut state, phase.sin() as f32));
            if i >= settle {
                re += y * phase.sin();
                im += y * phase.cos();
                count += 0.5;
            }
        }
        20. * ((re / count).hypot(im / count)).max(1e-9).log10()
    }

    #[test]
    fn the_announced_response_is_the_one_of_the_signal() {
        for shape in Shape::ALL {
            let c = Coefs::new(shape, 1_200., 7., 1.1, 48_000.);
            for hz in [100., 700., 1_500., 6_000., 15_000.] {
                let (told, real) = (c.response_db(hz, 48_000.), measured_db(&c, hz, 48_000.));
                assert!((told - real).abs() < 0.1, "{shape:?} {hz} Hz: {told} against {real}");
            }
        }
    }

    #[test]
    fn the_curves_follow_analog_filters_up_to_20_khz() {
        // The usual settings of an equalizer, then very strong and very high corrections.
        for (gains, hz_max, tolerance) in
            [([-6., -3., 3., 6.], 10_000., 0.5), ([-12., -9., 9., 12.], 16_000., 1.5)]
        {
            for rate in [44_100., 48_000., 96_000.] {
                for shape in [Shape::Bell, Shape::LowShelf, Shape::HighShelf] {
                    for hz in GRID.into_iter().filter(|hz| *hz <= hz_max) {
                        for (db, q) in gains.iter().flat_map(|db| [(*db, 0.6), (*db, 0.71), (*db, 1.)]) {
                            let c = Coefs::new(shape, hz, db, q, rate);
                            for at in GRID.into_iter().chain([20_000.]) {
                                let (got, want) = (c.response_db(at, rate), analog_db(shape, hz, db, q, at));
                                assert!(
                                    (got - want).abs() < tolerance,
                                    "{shape:?} {hz} Hz {db} dB Q{q} at {at} Hz ({rate}): {got:.2} instead of {want:.2}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn an_attenuation_is_the_exact_inverse_of_the_opposite_gain() {
        for shape in [Shape::Bell, Shape::LowShelf, Shape::HighShelf] {
            for hz in GRID {
                let (up, down) =
                    (Coefs::new(shape, hz, 9., 0.8, 48_000.), Coefs::new(shape, hz, -9., 0.8, 48_000.));
                for at in GRID {
                    assert!(
                        (up.response_db(at, 48_000.) + down.response_db(at, 48_000.)).abs() < 0.02,
                        "{shape:?} {hz} at {at}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_gain_of_zero_changes_nothing() {
        for shape in [Shape::Bell, Shape::LowShelf, Shape::HighShelf] {
            let c = Coefs::new(shape, 3_000., 0., 0.9, 48_000.);
            for hz in GRID {
                assert!(c.response_db(hz, 48_000.).abs() < 1e-3);
            }
        }
    }

    #[test]
    fn the_low_cut_removes_the_dc_offset_and_the_notch_its_frequency() {
        let cut = Coefs::new(Shape::LowCut, 80., 0., 0.707, 48_000.);
        assert!(cut.response_db(1., 48_000.) < -70.);
        assert!(cut.response_db(2_000., 48_000.).abs() < 0.05);
        let notch = Coefs::new(Shape::Notch, 50., 0., 8., 48_000.);
        assert!(notch.response_db(50., 48_000.) < -60.);
        assert!(notch.response_db(400., 48_000.).abs() < 0.1);
    }

    #[test]
    fn all_the_channels_are_independent_and_identical() {
        let c = Coefs::new(Shape::Bell, 900., 9., 2., 48_000.);
        let mut wide = State::default();
        let mut frames: Vec<[f32; 8]> =
            (0..400).map(|i| std::array::from_fn(|ch| ((i * (ch + 1)) as f32 * 0.05).sin())).collect();
        let before = frames.clone();
        run::<8>(&c, &mut wide, &mut frames);
        for ch in 0..8 {
            let mut alone = State::default();
            for (i, frame) in before.iter().enumerate() {
                assert!((run_one(&c, &mut alone, frame[ch]) - frames[i][ch]).abs() < 1e-5);
            }
        }
    }
}
