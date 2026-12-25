//! Ready-made voices and equalizer curves.
//!
//! Voices are written for speech at -20 dBFS. The guided setup finds the gain that brings a
//! person there, and adapts the rest to their microphone and their room.

use crate::guide::Calibration;
use crate::text;
use rustudio_dsp::params::VOICE_BANDS;
use rustudio_dsp::{Band, CompressorParams, GateParams, LevelerParams, Shape, VoiceParams};

/// Level every voice is brought to before its processing, in dBFS.
pub const VOICE_LEVEL: f32 = -20.;

pub struct VoiceStyle {
    pub key: &'static str,
    pub name: &'static str,
    pub hint: &'static str,
    low_cut: f32,
    /// Gains of the voice equalizer at its usual frequencies.
    tone: [f32; VOICE_BANDS],
    denoise: f32,
    gate: Option<f32>,
    deesser: f32,
    /// Threshold and ratio.
    compressor: Option<(f32, f32)>,
    /// Loudness kept from one sentence to the next.
    leveler: Option<f32>,
}

pub const VOICES: [VoiceStyle; 6] = [
    VoiceStyle {
        key: "natural",
        name: text!("Natural"),
        hint: text!("Your own voice, at the right level."),
        low_cut: 70.,
        tone: [0.; VOICE_BANDS],
        denoise: 0.,
        gate: None,
        deesser: 0.,
        compressor: None,
        leveler: None,
    },
    VoiceStyle {
        key: "clear",
        name: text!("Clear"),
        hint: text!("Easy to understand in games and calls."),
        low_cut: 90.,
        tone: [-2., -2., 0., 2., 2.5, 1.],
        denoise: 60.,
        gate: Some(18.),
        deesser: 25.,
        compressor: Some((-24., 3.)),
        leveler: Some(-19.),
    },
    VoiceStyle {
        key: "broadcast",
        name: text!("Broadcast"),
        hint: text!("Full and close, for streaming."),
        low_cut: 65.,
        tone: [2.5, -2.5, -0.5, 1.5, 2., 2.],
        denoise: 45.,
        gate: Some(14.),
        deesser: 40.,
        compressor: Some((-26., 4.)),
        leveler: Some(-17.),
    },
    VoiceStyle {
        key: "warm",
        name: text!("Warm"),
        hint: text!("Round and soft, for long talks."),
        low_cut: 60.,
        tone: [2., 1., -0.5, -0.5, -1., -1.5],
        denoise: 35.,
        gate: Some(12.),
        deesser: 20.,
        compressor: Some((-22., 2.5)),
        leveler: Some(-19.),
    },
    VoiceStyle {
        key: "headset",
        name: text!("Headset"),
        hint: text!("Gives body to a small microphone."),
        low_cut: 80.,
        tone: [4., 1.5, -2.5, 0., 1.5, 2.5],
        denoise: 60.,
        gate: Some(18.),
        deesser: 30.,
        compressor: Some((-24., 3.)),
        leveler: Some(-19.),
    },
    VoiceStyle {
        key: "noisy",
        name: text!("Noisy room"),
        hint: text!("Keyboard, fan, people: only you remain."),
        low_cut: 110.,
        tone: [-3., -2., 0., 2.5, 2., 0.],
        denoise: 100.,
        gate: Some(40.),
        deesser: 20.,
        compressor: Some((-22., 2.5)),
        leveler: Some(-19.),
    },
];

/// Settings of a voice preset for one microphone. Without a calibration, `now` gives the gain
/// already chosen.
pub fn voice(style: &VoiceStyle, calibration: Option<&Calibration>, now: &VoiceParams) -> VoiceParams {
    // What depends on the microphone and on the use of the voice, not on its style, stays.
    let mut p = VoiceParams {
        on: true,
        source: now.source,
        denoise_quick: now.denoise_quick,
        muted: now.muted,
        ..VoiceParams::default()
    };
    p.gain = calibration.map_or(now.gain, |c| (VOICE_LEVEL - c.level).clamp(-18., 34.));
    p.low_cut = style.low_cut;
    p.denoise = style.denoise;
    p.deesser = style.deesser;
    let mut tone = style.tone;
    let mut threshold = -46.;
    if let Some(c) = calibration {
        // A quiet room needs little cleaning, a noisy one gets more than the preset asks for.
        let distance = c.level - c.noise;
        if style.denoise > 0. {
            p.denoise = (style.denoise + (38. - distance) * 2.5).clamp(style.denoise * 0.4, 100.);
        }
        // Halfway between the room and the softest syllables.
        threshold = (c.noise + p.gain + distance.min(40.) * 0.35).clamp(-60., -36.);
        for (gain, fix) in tone.iter_mut().zip(c.tone) {
            *gain += (fix * 0.6).clamp(-5., 5.);
        }
        if style.deesser > 0. {
            p.deesser = (style.deesser + c.hiss * 5.).clamp(0., 80.);
        }
    }
    for (band, db) in p.eq.iter_mut().zip(tone) {
        band.db = (db.clamp(-9., 7.) * 2.).round() / 2.;
    }
    if let Some(depth) = style.gate {
        p.gate = GateParams { on: true, threshold: threshold.round(), depth, ..GateParams::default() };
    }
    if let Some((threshold, ratio)) = style.compressor {
        p.compressor = CompressorParams { on: true, threshold, ratio, ..CompressorParams::default() };
        // Half of what a normal voice loses, so that the preset does not sound quieter.
        p.compressor.makeup = (p.compressor.reduction_at(VOICE_LEVEL + 4.) * 0.8 * 2.).round() / 2.;
    }
    if let Some(target) = style.leveler {
        p.leveler = LevelerParams { on: true, target, range: 9. };
    }
    p.gain = (p.gain * 2.).round() / 2.;
    p.denoise = p.denoise.round();
    p.deesser = p.deesser.round();
    p.sanitized()
}

/// The three sliders of the simple page. Each one goes from 0 to 1 and moves real settings of the
/// chain, so that nothing is lost from one page to the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Simple {
    /// How loud the others hear the voice.
    Loudness,
    /// How much of the room is removed.
    Noise,
    /// From deep to clear.
    Colour,
}

/// Decibels of the loudness on each side of its middle.
const LOUDNESS: f32 = 12.;
/// Decibels each band of the voice takes at the clear end of the colour, and loses at the deep one.
const TILT: [f32; VOICE_BANDS] = [-6., -4.8, -1.2, 2.4, 5.4, 6.];

/// Leaning of the equalizer towards the clear side, from -1 to 1, and further for some voices.
fn leaning(p: &VoiceParams) -> f32 {
    let along: f32 = p.eq.iter().zip(TILT).map(|(band, tilt)| band.db * tilt).sum();
    along / TILT.iter().map(|x| x * x).sum::<f32>()
}

impl Simple {
    pub fn value(self, p: &VoiceParams) -> f32 {
        let value = match self {
            Self::Loudness => 0.5 + p.output / LOUDNESS / 2.,
            Self::Noise => p.denoise / 100.,
            Self::Colour => 0.5 + leaning(p) / 2.,
        };
        value.clamp(0., 1.)
    }

    /// `style`: the ready-made voice in use, which says whether silences are closed.
    pub fn turn(self, p: &mut VoiceParams, value: f32, style: Option<&VoiceStyle>) {
        let value = value.clamp(0., 1.);
        match self {
            Self::Loudness => p.output = ((value * 2. - 1.) * LOUDNESS * 2.).round() / 2.,
            Self::Noise => {
                p.denoise = (value * 100.).round();
                // « Keep everything » means the silences too.
                if let Some(style) = style {
                    p.gate.on = p.denoise > 0. && style.gate.is_some();
                }
            }
            Self::Colour => {
                let more = value * 2. - 1. - leaning(p);
                p.eq.iter_mut().zip(TILT).for_each(|(band, tilt)| band.db += tilt * more);
            }
        }
        *p = p.sanitized();
    }
}

pub fn voice_style(key: &str) -> Option<&'static VoiceStyle> {
    VOICES.iter().find(|v| v.key == key)
}

pub struct Curve {
    pub key: &'static str,
    pub name: &'static str,
    pub hint: &'static str,
    pub bands: &'static [Band],
    /// Evens out loud and quiet passages, from 0 to 100.
    pub leveling: f32,
}

const fn low(hz: f32, db: f32) -> Band {
    Band::new(Shape::LowShelf, hz, db, 0.7)
}
const fn high(hz: f32, db: f32) -> Band {
    Band::new(Shape::HighShelf, hz, db, 0.7)
}
const fn bell(hz: f32, db: f32, q: f32) -> Band {
    Band::new(Shape::Bell, hz, db, q)
}

pub const CURVES: [Curve; 9] = [
    Curve {
        key: "flat",
        name: text!("Flat"),
        hint: text!("The sound as it was made."),
        bands: &[],
        leveling: 0.,
    },
    Curve {
        key: "bass",
        name: text!("Bass"),
        hint: text!("Deep and full, voices stay clear."),
        bands: &[low(90., 5.5), bell(240., -1.5, 0.9)],
        leveling: 0.,
    },
    Curve {
        key: "footsteps",
        name: text!("Steps"),
        hint: text!("Steps, reloads and directions come forward."),
        bands: &[
            low(130., -4.),
            bell(300., -1.5, 0.9),
            bell(2_700., 3.5, 0.9),
            bell(5_200., 2.5, 1.2),
            high(11_000., -1.),
        ],
        leveling: 0.,
    },
    Curve {
        key: "cinema",
        name: text!("Cinema"),
        hint: text!("Wide and powerful, for films and story games."),
        bands: &[low(80., 4.), bell(350., -1.5, 0.8), bell(2_800., 1., 1.), high(9_000., 2.5)],
        leveling: 0.,
    },
    Curve {
        key: "voices",
        name: text!("Voices"),
        hint: text!("Calls, podcasts and videos: every word is clear."),
        bands: &[low(150., -4.), bell(320., -1., 0.9), bell(2_500., 3., 0.8), high(9_000., -1.)],
        leveling: 25.,
    },
    Curve {
        key: "music",
        name: text!("Music"),
        hint: text!("A warm base and airy details."),
        bands: &[low(70., 3.), bell(420., -1., 0.8), high(8_500., 2.)],
        leveling: 0.,
    },
    Curve {
        key: "bright",
        name: text!("Bright"),
        hint: text!("Wakes up dull headphones and speakers."),
        bands: &[bell(260., -1.5, 0.8), high(5_000., 3.5)],
        leveling: 0.,
    },
    Curve {
        key: "soft",
        name: text!("Soft"),
        hint: text!("Nothing sharp, for long sessions."),
        bands: &[low(90., -1.), bell(3_300., -2., 0.9), high(6_500., -3.)],
        leveling: 15.,
    },
    Curve {
        key: "night",
        name: text!("Night"),
        hint: text!("Explosions calm down and whispers stay audible."),
        bands: &[low(110., -5.), bell(2_200., 1.5, 0.8)],
        leveling: 80.,
    },
];

pub fn curve(key: &str) -> Option<&'static Curve> {
    CURVES.iter().find(|c| c.key == key)
}

/// Reads an equalizer written for Equalizer APO, Peace or AutoEq: its gain and its bands.
pub fn import(text: &str) -> Option<(f32, Vec<Band>)> {
    let (mut preamp, mut bands) = (0., Vec::new());
    for line in text.lines() {
        let (head, rest) = line.split_once(':').unwrap_or_default();
        let words: Vec<&str> = rest.split_whitespace().collect();
        let number = |s: &str| s.replace(',', ".").parse::<f32>().ok().filter(|n| n.is_finite());
        let after = |name: &str| {
            let at = words.iter().position(|w| w.eq_ignore_ascii_case(name))?;
            number(words.get(at + 1)?)
        };
        if head.trim().eq_ignore_ascii_case("preamp") {
            preamp = words.first().and_then(|w| number(w)).unwrap_or(0.);
        } else if head.trim().to_ascii_lowercase().starts_with("filter")
            && words.first().is_some_and(|w| w.eq_ignore_ascii_case("on"))
        {
            let shape = match words.get(1)?.to_ascii_uppercase().as_str() {
                "PK" | "PEQ" | "MODAL" => Shape::Bell,
                "LS" | "LSC" | "LSQ" => Shape::LowShelf,
                "HS" | "HSC" | "HSQ" => Shape::HighShelf,
                "HP" | "HPQ" => Shape::LowCut,
                "LP" | "LPQ" => Shape::HighCut,
                "NO" => Shape::Notch,
                _ => continue,
            };
            let Some(hz) = after("Fc") else { continue };
            let q = after("Q").unwrap_or(0.707);
            bands.push(Band::new(shape, hz, after("Gain").unwrap_or(0.), q).sanitized());
        }
    }
    (!bands.is_empty()).then_some((preamp, bands))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustudio_dsp::analysis::{peak_boost_db, response_db};
    use rustudio_dsp::params::OUTPUT_BANDS;

    #[test]
    fn presets_have_their_own_names_and_stay_moderate() {
        for (i, c) in CURVES.iter().enumerate() {
            assert!(CURVES[..i].iter().all(|d| d.key != c.key && d.name != c.name));
            assert!(c.bands.len() <= OUTPUT_BANDS && peak_boost_db(c.bands, 48_000.) <= 6.5, "{}", c.key);
        }
        for (i, v) in VOICES.iter().enumerate() {
            assert!(VOICES[..i].iter().all(|w| w.key != v.key && w.name != v.name));
        }
    }

    #[test]
    fn a_voice_keeps_the_gain_and_the_channel_of_its_microphone() {
        let now = VoiceParams { gain: 7., source: rustudio_dsp::Source::Left, ..VoiceParams::default() };
        let p = voice(voice_style("clear").unwrap(), None, &now);
        assert!(p.on && p.compressor.on && p.gate.on);
        assert_eq!((p.gain, p.source), (7., now.source));
        let p = voice(voice_style("natural").unwrap(), None, &now);
        assert!(
            p.on && !p.compressor.on && !p.gate.on && !p.leveler.on && p.denoise == 0. && p.deesser == 0.
        );
    }

    #[test]
    fn the_three_sliders_find_back_what_they_have_set() {
        for style in &VOICES {
            let start = voice(style, None, &VoiceParams::default());
            for slider in [Simple::Loudness, Simple::Noise, Simple::Colour] {
                let mut p = start;
                slider.turn(&mut p, slider.value(&start), Some(style));
                assert!((slider.value(&p) - slider.value(&start)).abs() < 0.01, "{} {slider:?}", style.key);
                for value in [0., 0.3, 0.5, 1.] {
                    slider.turn(&mut p, value, Some(style));
                    assert!((slider.value(&p) - value).abs() < 0.03, "{} {slider:?} {value}", style.key);
                }
                slider.turn(&mut p, slider.value(&start), Some(style));
                assert_eq!(p.gate, start.gate, "{} {slider:?}", style.key);
                for (a, b) in p.eq.iter().zip(start.eq) {
                    assert!((a.db - b.db).abs() < 0.05, "{} {slider:?}", style.key);
                }
            }
        }
        let colour = |key| Simple::Colour.value(&voice(voice_style(key).unwrap(), None, &Default::default()));
        assert!(colour("warm") < colour("natural") && colour("natural") < colour("clear"));
        assert_eq!(colour("natural"), 0.5);
    }

    #[test]
    fn nothing_is_removed_when_everything_is_kept() {
        let clear = voice_style("clear").unwrap();
        let mut p = voice(clear, None, &VoiceParams::default());
        Simple::Noise.turn(&mut p, 0., Some(clear));
        assert!(!p.gate.on && p.denoise == 0.);
        Simple::Noise.turn(&mut p, 0.5, Some(clear));
        assert!(p.gate.on);
        // A gate somebody has set by hand stays theirs.
        Simple::Noise.turn(&mut p, 0., None);
        assert!(p.gate.on);
    }

    #[test]
    fn the_guided_setup_adapts_a_voice_to_its_room() {
        let clear = voice_style("clear").unwrap();
        let quiet = Calibration { level: -38., noise: -88., ..Calibration::default() };
        let loud = Calibration { level: -38., noise: -58., tone: [9., 0., 0., 0., 0., -9.], hiss: 6. };
        let (a, b) = (
            voice(clear, Some(&quiet), &VoiceParams::default()),
            voice(clear, Some(&loud), &VoiceParams::default()),
        );
        assert_eq!((a.gain, b.gain), (18., 18.));
        assert!(a.denoise < 40. && b.denoise > 75., "{} {}", a.denoise, b.denoise);
        assert!(a.gate.threshold < b.gate.threshold);
        assert!(b.gate.threshold > loud.noise + b.gain && b.gate.threshold < VOICE_LEVEL - 12.);
        assert!(b.eq[0].db > a.eq[0].db && b.eq[5].db < a.eq[5].db);
        assert!(b.deesser > a.deesser);
    }

    #[test]
    fn reads_the_equalizers_people_already_have() {
        let text = "Preamp: -6.2 dB\nFilter 1: ON LSC Fc 105 Hz Gain 6.1 dB Q 0.70\n\
            Filter 2: ON PK Fc 1751 Hz Gain 4,4 dB Q 1.45\nFilter 3: OFF PK Fc 100 Hz Gain 4 dB Q 1\n\
            Filter: ON HPQ Fc 20 Hz Q 0.5\nDevice: Speakers\n";
        let (preamp, bands) = import(text).unwrap();
        assert_eq!((preamp, bands.len()), (-6.2, 3));
        assert_eq!(bands[0], Band::new(Shape::LowShelf, 105., 6.1, 0.7));
        assert_eq!(bands[2].shape, Shape::LowCut);
        assert!((response_db(&bands[1..2], 1_751., 48_000.) - 4.4).abs() < 0.01);
        assert!(import("hello: world").is_none());
    }
}
