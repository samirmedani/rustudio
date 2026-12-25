//! What moves: level meters, the voice as it goes by, the spectrum.
//!
//! A page is laid out once, then kept as it is. What moves is painted over it by a view of its own,
//! at the pace of the screen, and only as long as something moves. Silence costs nothing.

use crate::probe::Probe;
use crate::studio;
use gpui::{
    App, Bounds, Canvas, ContentMask, Context, Global, IntoElement, Pixels, Render, Styled, Window, canvas,
};
use rustudio_dsp::analysis::Analyzer;
use rustudio_dsp::{Flow, VoiceMeters, gain_to_db};
use rustudio_link::Status;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Level under which a meter shows nothing, in dBFS.
pub const FLOOR: f32 = -60.;
/// How fast a meter comes down, in decibels per second.
const FALL: f32 = 28.;
/// How long the highest level stays marked, in seconds.
const HOLD: f32 = 1.2;

/// Shortest time between two pictures: every one of a screen up to 165 Hz, 120 per second beyond.
const FRAME: Duration = Duration::from_millis(6);
/// How often a still window looks whether something moves again.
const REST: Duration = Duration::from_millis(90);

/// Place of a level on a meter, from 0 to 1. The top 20 dB, where one works, take half of it.
pub fn position(db: f32) -> f32 {
    const SCALE: [(f32, f32); 7] =
        [(-60., 0.), (-50., 0.075), (-40., 0.15), (-30., 0.3), (-20., 0.5), (-10., 0.75), (0., 1.)];
    for pair in SCALE.windows(2) {
        let ((from, low), (to, high)) = (pair[0], pair[1]);
        if db < to {
            return (low + (db - from) / (to - from) * (high - low)).max(0.);
        }
    }
    1.
}

/// Level shown by a meter: up at once, down slowly, with a mark that stays at the top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Needle {
    pub db: f32,
    pub top: f32,
    held: f32,
}

impl Needle {
    const DOWN: Self = Self { db: FLOOR, top: FLOOR, held: 0. };

    fn follow(&mut self, db: f32, seconds: f32) {
        self.db = db.max(self.db - FALL * seconds).max(FLOOR);
        self.held += seconds;
        if self.db >= self.top {
            (self.top, self.held) = (self.db, 0.);
        } else if self.held > HOLD {
            self.top = (self.top - FALL * seconds).max(self.db);
        }
    }

    fn moves(&self) -> bool {
        self.top > FLOOR
    }
}

/// Where a level comes from. Devices are given by their short identifier.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Source {
    /// The loudest of these programs.
    Programs(Vec<String>),
    /// What leaves a microphone, once processed.
    Voice(String),
    Left(String),
    Right(String),
}

/// The voice as it goes by: one column every 20 ms, before then after the processing.
#[derive(Default)]
pub struct Ribbon {
    pub columns: VecDeque<[f32; 2]>,
    /// Part of the next column already heard, from 0 to 1.
    pub part: f32,
    peaks: [f32; 2],
    count: usize,
}

impl Ribbon {
    /// Columns kept: more than the widest window shows.
    const KEPT: usize = 1_024;

    fn add(&mut self, before: &[f32], after: &[f32], rate: u32) {
        let length = (rate as usize / 50).max(1);
        for (x, y) in before.iter().zip(after) {
            self.peaks = [self.peaks[0].max(x.abs()), self.peaks[1].max(y.abs())];
            self.count += 1;
            if self.count == length {
                self.columns.push_back(self.peaks);
                (self.peaks, self.count) = ([0.; 2], 0);
            }
        }
        while self.columns.len() > Self::KEPT {
            self.columns.pop_front();
        }
        self.part = self.count as f32 / length as f32;
    }

    fn moves(&self) -> bool {
        self.columns.iter().any(|c| c[0].max(c[1]) > 0.001)
    }
}

/// Last sounds of a device.
#[derive(Default)]
struct Sound {
    before: Vec<f32>,
    after: Vec<f32>,
    rate: u32,
    /// Picture for which it was read, and how much of it was new then.
    picture: u64,
    new: usize,
    ribbon: Ribbon,
    /// Before and after the processing.
    spectra: [Vec<f32>; 2],
}

/// Which side of the processing one looks at.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Before,
    After,
}

/// Sound of a microphone kept on request: for the guided setup, and to try one's voice.
#[derive(Clone, Default)]
pub struct Tape {
    guid: String,
    pub rate: u32,
    pub before: Vec<f32>,
    pub after: Vec<f32>,
}

/// Nobody needs more than that.
const LONGEST_TAPE: usize = 60 * 48_000;

type Paint = Rc<dyn Fn(Bounds<Pixels>, &mut Live, &mut Window, &mut App)>;

/// Something that moves, and its place in the page.
struct Slot {
    bounds: Bounds<Pixels>,
    mask: ContentMask<Pixels>,
    paint: Paint,
}

pub struct Live {
    probe: Box<dyn Probe>,
    programs: HashMap<String, f32>,
    needles: HashMap<Source, Needle>,
    sounds: HashMap<String, Sound>,
    analyzer: Analyzer,
    tape: Option<Tape>,
    slots: Vec<Slot>,
    /// Number of the picture being painted, and time since the previous one in seconds.
    picture: u64,
    seconds: f32,
    moves: bool,
}

struct Shared(Rc<RefCell<Live>>);

impl Global for Shared {}

pub fn start(probe: Box<dyn Probe>, cx: &mut App) {
    cx.set_global(Shared(Rc::new(RefCell::new(Live {
        probe,
        programs: HashMap::new(),
        needles: HashMap::new(),
        sounds: HashMap::new(),
        analyzer: Analyzer::new(),
        tape: None,
        slots: Vec::new(),
        picture: 0,
        seconds: 0.,
        moves: false,
    }))));
}

fn shared(cx: &App) -> Rc<RefCell<Live>> {
    cx.global::<Shared>().0.clone()
}

/// Peaks sent by the agent.
pub fn receive(levels: Vec<(String, f32)>, cx: &App) {
    shared(cx).borrow_mut().programs = levels.into_iter().collect();
}

/// The page is about to be laid out again, with all that moves in it.
pub fn begin(cx: &App) {
    shared(cx).borrow_mut().slots.clear();
}

/// Another page takes the place.
pub fn clear(cx: &App) {
    let shared = shared(cx);
    let mut live = shared.borrow_mut();
    live.slots.clear();
    live.needles.clear();
    live.sounds.clear();
    live.tape = None;
    live.probe.open(None);
}

/// Keeps the sound of a microphone shown on the page from now on, or stops. Returns what was kept.
pub fn record(guid: Option<&str>, cx: &App) -> Option<Tape> {
    let tape = guid.map(|guid| Tape { guid: guid.to_owned(), ..Tape::default() });
    std::mem::replace(&mut shared(cx).borrow_mut().tape, tape)
}

/// Keeps a microphone open, so that its effect runs and its level shows.
pub fn open(guid: Option<&str>, cx: &App) {
    shared(cx).borrow_mut().probe.open(guid);
}

/// What the effect of a device says of itself, if there is one.
pub fn status(guid: &str, cx: &App) -> Option<Status> {
    shared(cx).borrow_mut().probe.status(guid)
}

/// Pictures painted so far.
#[cfg(feature = "capture")]
pub fn pictures(cx: &App) -> u64 {
    shared(cx).borrow().picture
}

/// Effects have been installed or removed.
pub fn forget_effects(cx: &App) {
    shared(cx).borrow_mut().probe.forget();
}

/// Part of a page that moves. `paint` only draws: it runs again for each picture.
pub fn live(paint: impl Fn(Bounds<Pixels>, &mut Live, &mut Window, &mut App) + 'static) -> Canvas<()> {
    canvas(
        move |bounds, window, cx| {
            let slot = Slot { bounds, mask: window.content_mask(), paint: Rc::new(paint) };
            shared(cx).borrow_mut().slots.push(slot);
        },
        |_, (), _, _| {},
    )
}

impl Live {
    pub fn level(&mut self, source: Source) -> Needle {
        let db = self.read(&source);
        let seconds = self.seconds;
        let needle = self.needles.entry(source).or_insert(Needle::DOWN);
        needle.follow(db, seconds);
        self.moves |= needle.moves();
        *needle
    }

    /// Current level, in dBFS. Without the effect, Windows gives that of the device.
    fn read(&mut self, source: &Source) -> f32 {
        let probe = &mut self.probe;
        match source {
            Source::Programs(keys) => {
                gain_to_db(keys.iter().filter_map(|k| self.programs.get(k)).fold(0f32, |a, b| a.max(*b)))
            }
            Source::Voice(guid) => {
                probe.voice(guid).map_or_else(|| probe.peak(Flow::Input, guid), |m| m.output)
            }
            Source::Left(guid) => {
                probe.output(guid).map_or_else(|| probe.peak(Flow::Output, guid), |m| m.left)
            }
            Source::Right(guid) => {
                probe.output(guid).map_or_else(|| probe.peak(Flow::Output, guid), |m| m.right)
            }
        }
    }

    /// Something else is moving: another picture is needed.
    pub fn go_on(&mut self) {
        self.moves = true;
    }

    /// Measurements of the voice chain, or nothing when it does not run.
    pub fn voice(&mut self, guid: &str) -> Option<VoiceMeters> {
        let meters = self.probe.voice(guid);
        self.moves |= meters.is_some();
        meters
    }

    /// Reads the new sound of a device, once per picture.
    fn hear(&mut self, flow: Flow, guid: &str) -> &mut Sound {
        let sound = self.sounds.entry(guid.to_owned()).or_default();
        if sound.picture != self.picture {
            sound.picture = self.picture;
            let extra = sound.before.len().saturating_sub(2 * Analyzer::SIZE);
            sound.before.drain(..extra);
            sound.after.drain(..extra);
            let start = sound.before.len();
            match self.probe.listen(flow, guid, &mut sound.before, &mut sound.after) {
                Some(rate) => sound.rate = rate,
                None => sound.rate = 0,
            }
            sound.new = sound.before.len() - start;
            if let Some(tape) = self.tape.as_mut().filter(|t| t.guid == guid && t.before.len() < LONGEST_TAPE)
            {
                tape.rate = sound.rate;
                tape.before.extend_from_slice(&sound.before[start..]);
                tape.after.extend_from_slice(&sound.after[start..]);
            }
        }
        // Silence is recorded too.
        self.moves |= self.tape.is_some();
        sound
    }

    pub fn ribbon(&mut self, guid: &str) -> &Ribbon {
        let sound = self.hear(Flow::Input, guid);
        let start = sound.before.len() - sound.new;
        if sound.rate > 0 {
            sound.ribbon.add(&sound.before[start..], &sound.after[start..], sound.rate);
        }
        let moves = sound.ribbon.moves();
        self.moves |= moves;
        &self.sounds[guid].ribbon
    }

    /// Level of `count` bands evenly spaced on the logarithmic scale of frequencies, in dBFS. Nothing
    /// when the sound of the device cannot be read.
    pub fn spectrum(&mut self, flow: Flow, guid: &str, side: Side, count: usize) -> Option<&[f32]> {
        let fall = FALL * 1.5 * self.seconds;
        self.hear(flow, guid);
        let sound = self.sounds.get_mut(guid)?;
        if sound.rate == 0 {
            return None;
        }
        let mut now = vec![-120.; count];
        let heard = if side == Side::Before { &sound.before } else { &sound.after };
        self.analyzer.run(heard, sound.rate as f32, &mut now);
        let spectrum = &mut sound.spectra[side as usize];
        spectrum.resize(count, -120.);
        for (shown, now) in spectrum.iter_mut().zip(now) {
            *shown = now.max(*shown - fall);
        }
        self.moves |= spectrum.iter().any(|db| *db > -90.);
        Some(spectrum)
    }

    /// Something that Windows or the agent says to be loud enough to be shown.
    fn stirs(&mut self) -> bool {
        let sources: Vec<Source> = self.needles.keys().cloned().collect();
        sources.iter().any(|source| self.read(source) > FLOOR)
            || self.sounds.keys().cloned().collect::<Vec<_>>().iter().any(|guid| {
                self.probe.voice(guid).is_some()
                    || self.probe.output(guid).is_some_and(|m| m.left.max(m.right) > FLOOR)
                    || self.probe.peak(Flow::Input, guid) > FLOOR
            })
    }
}

/// Paints what moves. Lies over the page.
pub struct Layer {
    painted: Instant,
    awake: bool,
}

impl Layer {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            let mut turn = 0u32;
            loop {
                cx.background_executor().timer(REST).await;
                let looked = this.update(cx, |layer, cx| {
                    let programs = || {
                        let shared = shared(cx);
                        let live = shared.borrow();
                        live.needles.keys().any(|s| matches!(s, Source::Programs(_)))
                    };
                    // The agent sends levels for two seconds after each request.
                    if turn.is_multiple_of(12) && programs() {
                        cx.defer(studio::watch);
                    }
                    if !layer.awake && shared(cx).borrow_mut().stirs() {
                        cx.notify();
                    }
                });
                if looked.is_err() {
                    break;
                }
                turn = turn.wrapping_add(1);
            }
        })
        .detach();
        Self { painted: Instant::now(), awake: false }
    }

    fn paint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shared = shared(cx);
        let mut live = shared.borrow_mut();
        live.seconds = self.painted.elapsed().as_secs_f32().min(0.2);
        live.picture += 1;
        live.moves = false;
        self.painted = Instant::now();
        let slots = std::mem::take(&mut live.slots);
        for slot in &slots {
            window.with_content_mask(Some(slot.mask), |window| {
                (slot.paint)(slot.bounds, &mut live, window, cx);
            });
        }
        live.slots = slots;
        self.awake = live.moves;
        if self.awake {
            self.again(window, cx);
        }
    }

    /// Paints again as soon as the time of a picture has gone by.
    fn again(&self, window: &Window, cx: &mut Context<Self>) {
        let (this, painted) = (cx.entity(), self.painted);
        window.on_next_frame(move |window, cx| {
            this.update(
                cx,
                |layer, cx| {
                    if painted.elapsed() >= FRAME { cx.notify() } else { layer.again(window, cx) }
                },
            );
        });
    }
}

impl Render for Layer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        canvas(|_, _, _| {}, move |_, (), window, cx| this.update(cx, |layer, cx| layer.paint(window, cx)))
            .absolute()
            .size_full()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_of_a_meter_is_for_the_top_twenty_decibels() {
        assert_eq!((position(-90.), position(FLOOR), position(-20.), position(3.)), (0., 0., 0.5, 1.));
        assert!((-59..0).all(|db| position(db as f32) > position(db as f32 - 1.)));
    }

    #[test]
    fn a_needle_goes_up_at_once_and_comes_down_slowly() {
        let mut needle = Needle::DOWN;
        needle.follow(-10., 0.016);
        assert_eq!((needle.db, needle.top), (-10., -10.));
        needle.follow(-60., 0.5);
        assert_eq!((needle.db, needle.top), (-24., -10.));
        for _ in 0..200 {
            needle.follow(-60., 0.05);
        }
        assert!(!needle.moves());
    }

    #[test]
    fn a_ribbon_has_fifty_columns_per_second() {
        let mut ribbon = Ribbon::default();
        let (loud, soft) = (vec![0.5; 48_000], vec![-0.25; 48_000]);
        ribbon.add(&loud, &soft, 48_000);
        assert_eq!((ribbon.columns.len(), ribbon.columns[7]), (50, [0.5, 0.25]));
        assert!(ribbon.moves());
        ribbon.add(&[0.; 480], &[0.; 480], 48_000);
        assert_eq!((ribbon.columns.len(), ribbon.part), (50, 0.5));
    }
}
