//! Reads the levels and the sound of the computer, for the meters.

use crate::ear::Ear;
use crate::live::FLOOR;
use rustudio_audio::Devices;
use rustudio_audio::device::{Meter, id_of};
use rustudio_dsp::{Flow, OutputMeters, VoiceMeters, gain_to_db};
use rustudio_link::{Link, Status, Tap};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Devices are given by their short identifier.
pub trait Probe {
    /// Measurements of the voice chain, or nothing when it does not run.
    fn voice(&mut self, guid: &str) -> Option<VoiceMeters>;
    fn output(&mut self, guid: &str) -> Option<OutputMeters>;
    /// Last figures of the effect of a device, even when nothing plays there now.
    fn status(&mut self, guid: &str) -> Option<Status>;
    /// Level of a device as Windows sees it, in dBFS.
    fn peak(&mut self, flow: Flow, guid: &str) -> f32;
    /// Adds what a device has heard since the last call, before and after its processing. Returns the
    /// sample rate, or nothing when the sound cannot be read.
    fn listen(&mut self, flow: Flow, guid: &str, before: &mut Vec<f32>, after: &mut Vec<f32>) -> Option<u32>;
    /// Keeps this microphone open, or none.
    fn open(&mut self, guid: Option<&str>);
    /// Effects have been installed or removed: looks for them again.
    fn forget(&mut self);
}

/// The effect of a device, seen from here.
struct Effect {
    link: Link,
    /// Blocks processed, and when that number last moved.
    blocks: u32,
    moved: Instant,
    /// Position reached in its sound.
    at: Option<u64>,
}

impl Effect {
    /// Asks for measurements, and tells whether they come.
    fn runs(&mut self, sound: bool) -> bool {
        self.link.watch(1_000, sound);
        let blocks = self.link.status().callbacks;
        if blocks != self.blocks {
            (self.blocks, self.moved) = (blocks, Instant::now());
        }
        self.moved.elapsed() < Duration::from_millis(150)
    }
}

#[derive(Default)]
pub struct Computer {
    effects: HashMap<String, Option<Effect>>,
    devices: Option<Devices>,
    meters: HashMap<String, Option<Meter>>,
    ear: Option<Ear>,
}

impl Computer {
    fn effect(&mut self, guid: &str) -> Option<&mut Effect> {
        if !self.effects.contains_key(guid) {
            let path = rustudio_link::path_of(&rustudio_link::folder(), guid);
            let effect = path.and_then(|p| Link::open(&p).ok()).map(|link| {
                // Long ago: nothing says yet that it runs.
                let moved = Instant::now().checked_sub(Duration::from_secs(1)).unwrap_or_else(Instant::now);
                Effect { blocks: link.status().callbacks, link, moved, at: None }
            });
            self.effects.insert(guid.to_owned(), effect);
        }
        self.effects.get_mut(guid)?.as_mut()
    }
}

impl Probe for Computer {
    fn voice(&mut self, guid: &str) -> Option<VoiceMeters> {
        let effect = self.effect(guid)?;
        effect.runs(false).then(|| effect.link.voice_meters())
    }

    fn output(&mut self, guid: &str) -> Option<OutputMeters> {
        let effect = self.effect(guid)?;
        effect.runs(false).then(|| effect.link.output_meters())
    }

    fn status(&mut self, guid: &str) -> Option<Status> {
        let status = self.effect(guid)?.link.status();
        (status.callbacks > 0).then_some(status)
    }

    fn peak(&mut self, flow: Flow, guid: &str) -> f32 {
        if self.devices.is_none() {
            self.devices = Devices::new().ok();
        }
        if !self.meters.contains_key(guid) {
            let meter = self.devices.as_ref().and_then(|d| d.meter(&id_of(flow, guid)).ok());
            self.meters.insert(guid.to_owned(), meter);
        }
        self.meters.get(guid).and_then(Option::as_ref).map_or(FLOOR, |m| gain_to_db(m.peak()))
    }

    fn listen(&mut self, flow: Flow, guid: &str, before: &mut Vec<f32>, after: &mut Vec<f32>) -> Option<u32> {
        if let Some(effect) = self.effect(guid)
            && effect.runs(true)
        {
            // The first time, only what comes from now on.
            let from = effect.at.unwrap_or_else(|| effect.link.heard());
            let start = after.len();
            effect.link.listen(Tap::After, from, after);
            let end = effect.link.listen(Tap::Before, from, before);
            // A block may have arrived between the two readings.
            after.resize(start + (end - from) as usize, 0.);
            effect.at = Some(end);
            return Some(effect.link.status().rate);
        }
        let ear = self.ear.as_ref().filter(|e| flow == Flow::Input && e.id == id_of(flow, guid))?;
        let rate = ear.rate()?;
        let start = before.len();
        ear.take(before);
        after.extend_from_slice(&before[start..]);
        Some(rate)
    }

    fn open(&mut self, guid: Option<&str>) {
        let id = guid.map(|g| id_of(Flow::Input, g));
        if self.ear.as_ref().map(|e| &e.id) != id.as_ref() {
            self.ear = id.map(|id| Ear::new(&id));
        }
    }

    fn forget(&mut self) {
        self.effects.clear();
        self.meters.clear();
    }
}
