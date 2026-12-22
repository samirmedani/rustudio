//! Keeps a microphone open while its page is shown.
//!
//! Windows only runs its effects when a program listens. Without the effect, what is heard here is
//! what the page draws. Nothing is kept, except by the guided setup for the time of its measurement.

use rustudio_audio::com::Com;
use rustudio_audio::stream::{Options, Recorder};
use rustudio_audio::{Devices, Result};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Sound kept for a page that would not read it: one second is plenty.
const KEPT: usize = 48_000;

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    /// Sample rate, or 0 as long as the microphone is not open.
    rate: AtomicU32,
    /// Heard since the last reading, mixed down to mono.
    sound: Mutex<Vec<f32>>,
}

pub struct Ear {
    pub id: String,
    shared: Arc<Shared>,
}

impl Ear {
    /// `id` is the complete identifier of the microphone.
    pub fn new(id: &str) -> Self {
        let shared = Arc::<Shared>::default();
        std::thread::spawn({
            let (id, shared) = (id.to_owned(), shared.clone());
            move || {
                let _com = Com::new();
                // Unplugged, or held by another program: it may come back.
                while !shared.stop.load(Relaxed) {
                    let _ = listen(&id, &shared);
                    shared.rate.store(0, Relaxed);
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
        });
        Self { id: id.to_owned(), shared }
    }

    pub fn rate(&self) -> Option<u32> {
        Some(self.shared.rate.load(Relaxed)).filter(|r| *r > 0)
    }

    /// Moves what has been heard since the last call to the end of `out`.
    pub fn take(&self, out: &mut Vec<f32>) {
        out.append(&mut self.shared.sound.lock().unwrap_or_else(|e| e.into_inner()));
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
    }
}

fn listen(id: &str, shared: &Shared) -> Result<()> {
    let recorder = Recorder::open(&Devices::new()?, Some(id), Options::default())?;
    recorder.start()?;
    shared.rate.store(recorder.rate(), Relaxed);
    let channels = recorder.channels();
    while !shared.stop.load(Relaxed) {
        recorder.wait(200);
        let mut sound = shared.sound.lock().unwrap_or_else(|e| e.into_inner());
        recorder.read(|frames, _| {
            sound.extend(frames.chunks_exact(channels).map(|f| f.iter().sum::<f32>() / channels as f32));
        })?;
        let extra = sound.len().saturating_sub(KEPT);
        sound.drain(..extra);
    }
    recorder.stop()
}
