//! Settings worth keeping from Rustudio 6: the headphone equalizer and the microphone chains.

use crate::headphones;
use crate::settings::Correction;
use rustudio_dsp::{Band, Shape, VoiceParams};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Legacy {
    pub on: bool,
    pub bands: Vec<Band>,
    pub headphones: Option<Correction>,
    pub curves: BTreeMap<String, Vec<Band>>,
    /// By Windows device identifier.
    pub voices: BTreeMap<String, VoiceParams>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct State {
    hp_eq: Equalizer,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Equalizer {
    enabled: bool,
    headphone: Option<String>,
    bands: Vec<f32>,
    custom: BTreeMap<String, Vec<f32>>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Microphones {
    mics: BTreeMap<String, Microphone>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Microphone {
    enabled: bool,
    gain_db: f32,
    hpf: bool,
    hpf_hz: f32,
}

/// The ten fixed bands of Rustudio 6.
fn bands(gains: &[f32]) -> Vec<Band> {
    const HZ: [f32; 10] = [31., 62., 125., 250., 500., 1_000., 2_000., 4_000., 8_000., 16_000.];
    let used = HZ.iter().zip(gains).filter(|(_, db)| db.abs() >= 0.1);
    used.map(|(hz, db)| Band::new(Shape::Bell, *hz, *db, 1.41).sanitized()).collect()
}

/// Reads the files of Rustudio 6, or nothing when there is nothing to keep.
pub fn read(state: Option<&str>, microphones: Option<&str>) -> Option<Legacy> {
    let eq = state.and_then(|s| serde_json::from_str::<State>(s).ok()).unwrap_or_default().hp_eq;
    let mics = microphones.and_then(|s| serde_json::from_str::<Microphones>(s).ok()).unwrap_or_default().mics;
    let legacy = Legacy {
        on: eq.enabled,
        bands: bands(&eq.bands),
        headphones: eq.headphone.as_deref().and_then(headphones::find).map(|m| m.correction()),
        curves: eq.custom.iter().map(|(name, gains)| (name.clone(), bands(gains))).collect(),
        voices: mics
            .into_iter()
            .filter(|(_, m)| m.enabled)
            .map(|(guid, m)| {
                let low_cut = if m.hpf { m.hpf_hz } else { 0. };
                (
                    guid,
                    VoiceParams { on: true, gain: m.gain_db, low_cut, ..VoiceParams::default() }.sanitized(),
                )
            })
            .collect(),
    };
    let kept = !legacy.bands.is_empty()
        || legacy.headphones.is_some()
        || !legacy.curves.is_empty()
        || !legacy.voices.is_empty();
    kept.then_some(legacy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_equalizer_and_the_microphones_are_kept() {
        let state = r#"{"volumes":{},"hp_eq":{"enabled":true,"headphone":"Sennheiser HD 560S","style":"x",
            "bands":[7,9,0,0,0,0,0,0,0,-2],"custom":{"Mine":[0,3,0,0,0,0,0,0,0,0]}}}"#;
        let mics =
            r#"{"mics":{"{a}":{"enabled":true,"gain_db":6,"hpf":true,"hpf_hz":80},"{b}":{"enabled":false}}}"#;
        let l = read(Some(state), Some(mics)).unwrap();
        assert!(l.on && l.headphones.is_some());
        assert_eq!(
            l.bands.iter().map(|b| (b.hz, b.db)).collect::<Vec<_>>(),
            [(31., 7.), (62., 9.), (16_000., -2.)]
        );
        assert_eq!(l.curves["Mine"].len(), 1);
        assert_eq!(l.voices.len(), 1);
        assert_eq!((l.voices["{a}"].gain, l.voices["{a}"].low_cut), (6., 80.));
    }

    #[test]
    fn nothing_useful_gives_nothing() {
        assert_eq!(read(None, None), None);
        assert_eq!(read(Some("{}"), Some("broken")), None);
    }
}
