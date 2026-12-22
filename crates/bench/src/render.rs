//! Passes a sound file through the chain of a microphone, exactly as the effect does inside Windows:
//! same code, same blocks of 10 ms. The delay is taken out, so that both files can be compared.

use crate::measure::{db, rms};
use rustudio_core::{presets, wav};
use rustudio_dsp::{FlushDenormals, Voice, VoiceParams};
use std::path::Path;
use std::time::Instant;

/// The voice against all that is not the voice, in dB, whatever the volume of each file (SI-SDR).
/// `voice` is the same recording, without its noise.
fn clearness(sound: &[[f32; 2]], voice: &[[f32; 2]]) -> f64 {
    let pairs = || sound.iter().zip(voice).map(|(s, v)| (f64::from(s[0]), f64::from(v[0])));
    let scale = pairs().map(|(s, v)| s * v).sum::<f64>() / pairs().map(|(_, v)| v * v).sum::<f64>();
    let rest: f64 = pairs().map(|(s, v)| (s - scale * v).powi(2)).sum();
    10. * (pairs().map(|(_, v)| (scale * v).powi(2)).sum::<f64>() / rest).log10()
}

pub fn run(input: &str, output: &str, changes: &[String]) {
    let limit = wav::MAX_SECONDS * wav::RATE as usize;
    let open =
        |path| rustudio_audio::decode::decode(Path::new(path), limit).expect("a sound Windows can read");
    let mut voice = VoiceParams { on: true, ..VoiceParams::default() };
    let mut clean = None;
    for change in changes {
        let (name, value) = change.split_once('=').expect("field=value");
        if name == "voice" {
            clean = Some(open(value));
        } else if name == "style" {
            let style =
                presets::voice_style(value).expect("natural, clear, broadcast, warm, headset or noisy");
            voice = presets::voice(style, None, &voice);
        } else {
            assert!(
                crate::set_voice(&mut voice, name, value.parse().expect("number")),
                "unknown field: {name}"
            );
        }
    }
    let before = open(input);
    let mut chain = Voice::new(wav::RATE, 2, voice).unwrap();
    let late = chain.latency();
    let mut sound = before.clone();
    sound.resize(before.len() + late, [0.; 2]);
    let _flush = FlushDenormals::new();
    let start = Instant::now();
    for block in sound.as_flattened_mut().chunks_mut(2 * wav::RATE as usize / 100) {
        chain.process(block, &[]);
    }
    let spent = start.elapsed().as_secs_f64();
    let seconds = before.len() as f64 / f64::from(wav::RATE);
    wav::write(Path::new(output), &sound[late..]).expect("a file that can be written");
    println!(
        "{{\"seconds\":{seconds:.2},\"delay_ms\":{:.2},\"core_pct\":{:.3},\"before_db\":{:.2},\"after_db\":{:.2}}}",
        late as f64 * 1_000. / f64::from(wav::RATE),
        spent / seconds * 100.,
        db(rms(before.as_flattened())),
        db(rms(sound[late..].as_flattened())),
    );
    if let Some(clean) = clean {
        println!(
            "{{\"voice_against_the_rest_db\":{{\"before\":{:.1},\"after\":{:.1}}}}}",
            clearness(&before, &clean),
            clearness(&sound[late..], &clean),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearness_ignores_the_volume_and_follows_the_noise() {
        let voice: Vec<_> = (0..4_800).map(|i| [(i as f32 * 0.1).sin(); 2]).collect();
        let noisy = |level: f32| -> Vec<_> {
            voice.iter().enumerate().map(|(i, v)| [v[0] * 0.5 + (i as f32 * 0.37).sin() * level; 2]).collect()
        };
        assert!((clearness(&noisy(0.5), &voice)).abs() < 0.1);
        assert!((clearness(&noisy(0.05), &voice) - 20.).abs() < 0.1);
    }
}
