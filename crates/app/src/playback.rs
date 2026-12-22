//! Plays a short sound in the current output: a recorded try of the voice, or a test sound.

use rustudio_audio::com::Com;
use rustudio_audio::stream::{Options, Player, Priority};
use rustudio_audio::{Devices, Result};
use rustudio_dsp::resample::Resampler;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    over: AtomicBool,
}

/// The sound stops when this value is dropped.
pub struct Playback(Arc<Shared>);

impl Playback {
    /// `sound` holds left and right samples. `output` is a complete identifier, or none for the
    /// output chosen in Windows.
    pub fn new(sound: Vec<[f32; 2]>, rate: u32, output: Option<String>) -> Self {
        let shared = Arc::<Shared>::default();
        std::thread::spawn({
            let shared = shared.clone();
            move || {
                if crate::outside::is_out_of_reach() {
                    std::thread::sleep(Duration::from_secs_f32(sound.len() as f32 / rate.max(1) as f32));
                } else {
                    let _com = Com::new();
                    let _priority = Priority::new();
                    let _ = play(&sound, rate, output.as_deref(), &shared);
                }
                shared.over.store(true, Relaxed);
            }
        });
        Self(shared)
    }

    pub fn is_over(&self) -> bool {
        self.0.over.load(Relaxed)
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.0.stop.store(true, Relaxed);
    }
}

fn play(sound: &[[f32; 2]], rate: u32, output: Option<&str>, shared: &Shared) -> Result<()> {
    let player = Player::open(&Devices::new()?, output, Options::default())?;
    player.name("Rustudio");
    let sound = at_rate(sound, rate, player.rate());
    let channels = player.channels();
    // Ends without a click, even when it is stopped on the way.
    let (mut at, mut level, fade) = (0, 1f32, 1. / (player.rate() as f32 * 0.02));
    let feed = |at: &mut usize, level: &mut f32| {
        player.write(player.room()?, |buffer| {
            for frame in buffer.chunks_exact_mut(channels) {
                let ending = shared.stop.load(Relaxed) || sound.len() - *at < (1. / fade) as usize;
                *level = if ending { (*level - fade).max(0.) } else { 1. };
                let [left, right] = sound.get(*at).copied().unwrap_or_default();
                *at = (*at + 1).min(sound.len());
                frame.fill(0.);
                match frame {
                    [mono] => *mono = (left + right) / 2. * *level,
                    [l, r, ..] => (*l, *r) = (left * *level, right * *level),
                    [] => {}
                }
            }
        })
    };
    feed(&mut at, &mut level)?;
    player.start()?;
    while at < sound.len() && level > 0. {
        player.wait(100);
        feed(&mut at, &mut level)?;
    }
    while player.queued()? > 0 {
        player.wait(50);
    }
    player.stop()
}

fn at_rate(sound: &[[f32; 2]], from: u32, to: u32) -> Vec<[f32; 2]> {
    if from == to {
        return sound.to_vec();
    }
    let side = |side: usize| {
        let (mut resampler, mut out) = (Resampler::new(from, to), Vec::new());
        sound.iter().for_each(|frame| resampler.push(frame[side], |x| out.push(x)));
        out
    };
    side(0).into_iter().zip(side(1)).map(|(l, r)| [l, r]).collect()
}
