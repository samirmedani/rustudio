//! Processing of a stream, without COM: settings, measurements, added sounds, silence.

use rustudio_dsp::{Flow, FlushDenormals, Output, OutputParams, Voice, VoiceParams};
use rustudio_link::{Link, Tap};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

/// Seconds of silence before the processing stops. The meters fall by 24 dB per second.
const SILENCE: usize = 5;

enum Unit {
    Voice(Box<Voice>),
    Output(Box<Output>),
}

pub struct Chain {
    link: Link,
    unit: Unit,
    seen: Option<u32>,
    rate: u32,
    channels: usize,
    /// Read position of the sounds to add to the microphone.
    at: u64,
    sounds: Vec<f32>,
    /// Frames of silence received in a row.
    quiet: usize,
    /// Nanoseconds per unit of the Windows counter.
    tick: f64,
}

fn counter() -> i64 {
    let mut now = 0;
    let _ = unsafe { QueryPerformanceCounter(&mut now) };
    now
}

impl Chain {
    /// Prepares everything the audio thread will use: that thread never allocates and never waits.
    pub fn new(link: Link, rate: u32, channels: usize, frames: usize) -> Option<Self> {
        link.resident();
        let mut seen = None;
        let unit = match link.flow()? {
            Flow::Input => {
                let p = link.changed::<VoiceParams>(&mut seen).unwrap_or_default();
                Unit::Voice(Box::new(Voice::new(rate, channels, p)?))
            }
            Flow::Output => {
                let p = link.changed::<OutputParams>(&mut seen).unwrap_or_default();
                Unit::Output(Box::new(Output::new(rate, channels, p)?))
            }
        };
        let mut frequency = 0;
        let _ = unsafe { QueryPerformanceFrequency(&mut frequency) };
        let chain = Self {
            at: link.clock(),
            link,
            unit,
            seen,
            rate,
            channels,
            sounds: vec![0.; frames],
            quiet: usize::MAX / 2,
            tick: 1e9 / frequency.max(1) as f64,
        };
        chain.link.started(std::process::id(), rate, channels as u32, chain.latency() as u32);
        Some(chain)
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Added delay, in frames.
    pub fn latency(&self) -> usize {
        match &self.unit {
            Unit::Voice(v) => v.latency(),
            Unit::Output(o) => o.latency(),
        }
    }

    pub fn failed(&self) {
        self.link.failed();
    }

    /// Processes an interleaved block in place. `silent`: Windows announces a silent block. Returns
    /// true if the result is silent.
    pub fn process(&mut self, buffer: &mut [f32], silent: bool) -> bool {
        let frames = buffer.len() / self.channels;
        let (metered, tapped) = self.link.watched();
        let begin = if metered { counter() } else { 0 };
        self.refresh();

        let mut sound = false;
        if matches!(self.unit, Unit::Voice(_)) {
            sound = self.link.take_sounds(self.at, &mut self.sounds[..frames]);
            self.at = self.at.wrapping_add(frames as u64);
        }

        self.quiet = if silent && !sound { self.quiet.saturating_add(frames) } else { 0 };
        // A few seconds of silence empty the filters, the limiter and the meters. After that, there
        // is nothing left to compute.
        let idle = self.quiet > SILENCE * self.rate as usize;
        if tapped {
            self.link.tap(Tap::Before, buffer, self.channels);
        }
        if !idle {
            let _flush = FlushDenormals::new();
            match &mut self.unit {
                Unit::Voice(v) => v.process(buffer, if sound { &self.sounds[..frames] } else { &[] }),
                Unit::Output(o) => o.process(buffer),
            }
        }
        if tapped {
            self.link.tap(Tap::After, buffer, self.channels);
            self.link.tapped(frames);
        }
        if metered {
            match &self.unit {
                Unit::Voice(v) => self.link.put_voice_meters(&v.meters()),
                Unit::Output(o) => self.link.put_output_meters(&o.meters()),
            }
            let nanos = (counter() - begin).max(0) as f64 * self.tick;
            self.link.measured(frames as u32, self.latency() as u32, nanos as u32);
        }
        silent && !sound && (idle || buffer.iter().all(|x| *x == 0.))
    }

    fn refresh(&mut self) {
        match &mut self.unit {
            Unit::Voice(v) => {
                if let Some(p) = self.link.changed::<VoiceParams>(&mut self.seen) {
                    v.set(p);
                }
            }
            Unit::Output(o) => {
                if let Some(p) = self.link.changed::<OutputParams>(&mut self.seen) {
                    o.set(p);
                }
            }
        }
    }
}
