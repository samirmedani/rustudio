//! Layout of the shared memory. Only atomic integers, no pointers.

use rustudio_dsp::params::{WORDS, Wire, Words};
use rustudio_dsp::{Flow, OutputMeters, VoiceMeters};
use std::sync::atomic::Ordering::{AcqRel, Acquire, Relaxed, Release, SeqCst};
use std::sync::atomic::{AtomicU32, AtomicU64, fence};

/// Frames kept in each ring: 0.68 s at 48 kHz.
pub const RING: usize = 1 << 15;
const MAGIC: u32 = u32::from_le_bytes(*b"RSTU");
/// Has to change whenever the layout or the meaning of a field does.
pub(crate) const PROTOCOL: u32 = 1;
/// A request for measurements never lasts longer, in milliseconds.
const LONGEST_WATCH: u64 = 10_000;

/// Listening rings: the sound before and after the processing, in mono.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap {
    Before = 0,
    After = 1,
}

#[repr(C, align(64))]
struct Settings {
    /// Odd during a write.
    generation: AtomicU32,
    check: AtomicU32,
    words: [AtomicU32; WORDS],
}

/// Requests from the agent and the interface. Nothing is measured without a recent request.
#[repr(C, align(64))]
struct Demand {
    meters_until: AtomicU64,
    tap_until: AtomicU64,
}

/// State published by the effect.
#[repr(C, align(64))]
struct Live {
    process: AtomicU32,
    rate: AtomicU32,
    channels: AtomicU32,
    block: AtomicU32,
    latency: AtomicU32,
    callbacks: AtomicU32,
    faults: AtomicU32,
    /// Time taken to compute a block, in nanoseconds: running average and maximum.
    mean: AtomicU32,
    worst: AtomicU32,
    meters: [AtomicU32; 12],
}

/// Sounds to add to the microphone. The effect publishes the clock, the agent writes ahead of it.
#[repr(C, align(64))]
struct Inject {
    clock: AtomicU64,
    start: AtomicU64,
    end: AtomicU64,
}

#[repr(C, align(4096))]
pub struct Shared {
    magic: AtomicU32,
    protocol: AtomicU32,
    flow: AtomicU32,
    settings: Settings,
    demand: Demand,
    live: Live,
    inject: Inject,
    tapped: AtomicU64,
    taps: [[AtomicU32; RING]; 2],
    sounds: [AtomicU32; RING],
}

/// Snapshot of the state of the effect.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Status {
    pub process: u32,
    pub rate: u32,
    pub channels: u32,
    /// Frames per call.
    pub block: u32,
    /// Added delay, in frames.
    pub latency: u32,
    pub callbacks: u32,
    pub faults: u32,
    /// Time taken to compute a block, in microseconds.
    pub mean: f32,
    pub worst: f32,
}

impl Status {
    /// Share of a core taken by the processing, from 0 to 1.
    pub fn load(&self) -> f32 {
        if self.block == 0 { 0. } else { self.mean * 1e-6 * self.rate as f32 / self.block as f32 }
    }
}

/// Clock common to all processes, in milliseconds since the computer started.
pub fn now_ms() -> u64 {
    #[cfg(windows)]
    unsafe {
        windows::Win32::System::SystemInformation::GetTickCount64()
    }
    #[cfg(not(windows))]
    0
}

fn checksum(words: &[u32; WORDS]) -> u32 {
    words.iter().fold(0x811c_9dc5, |h, w| (h ^ w).wrapping_mul(0x0100_0193).rotate_left(5))
}

impl Shared {
    /// Marks an area as blank. Missing settings mean "process nothing".
    pub fn initialize(&self, flow: Flow) {
        let s = &self.settings;
        // Settings written for the other kind of device, or by another version, mean nothing here.
        s.words.iter().chain([&s.check]).for_each(|word| word.store(0, Relaxed));
        s.generation.store((s.generation.load(Relaxed) & !1).wrapping_add(2), Release);
        self.flow.store(flow as u32, Relaxed);
        self.protocol.store(PROTOCOL, Relaxed);
        self.magic.store(MAGIC, Release);
    }

    pub fn flow(&self) -> Option<Flow> {
        (self.magic.load(Acquire) == MAGIC && self.protocol.load(Relaxed) == PROTOCOL)
            .then(|| match self.flow.load(Relaxed) {
                1 => Some(Flow::Input),
                2 => Some(Flow::Output),
                _ => None,
            })
            .flatten()
    }

    /// Publishes settings. Only one writer at a time: the agent of the active session.
    pub fn publish(&self, value: &impl Wire) {
        let words = Words::of(value).into_array();
        let s = &self.settings;
        let even = s.generation.load(SeqCst) & !1;
        s.generation.store(even.wrapping_add(1), SeqCst);
        fence(SeqCst);
        for (slot, word) in s.words.iter().zip(words) {
            slot.store(word, Relaxed);
        }
        s.check.store(checksum(&words), Relaxed);
        s.generation.store(even.wrapping_add(2), SeqCst);
    }

    /// Settings, if they have changed since `seen` and are consistent. Never waits: a write in
    /// progress will be read at the next call.
    #[inline]
    pub fn changed<T: Wire>(&self, seen: &mut Option<u32>) -> Option<T> {
        let s = &self.settings;
        let generation = s.generation.load(Acquire);
        if *seen == Some(generation) || generation & 1 != 0 {
            return None;
        }
        let words: [u32; WORDS] = std::array::from_fn(|i| s.words[i].load(Relaxed));
        let check = s.check.load(Relaxed);
        fence(SeqCst);
        if s.generation.load(Relaxed) != generation || check != checksum(&words) {
            return None;
        }
        *seen = Some(generation);
        Some(T::get(&mut Words::from_array(words)))
    }

    /// Asks for measurements for `ms` milliseconds, with the sound itself if `sound`.
    pub fn watch(&self, ms: u32, sound: bool) {
        let now = now_ms();
        let until = now + u64::from(ms).min(LONGEST_WATCH);
        let extend = |deadline: &AtomicU64| {
            // The clock starts again with the computer, the file does not: a deadline too far away
            // comes from another day.
            let _ = deadline.try_update(Relaxed, Relaxed, |old| {
                (old < until || old > now + LONGEST_WATCH).then_some(until)
            });
        };
        extend(&self.demand.meters_until);
        if sound {
            extend(&self.demand.tap_until);
        }
    }

    /// (measurements wanted, sound wanted). An absurd deadline is ignored.
    #[inline]
    pub fn watched(&self) -> (bool, bool) {
        let now = now_ms();
        let live = |until: &AtomicU64| (now..=now + LONGEST_WATCH).contains(&until.load(Relaxed));
        (live(&self.demand.meters_until), live(&self.demand.tap_until))
    }

    /// A new stream starts.
    pub fn started(&self, process: u32, rate: u32, channels: u32, latency: u32) {
        let l = &self.live;
        l.process.store(process, Relaxed);
        l.rate.store(rate, Relaxed);
        l.channels.store(channels, Relaxed);
        l.latency.store(latency, Relaxed);
        l.mean.store(0, Relaxed);
        l.worst.store(0, Relaxed);
    }

    /// A block has just been processed in `nanos` nanoseconds.
    #[inline]
    pub fn measured(&self, block: u32, latency: u32, nanos: u32) {
        let l = &self.live;
        l.block.store(block, Relaxed);
        l.latency.store(latency, Relaxed);
        let mean = l.mean.load(Relaxed);
        let next = if mean == 0 {
            nanos
        } else {
            mean.saturating_add_signed((nanos as i32).wrapping_sub(mean as i32) / 32)
        };
        l.mean.store(next, Relaxed);
        l.worst.fetch_max(nanos, Relaxed);
        l.callbacks.fetch_add(1, Release);
    }

    pub fn failed(&self) {
        self.live.faults.fetch_add(1, Relaxed);
    }

    pub fn status(&self) -> Status {
        let l = &self.live;
        let callbacks = l.callbacks.load(Acquire);
        Status {
            process: l.process.load(Relaxed),
            rate: l.rate.load(Relaxed),
            channels: l.channels.load(Relaxed),
            block: l.block.load(Relaxed),
            latency: l.latency.load(Relaxed),
            callbacks,
            faults: l.faults.load(Relaxed),
            mean: l.mean.load(Relaxed) as f32 / 1_000.,
            worst: l.worst.load(Relaxed) as f32 / 1_000.,
        }
    }

    /// Starts again with a fresh maximum, before a measurement.
    pub fn forget_worst(&self) {
        self.live.worst.store(0, Relaxed);
    }

    fn put_meters<const N: usize>(&self, values: [f32; N]) {
        for (slot, value) in self.live.meters.iter().zip(values) {
            slot.store(value.to_bits(), Relaxed);
        }
    }

    fn meters<const N: usize>(&self) -> [f32; N] {
        std::array::from_fn(|i| {
            let value = f32::from_bits(self.live.meters[i].load(Relaxed));
            if value.is_finite() { value } else { 0. }
        })
    }

    pub fn put_voice_meters(&self, m: &VoiceMeters) {
        self.put_meters([
            m.input,
            m.output,
            m.gate,
            m.compressor,
            m.deesser,
            m.limiter,
            m.leveler,
            m.loudness,
            m.speech,
        ]);
    }

    pub fn voice_meters(&self) -> VoiceMeters {
        let [input, output, gate, compressor, deesser, limiter, leveler, loudness, speech] = self.meters();
        VoiceMeters { input, output, gate, compressor, deesser, limiter, leveler, loudness, speech }
    }

    pub fn put_output_meters(&self, m: &OutputMeters) {
        self.put_meters([m.left, m.right, m.limiter, m.leveler, m.loudness]);
    }

    pub fn output_meters(&self) -> OutputMeters {
        let [left, right, limiter, leveler, loudness] = self.meters();
        OutputMeters { left, right, limiter, leveler, loudness }
    }

    /// Copies the interleaved sound of a block, mixed down to mono, into a listening ring.
    #[inline]
    pub fn tap(&self, which: Tap, buffer: &[f32], channels: usize) {
        let at = self.tapped.load(Relaxed);
        let ring = &self.taps[which as usize];
        let scale = 1. / channels as f32;
        for (i, frame) in buffer.chunks_exact(channels).enumerate() {
            let mono = frame.iter().sum::<f32>() * scale;
            ring[(at as usize).wrapping_add(i) % RING].store(mono.to_bits(), Relaxed);
        }
    }

    /// Makes visible the frames that both rings have just received.
    #[inline]
    pub fn tapped(&self, frames: usize) {
        self.tapped.fetch_add(frames as u64, Release);
    }

    /// Adds to `out` the sound that has arrived since `from`, and returns the new position. A late
    /// reader starts again from the oldest sound still available.
    pub fn listen(&self, which: Tap, from: u64, out: &mut Vec<f32>) -> u64 {
        let end = self.tapped.load(Acquire);
        // Room for a block: the effect may already be writing what comes next.
        let oldest = end.saturating_sub(RING as u64 / 2);
        let from = if (oldest..=end).contains(&from) { from } else { oldest };
        let ring = &self.taps[which as usize];
        out.extend((from..end).map(|i| f32::from_bits(ring[i as usize % RING].load(Relaxed))));
        end
    }

    /// Current position of the listening rings.
    pub fn heard(&self) -> u64 {
        self.tapped.load(Acquire)
    }

    /// Clock of the microphone, in frames. It only moves while a program listens to the microphone.
    pub fn clock(&self) -> u64 {
        self.inject.clock.load(Acquire)
    }

    /// Starts a series of sounds `lead` frames after the clock, and returns its first position.
    pub fn begin_sounds(&self, lead: usize) -> u64 {
        let i = &self.inject;
        i.end.store(0, SeqCst);
        let start = i.clock.load(SeqCst) + lead.min(RING / 2) as u64;
        i.start.store(start, SeqCst);
        i.end.store(start, SeqCst);
        start
    }

    /// Writes sounds after the previous ones and returns the number of frames accepted: never more
    /// than the free room ahead of the clock.
    pub fn add_sounds(&self, sound: &[f32]) -> usize {
        let i = &self.inject;
        let end = i.end.load(Relaxed);
        let room = (i.clock.load(Acquire) + RING as u64 / 2).saturating_sub(end);
        let n = sound.len().min(room as usize);
        for (k, x) in sound[..n].iter().enumerate() {
            self.sounds[(end as usize).wrapping_add(k) % RING].store(x.to_bits(), Relaxed);
        }
        i.end.store(end + n as u64, Release);
        n
    }

    /// Frames written that the microphone has not read yet.
    pub fn pending_sounds(&self) -> usize {
        let i = &self.inject;
        i.end.load(Relaxed).saturating_sub(i.clock.load(Acquire)).min(RING as u64) as usize
    }

    pub fn stop_sounds(&self) {
        self.inject.end.store(0, SeqCst);
    }

    /// Reads the sounds to add from `at` on, then moves the common clock forward. Returns false if
    /// there is nothing to add: `out` is then left as it is.
    #[inline]
    pub fn take_sounds(&self, at: u64, out: &mut [f32]) -> bool {
        let i = &self.inject;
        let (start, end) = (i.start.load(SeqCst), i.end.load(Acquire));
        let until = at.wrapping_add(out.len() as u64);
        let (from, to) = (start.max(at), end.min(until));
        let some = from < to && end.wrapping_sub(at) <= RING as u64;
        if some {
            for (k, x) in out.iter_mut().enumerate() {
                let here = at + k as u64;
                *x = if (from..to).contains(&here) {
                    f32::from_bits(self.sounds[here as usize % RING].load(Relaxed))
                } else {
                    0.
                };
            }
        }
        i.clock.fetch_max(until, AcqRel);
        some
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustudio_dsp::{OutputParams, VoiceParams};

    fn shared(flow: Flow) -> Box<Shared> {
        // Only atomic integers: an area full of zeros is a valid value.
        let s: Box<Shared> = unsafe { Box::new_zeroed().assume_init() };
        s.initialize(flow);
        s
    }

    #[test]
    fn settings_get_across_without_loss() {
        let s = shared(Flow::Input);
        let mut seen = None;
        assert_eq!(s.flow(), Some(Flow::Input));
        assert!(s.changed::<VoiceParams>(&mut seen).is_none(), "blank area: nothing to read");
        let p = VoiceParams { on: true, gain: 4.5, denoise: 80., ..VoiceParams::default() };
        s.publish(&p);
        assert_eq!(s.changed::<VoiceParams>(&mut seen), Some(p));
        assert!(s.changed::<VoiceParams>(&mut seen).is_none(), "already read");
    }

    #[test]
    fn an_interrupted_write_is_ignored() {
        let s = shared(Flow::Output);
        let p = OutputParams { on: true, preamp: -3., ..OutputParams::default() };
        s.publish(&p);
        s.settings.generation.fetch_add(1, SeqCst);
        assert!(s.changed::<OutputParams>(&mut None).is_none());
        s.publish(&p);
        assert_eq!(s.changed::<OutputParams>(&mut None), Some(p));
        s.settings.words[3].fetch_xor(1, SeqCst);
        assert!(s.changed::<OutputParams>(&mut None).is_none(), "damaged content");
    }

    #[test]
    fn a_read_never_mixes_two_writes() {
        let s = shared(Flow::Output);
        std::thread::scope(|scope| {
            let writer = scope.spawn(|| {
                for i in 0..30_000 {
                    let x = (i % 200) as f32 / 10.;
                    let mut p = OutputParams { preamp: x, ..OutputParams::default() };
                    p.eq.iter_mut().for_each(|b| b.db = x);
                    s.publish(&p);
                }
            });
            let (mut seen, mut read) = (None, 0);
            while !writer.is_finished() || read == 0 {
                if let Some(p) = s.changed::<OutputParams>(&mut seen) {
                    assert!(p.eq.iter().all(|b| b.db == p.preamp));
                    read += 1;
                }
            }
        });
    }

    #[test]
    fn sounds_arrive_in_order_and_only_once() {
        let s = shared(Flow::Input);
        let (mut at, mut out, mut heard) = (s.clock(), vec![0.; 480], Vec::new());
        assert!(!s.take_sounds(at, &mut out));
        at += 480;
        assert_eq!(s.begin_sounds(100), 580);
        let sound: Vec<f32> = (1..=5_000).map(|x| x as f32).collect();
        assert_eq!(s.add_sounds(&sound), 5_000);
        assert_eq!(s.pending_sounds(), 5_100);
        for _ in 0..15 {
            if s.take_sounds(at, &mut out) {
                heard.extend_from_slice(&out);
            }
            at += 480;
        }
        assert!(heard[..100].iter().all(|x| *x == 0.));
        assert_eq!(heard[100..5_100], sound);
        assert!(heard[5_100..].iter().all(|x| *x == 0.));
        assert_eq!(s.pending_sounds(), 0);
    }

    #[test]
    fn two_readers_hear_the_same_sounds() {
        let s = shared(Flow::Input);
        s.begin_sounds(0);
        s.add_sounds(&[1.; 960]);
        let (mut a, mut b) = ([0.; 480], [0.; 480]);
        for round in 0..2u64 {
            assert!(s.take_sounds(round * 480, &mut a) && s.take_sounds(round * 480, &mut b));
            assert!(a == [1.; 480] && a == b);
        }
        assert_eq!(s.clock(), 960);
    }

    #[test]
    fn an_absurd_producer_produces_nothing() {
        let s = shared(Flow::Input);
        let mut out = [0.5; 64];
        for (start, end) in [(0, u64::MAX), (u64::MAX, 3), (0, RING as u64 * 9), (50, 10)] {
            s.inject.start.store(start, SeqCst);
            s.inject.end.store(end, SeqCst);
            assert!(!s.take_sounds(s.clock(), &mut out));
        }
        assert_eq!(out, [0.5; 64]);
    }

    #[test]
    fn a_listener_follows_the_effect_and_catches_up_when_late() {
        let s = shared(Flow::Input);
        let mut out = Vec::new();
        let mut at = s.heard();
        s.tap(Tap::Before, &[1., 3., 2., 4.], 2);
        s.tap(Tap::After, &[0.; 4], 2);
        s.tapped(2);
        at = s.listen(Tap::Before, at, &mut out);
        assert_eq!(out, [2., 3.]);
        out.clear();
        for _ in 0..200 {
            s.tap(Tap::Before, &[7.; 480], 1);
            s.tapped(480);
        }
        s.listen(Tap::Before, at, &mut out);
        assert_eq!(out.len(), RING / 2);
        assert!(out.iter().all(|x| *x == 7.));
    }

    #[test]
    fn nothing_is_measured_without_a_request() {
        let s = shared(Flow::Output);
        assert_eq!(s.watched(), (false, false));
        s.watch(500, false);
        assert_eq!(s.watched(), (true, false));
        s.watch(500, true);
        assert_eq!(s.watched(), (true, true));
        s.demand.tap_until.store(u64::MAX, SeqCst);
        assert_eq!(s.watched(), (true, false), "a damaged deadline does not last for ever");
        s.watch(500, true);
        assert_eq!(s.watched(), (true, true), "nor does it prevent new requests");
    }

    #[test]
    fn a_blank_area_forgets_the_settings_of_another_device() {
        let s = shared(Flow::Output);
        let mut seen = None;
        s.publish(&OutputParams { on: true, preamp: -9., ..OutputParams::default() });
        assert!(s.changed::<OutputParams>(&mut seen).is_some());
        s.initialize(Flow::Input);
        assert!(s.changed::<VoiceParams>(&mut None).is_none());
        let p = VoiceParams { on: true, gain: 3., ..VoiceParams::default() };
        s.publish(&p);
        assert_eq!(s.changed::<VoiceParams>(&mut seen), Some(p), "a reader already there sees what follows");
    }
}
