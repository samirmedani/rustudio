//! Guided setup: measures a voice and its room from a few seconds of silence and of speech.
//!
//! The spectrum is compared with the average of thousands of voices (Byrne et al., 1994). The
//! difference is mostly the colour of the microphone and of the room, and it is only partly
//! corrected, so that a person still sounds like themselves.

use rustudio_dsp::analysis::Analyzer;
use rustudio_dsp::gain_to_db;
use rustudio_dsp::params::VOICE_BANDS;
use serde::{Deserialize, Serialize};

/// Average spectrum of speech in thirds of an octave, in decibels.
const SPEECH: [(f32, f32); 23] = [
    (80., 43.5),
    (100., 54.4),
    (125., 57.7),
    (160., 56.8),
    (200., 60.2),
    (250., 60.3),
    (315., 59.),
    (400., 62.1),
    (500., 62.1),
    (630., 60.5),
    (800., 56.8),
    (1_000., 53.7),
    (1_250., 53.),
    (1_600., 52.),
    (2_000., 48.7),
    (2_500., 48.1),
    (3_150., 46.8),
    (4_000., 45.6),
    (5_000., 44.5),
    (6_300., 44.3),
    (8_000., 43.7),
    (10_000., 43.4),
    (12_500., 41.3),
];

/// Part of the spectrum each band of the voice equalizer answers for.
const REGIONS: [(f32, f32); VOICE_BANDS] =
    [(80., 170.), (190., 450.), (600., 1_300.), (1_900., 3_300.), (3_900., 6_500.), (7_500., 13_000.)];

/// Length of the frames used to tell speech from pauses.
const FRAME: f32 = 0.05;

/// What the microphone gives, before any processing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Calibration {
    /// Level of the voice while it speaks, in dBFS.
    pub level: f32,
    /// Level of the room when nobody speaks, in dBFS.
    pub noise: f32,
    /// Gain each band of the voice equalizer would need to reach the average voice, in decibels.
    pub tone: [f32; VOICE_BANDS],
    /// How much « s » and « sh » stand out, in decibels against an ordinary voice.
    pub hiss: f32,
}

/// Why a recording cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trouble {
    /// Nothing at all came from the microphone.
    Silent,
    /// Less than two seconds of speech.
    TooShort,
    /// The room is almost as loud as the voice.
    TooNoisy,
    /// The voice saturates before it reaches Rustudio.
    Clipping,
}

struct Spectrum {
    power: Vec<f32>,
    rate: f32,
}

impl Spectrum {
    /// Average spectrum of the parts of `sound` accepted by `keep`.
    fn new(sound: &[f32], rate: f32, keep: impl Fn(&[f32]) -> bool) -> Self {
        let mut analyzer = Analyzer::new();
        let mut power = vec![0.; Analyzer::SIZE / 2];
        let mut count = 0;
        for window in sound.windows(Analyzer::SIZE).step_by(Analyzer::SIZE / 2).filter(|w| keep(w)) {
            analyzer.add_power(window, &mut power);
            count += 1;
        }
        power.iter_mut().for_each(|p| *p /= count.max(1) as f32);
        Self { power, rate }
    }

    /// Power between two frequencies, or nothing beyond what the microphone captures.
    fn between(&self, from: f32, to: f32) -> Option<f32> {
        if to > self.rate * 0.48 {
            return None;
        }
        let bin = |hz: f32| (hz * Analyzer::SIZE as f32 / self.rate).round() as usize;
        Some(self.power[bin(from)..bin(to).max(bin(from) + 1)].iter().sum())
    }
}

fn mean_square(sound: &[f32]) -> f32 {
    sound.iter().map(|x| x * x).sum::<f32>() / sound.len().max(1) as f32
}

/// Decibels of a power.
fn db(power: f32) -> f32 {
    gain_to_db(power.sqrt())
}

/// Removes what lies under the voice: a rumble would count as noise and as bass.
fn without_rumble(sound: &[f32], rate: u32) -> Vec<f32> {
    let step = 1. - (-std::f32::consts::TAU * 60. / rate as f32).exp();
    let (mut a, mut b) = (0., 0.);
    let finite = |x: &f32| if x.is_finite() { *x } else { 0. };
    sound
        .iter()
        .map(finite)
        .map(|x| {
            a += (x - a) * step;
            let y = x - a;
            b += (y - b) * step;
            y - b
        })
        .collect()
}

fn has_clipping(sound: &[f32]) -> bool {
    let top = sound.iter().fold(0f32, |m, x| m.max(x.abs()));
    // Several identical samples in a row at the very top: the shape of a wave cut short.
    top > 0.2
        && sound.windows(4).filter(|w| w.iter().all(|x| x.abs() > top * 0.9995 && *x == w[0])).count() > 8
}

/// Measures a voice from a recording of the room, then of speech, both in mono.
pub fn measure(room: &[f32], speech: &[f32], rate: u32) -> Result<Calibration, Trouble> {
    let r = rate as f32;
    let clipped = has_clipping(speech);
    let (room, speech) = (without_rumble(room, rate), without_rumble(speech, rate));
    let frame = (r * FRAME) as usize;
    let levels = |sound: &[f32]| -> Vec<f32> {
        let mut all: Vec<f32> = sound.chunks_exact(frame).map(|f| db(mean_square(f))).collect();
        all.sort_by(f32::total_cmp);
        all
    };
    let (quiet, loud) = (levels(&room), levels(&speech));
    if quiet.is_empty() || loud.len() < (2. / FRAME) as usize {
        return Err(Trouble::TooShort);
    }
    let noise = quiet[quiet.len() / 2];
    let top = loud[loud.len() * 95 / 100];
    if top < -75. {
        return Err(Trouble::Silent);
    }
    // Speech is what stands above the room and is not a mere breath.
    let open = (noise + 6.).max(top - 24.);
    let voiced: Vec<&[f32]> = speech.chunks_exact(frame).filter(|f| db(mean_square(f)) > open).collect();
    if (voiced.len() as f32) * FRAME < 2. {
        return Err(if top < noise + 9. { Trouble::TooNoisy } else { Trouble::TooShort });
    }
    let level = db(voiced.iter().map(|f| mean_square(f)).sum::<f32>() / voiced.len() as f32);
    if level < noise + 8. {
        return Err(Trouble::TooNoisy);
    }
    if clipped {
        return Err(Trouble::Clipping);
    }

    let voice = Spectrum::new(&speech, r, |w| db(mean_square(w)) > open);
    let background = Spectrum::new(&room, r, |_| true);
    // Level of each third of an octave without the noise, against the average voice.
    let gap = |from: f32, to: f32| -> Option<(f32, f32)> {
        let (mut sum, mut trust, mut count) = (0., f32::MAX, 0.);
        for (hz, usual) in SPEECH.into_iter().filter(|(hz, _)| (from..to).contains(hz)) {
            let (low, high) = (hz / 1.122, hz * 1.122);
            let (s, n) = (voice.between(low, high)?, background.between(low, high)?);
            sum += usual - db((s - n).max(s * 0.05));
            trust = trust.min(db(s) - db(n));
            count += 1.;
        }
        (count > 0.).then_some((sum / count, trust))
    };
    let middle = gap(200., 4_100.).map_or(0., |g| g.0);
    let tone = REGIONS.map(|(from, to)| {
        gap(from, to).map_or(0., |(value, trust)| {
            // Where the room covers the voice, more gain would only bring noise.
            let most = ((trust - 6.) * 0.8).clamp(0., 9.);
            (value - middle).clamp(-9., most)
        })
    });

    // The sharpest frames are the « s » and « sh ». Their level against the voice tells how much
    // the microphone and the mouth make them whistle.
    let mut sharp: Vec<f32> = voiced
        .iter()
        .map(|f| {
            // First difference: a simple tilt that keeps what is above 3 kHz.
            let edge = f.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>() / f.len() as f32;
            let scale = (r / 48_000.).powi(2);
            db(edge * scale)
        })
        .collect();
    sharp.sort_by(f32::total_cmp);
    let hiss = sharp[sharp.len() * 92 / 100] - level + 15.;
    Ok(Calibration { level, noise, tone, hiss: hiss.clamp(-20., 20.) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustudio_dsp::svf::{State, run_one};
    use rustudio_dsp::{Band, Shape, db_to_gain};

    struct Noise(u32);

    impl Noise {
        fn next(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (self.0 >> 8) as f32 / 8_388_608. - 1.
        }
    }

    fn filtered(sound: Vec<f32>, bands: &[Band], rate: u32) -> Vec<f32> {
        bands.iter().fold(sound, |sound, band| {
            let coefs = band.coefs(rate.into());
            let mut state = State::default();
            sound.into_iter().map(|x| run_one(&coefs, &mut state, x)).collect()
        })
    }

    /// Noise shaped like the average voice, in syllables of 200 ms, over a room noise.
    fn voice(rate: u32, seconds: f32, level: f32, room: f32) -> (Vec<f32>, Vec<f32>) {
        let n = (rate as f32 * seconds) as usize;
        let mut noise = Noise(7);
        let source = (0..n).map(|_| noise.next()).collect();
        let shape: Vec<Band> = vec![
            Band::new(Shape::LowCut, 110., 0., 0.7),
            Band::new(Shape::HighShelf, 700., -14., 0.6),
            Band::new(Shape::HighShelf, 2_500., -7., 0.6),
            Band::new(Shape::Bell, 450., 3., 0.8),
        ];
        let mut speech = filtered(source, &shape, rate);
        let gain = db_to_gain(level) / mean_square(&speech).sqrt();
        for (i, x) in speech.iter_mut().enumerate() {
            let syllable = i as f32 / rate as f32 / 0.35;
            *x *= if syllable.fract() < 0.6 { gain } else { 0. };
        }
        let mut hum = |n: usize| -> Vec<f32> {
            (0..n).map(|_| noise.next() * db_to_gain(room) * 3f32.sqrt()).collect()
        };
        let quiet = hum(rate as usize * 2);
        let speech = speech.iter().zip(hum(n)).map(|(a, b)| a + b).collect();
        (quiet, speech)
    }

    #[test]
    fn level_and_noise_are_found() {
        for rate in [16_000, 44_100, 48_000] {
            let (room, speech) = voice(rate, 8., -30., -70.);
            let c = measure(&room, &speech, rate).unwrap();
            assert!((c.level + 30.).abs() < 1.5, "{rate}: {}", c.level);
            assert!((c.noise + 70.).abs() < 2., "{rate}: {}", c.noise);
        }
    }

    #[test]
    fn a_coloured_microphone_is_compensated() {
        let (room, speech) = voice(48_000, 8., -30., -80.);
        let plain = measure(&room, &speech, 48_000).unwrap();
        let dull = [Band::new(Shape::HighShelf, 2_000., -8., 0.7)];
        let c = measure(&room, &filtered(speech.clone(), &dull, 48_000), 48_000).unwrap();
        assert!(c.tone[4] - plain.tone[4] > 3., "{:?} {:?}", plain.tone, c.tone);
        let boomy = [Band::new(Shape::LowShelf, 200., 8., 0.7)];
        let c = measure(&room, &filtered(speech, &boomy, 48_000), 48_000).unwrap();
        assert!(c.tone[0] - plain.tone[0] < -4., "{:?} {:?}", plain.tone, c.tone);
    }

    #[test]
    fn a_noisy_room_never_gets_more_treble() {
        let (room, speech) = voice(48_000, 8., -30., -48.);
        let c = measure(&room, &speech, 48_000).unwrap();
        assert!(c.tone[5] <= 0.5, "{:?}", c.tone);
    }

    #[test]
    fn a_narrow_microphone_keeps_its_upper_band_flat() {
        let (room, speech) = voice(16_000, 8., -30., -80.);
        assert_eq!(measure(&room, &speech, 16_000).unwrap().tone[5], 0.);
    }

    #[test]
    fn unusable_recordings_say_why() {
        let (room, speech) = voice(48_000, 8., -30., -70.);
        assert_eq!(measure(&room, &speech[..48_000], 48_000), Err(Trouble::TooShort));
        assert_eq!(measure(&room, &vec![0.; 400_000], 48_000), Err(Trouble::Silent));
        assert_eq!(measure(&room, &[], 48_000), Err(Trouble::TooShort));
        let (loud, covered) = voice(48_000, 8., -34., -36.);
        assert_eq!(measure(&loud, &covered, 48_000), Err(Trouble::TooNoisy));
        let hot: Vec<f32> = speech.iter().map(|x| (x * 40.).clamp(-1., 1.)).collect();
        assert_eq!(measure(&room, &hot, 48_000), Err(Trouble::Clipping));
    }
}
