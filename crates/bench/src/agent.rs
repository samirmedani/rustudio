//! Talks to the running agent, like a window would.

use rustudio_core::Settings;
use rustudio_core::protocol::{
    Change, Event, MAX_LINE, Notice, Numbered, Order, Request, VERSION, World, agent_pipe,
};
use rustudio_system::pipe::Pipe;
use std::io;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// A connection to the agent, and what it said last.
pub struct Studio {
    pipe: Arc<Pipe>,
    events: Receiver<(Instant, Event)>,
    n: u64,
    /// Last request the settings take into account.
    after: u64,
    pub settings: Settings,
    pub world: World,
    pub levels: Vec<(String, f32)>,
    pub notices: Vec<Notice>,
}

impl Studio {
    pub fn connect(session: u32, limit: Duration) -> io::Result<Self> {
        let pipe = Arc::new(Pipe::connect(&agent_pipe(session), limit)?);
        let (out, events) = channel();
        std::thread::spawn({
            let pipe = pipe.clone();
            move || {
                for line in pipe.lines(MAX_LINE) {
                    let event = serde_json::from_str(&line).expect("an event");
                    if out.send((Instant::now(), event)).is_err() {
                        break;
                    }
                }
            }
        });
        let mut studio = Self {
            pipe,
            events,
            n: 0,
            after: 0,
            settings: Settings::default(),
            world: World::default(),
            levels: Vec::new(),
            notices: Vec::new(),
        };
        studio.send(Request::Hello { version: VERSION });
        studio.until(2_000, |s| !s.world.devices.is_empty()).map_err(io::Error::other)?;
        Ok(studio)
    }

    pub fn send(&mut self, request: Request) {
        self.n += 1;
        let line = serde_json::to_string(&Numbered { n: self.n, request }).expect("a message");
        self.pipe.send(&line).expect("the agent has gone");
    }

    /// Changes the settings, and waits for the agent to say it has.
    pub fn change(&mut self, change: Change) {
        self.send(Request::Change(change));
        let n = self.n;
        self.until(2_000, |s| s.after >= n).expect("the settings do not come back");
    }

    pub fn order(&mut self, order: Order) {
        self.send(Request::Do(order));
    }

    /// Next event, already taken into account here.
    pub fn next(&mut self, limit: Duration) -> Option<(Instant, Event)> {
        let (time, event) = self.events.recv_timeout(limit).ok()?;
        match &event {
            Event::Settings { after, settings } => {
                (self.after, self.settings) = (*after, (**settings).clone());
            }
            Event::World(world) => self.world = (**world).clone(),
            Event::Levels(levels) => self.levels.clone_from(levels),
            Event::Notice(notice) => self.notices.push(notice.clone()),
            Event::Hello { .. } | Event::Show => {}
        }
        Some((time, event))
    }

    /// Waits until the agent has said something. Returns the time it took.
    pub fn until(&mut self, ms: u64, is: impl Fn(&Self) -> bool) -> Result<Duration, String> {
        let start = Instant::now();
        while !is(self) {
            let left = Duration::from_millis(ms).saturating_sub(start.elapsed());
            if left.is_zero() {
                return Err(format!("nothing after {ms} ms"));
            }
            self.next(left);
        }
        Ok(start.elapsed())
    }

    /// Takes note of what the agent says for a while.
    pub fn pause(&mut self, ms: u64) {
        let _ = self.until(ms, |_| false);
    }
}

impl Drop for Studio {
    fn drop(&mut self) {
        self.pipe.close();
    }
}

/// Shows what the agent answers to requests written in JSON.
pub fn ask(session: u32, seconds: f64, requests: &[String]) {
    let mut studio = Studio::connect(session, Duration::from_secs(2)).expect("the agent does not answer");
    let start = Instant::now();
    if requests.is_empty() {
        println!("{}", serde_json::to_string_pretty(&studio.settings).expect("text"));
        println!("{}", serde_json::to_string_pretty(&studio.world).expect("text"));
    }
    for text in requests {
        studio.send(serde_json::from_str(text).unwrap_or_else(|e| panic!("{text}: {e}")));
    }
    let end = start + Duration::from_secs_f64(seconds);
    while let Some((time, event)) = studio.next(end.saturating_duration_since(Instant::now())) {
        println!("{} {}", (time - start).as_millis(), serde_json::to_string(&event).expect("text"));
    }
}
