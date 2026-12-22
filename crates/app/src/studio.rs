//! What the window knows: the settings, the state of the computer, and its connection to the agent.
//!
//! A change is applied here at once, then sent. The agent answers with its own settings, which are
//! the truth once they take the last request into account.

use futures::StreamExt;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui::{App, AppContext as _, Context, Entity, EventEmitter, Global};
use rustudio_core::protocol::{
    AGENT, Change, Device, Effect, Event, MAX_LINE, Notice, Numbered, Order, Request, Update, VERSION, World,
    agent_pipe, is_dark,
};
use rustudio_core::release::Release;
use rustudio_core::settings::{Output, Voice};
use rustudio_core::{Settings, text};
use rustudio_system::pipe::Pipe;
use rustudio_system::{process, user};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::{live, theme};

/// Where the connection to the agent stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// The agent is starting, or starting again.
    Waiting,
    Ready,
    /// It comes from another version of Rustudio.
    Stranger,
}

pub struct Studio {
    pub settings: Settings,
    pub world: World,
    pub link: Link,
    /// Folder of the person: the sounds of the soundboard are in it.
    pub folder: PathBuf,
    /// When the state of the computer was received.
    pub seen: Instant,
    /// Last version offered: while it is on its way, the agent only tells how far it is.
    pub offer: Option<Release>,
    pipe: Option<Arc<Pipe>>,
    /// Number of the last request sent.
    n: u64,
    /// Last volume given to a device here. For a moment, what the agent says of it is older.
    turned: Option<(Instant, Order)>,
    system_dark: bool,
}

/// What the window has to do beyond drawing itself again.
pub enum Signal {
    /// The agent has said everything: the page can be shown.
    Ready,
    /// Someone started the program again.
    Show,
    /// The update that is ready is about to close the window.
    Leaving,
    Notice(Notice),
    /// Other letters or other colours.
    Restyle,
}

impl EventEmitter<Signal> for Studio {}

struct Shared(Entity<Studio>);

impl Global for Shared {}

pub fn studio(cx: &App) -> &Studio {
    cx.global::<Shared>().0.read(cx)
}

pub fn entity(cx: &App) -> Entity<Studio> {
    cx.global::<Shared>().0.clone()
}

pub fn change(change: Change, cx: &mut App) {
    entity(cx).update(cx, |studio, cx| studio.change(change, cx));
}

pub fn order(order: Order, cx: &mut App) {
    entity(cx).update(cx, |studio, cx| {
        if turn(&order, &mut studio.world) {
            studio.turned = Some((Instant::now(), order.clone()));
            cx.notify();
        }
        studio.send(Request::Do(order));
    });
}

/// Changes something in the sound of an output.
pub fn edit_output(guid: &str, cx: &mut App, edit: impl FnOnce(&mut Output)) {
    let mut output = studio(cx).settings.output(guid);
    edit(&mut output);
    change(Change::Output { guid: guid.to_owned(), output: Box::new(output) }, cx);
}

/// Changes something in the voice of a microphone.
pub fn edit_voice(guid: &str, cx: &mut App, edit: impl FnOnce(&mut Voice)) {
    let mut voice = studio(cx).settings.voice(guid);
    edit(&mut voice);
    change(Change::Voice { guid: guid.to_owned(), voice: Box::new(voice) }, cx);
}

/// Turns the sound of an output on or off. The effect is installed the first time.
pub fn switch_output(guid: &str, on: bool, cx: &mut App) {
    install(guid, on, cx);
    edit_output(guid, cx, |output| output.on = on);
}

/// The same for a microphone.
pub fn switch_voice(guid: &str, on: bool, cx: &mut App) {
    install(guid, on, cx);
    edit_voice(guid, cx, |voice| voice.params.on = on);
}

/// Asks for the effect when it is needed and not there. Switched off, it stays, and does nothing.
fn install(guid: &str, on: bool, cx: &mut App) {
    if on && !studio(cx).has_effect(guid) {
        order(Order::Manage { guid: guid.to_owned(), on: true }, cx);
    }
}

/// Shows the volume of a device at once: the answer of Windows takes a few pictures.
fn turn(order: &Order, world: &mut World) -> bool {
    let (Order::DeviceVolume { guid, .. } | Order::DeviceMuted { guid, .. }) = order else { return false };
    if let Some(device) = world.devices.iter_mut().find(|d| d.guid == *guid) {
        match order {
            Order::DeviceVolume { volume, .. } => device.volume = *volume,
            Order::DeviceMuted { muted, .. } => device.muted = *muted,
            _ => {}
        }
    }
    true
}

/// Levels are wanted for the next two seconds.
pub fn watch(cx: &mut App) {
    entity(cx).update(cx, |studio, _| studio.send(Request::Watch));
}

enum News {
    Open(Arc<Pipe>),
    Event(Event),
    Lost,
}

/// Prepares the shared state. `connect` is false for pictures of the pages.
pub fn start(settings: Settings, world: World, connect: bool, folder: PathBuf, cx: &mut App) {
    let link = if connect { Link::Waiting } else { Link::Ready };
    let studio = cx.new(|cx: &mut Context<Studio>| {
        if connect {
            let (out, mut news) = unbounded();
            std::thread::spawn(move || talk(&out));
            cx.spawn(async move |this, cx| {
                while let Some(news) = news.next().await {
                    if this.update(cx, |studio, cx| studio.receive(news, cx)).is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
        Studio {
            settings,
            world,
            link,
            folder,
            seen: Instant::now(),
            offer: None,
            pipe: None,
            n: 0,
            turned: None,
            system_dark: user::is_dark(),
        }
    });
    studio.read(cx).style(cx).apply(cx);
    cx.set_global(Shared(studio));
}

/// Keeps the connection alive, and starts the agent when nobody answers.
fn talk(out: &UnboundedSender<News>) {
    let name = agent_pipe(process::session(std::process::id()));
    let mut started: Option<Instant> = None;
    while !out.is_closed() {
        let Ok(pipe) = Pipe::connect(&name, Duration::from_millis(400)) else {
            if started.is_none_or(|t| t.elapsed() > Duration::from_secs(8)) {
                started = Some(Instant::now());
                start_agent();
            }
            continue;
        };
        let pipe = Arc::new(pipe);
        let hello = Numbered { n: 0, request: Request::Hello { version: VERSION } };
        if !send(&pipe, &hello) || out.unbounded_send(News::Open(pipe.clone())).is_err() {
            continue;
        }
        for line in pipe.lines(MAX_LINE) {
            // An event that this version does not know changes nothing.
            if let Ok(event) = serde_json::from_str(&line)
                && out.unbounded_send(News::Event(event)).is_err()
            {
                return;
            }
        }
        let _ = out.unbounded_send(News::Lost);
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn send(pipe: &Pipe, request: &Numbered) -> bool {
    serde_json::to_string(request).is_ok_and(|line| pipe.send(&line).is_ok())
}

/// A file that lives next to this program.
pub fn beside(name: &str) -> PathBuf {
    std::env::current_exe().unwrap_or_default().with_file_name(name)
}

/// The agent lives next to the window, and outlives it.
pub fn start_agent() {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x8;
    let _ = std::process::Command::new(beside(AGENT)).creation_flags(DETACHED_PROCESS).spawn();
}

/// Language and colours in use.
#[derive(PartialEq, Eq)]
struct Style {
    language: rustudio_core::settings::Language,
    dark: bool,
}

impl Style {
    fn apply(&self, cx: &mut App) {
        text::choose(self.language, &user::language());
        theme::set_dark(self.dark, cx);
    }
}

impl Studio {
    /// The effect of a device is there, or will be in a moment.
    pub fn has_effect(&self, guid: &str) -> bool {
        let coming = |d: &Device| d.guid == guid && d.effect == Effect::Busy;
        self.settings.is_managed(guid) || self.world.devices.iter().any(coming)
    }

    fn style(&self, _: &App) -> Style {
        let general = &self.settings.general;
        Style { language: general.language, dark: is_dark(general.theme, self.system_dark) }
    }

    fn receive(&mut self, news: News, cx: &mut Context<Self>) {
        match news {
            News::Open(pipe) => (self.pipe, self.n) = (Some(pipe), 0),
            News::Lost => (self.pipe, self.link) = (None, Link::Waiting),
            // Its settings, then the state of the computer, come right after this.
            News::Event(Event::Hello { version: VERSION }) => {}
            News::Event(Event::Hello { .. }) => self.link = Link::Stranger,
            // Older than the last change made here: a newer answer is on its way.
            News::Event(Event::Settings { after, .. }) if after < self.n => return,
            News::Event(Event::Settings { settings, .. }) => self.adopt(*settings, cx),
            News::Event(Event::World(world)) => self.look(*world, cx),
            News::Event(Event::Levels(levels)) => return live::receive(levels, cx),
            News::Event(Event::Notice(notice)) => cx.emit(Signal::Notice(notice)),
            News::Event(Event::Show) => cx.emit(Signal::Show),
        }
        cx.notify();
    }

    fn look(&mut self, mut world: World, cx: &mut Context<Self>) {
        if let Some((time, order)) = &self.turned
            && time.elapsed() < Duration::from_millis(400)
        {
            turn(order, &mut world);
        }
        let effects = |w: &World| -> Vec<_> {
            w.devices.iter().map(|d| (d.guid.clone(), d.effect == Effect::Ready)).collect()
        };
        if effects(&world) != effects(&self.world) {
            live::forget_effects(cx);
        }
        if let Update::Available(release) = &world.update {
            self.offer = Some((**release).clone());
        }
        if world.update == Update::Installing && self.world.update != Update::Installing {
            cx.emit(Signal::Leaving);
        }
        (self.world, self.seen) = (world, Instant::now());
        if self.link == Link::Waiting {
            self.link = Link::Ready;
            cx.emit(Signal::Ready);
        }
    }

    fn adopt(&mut self, settings: Settings, cx: &mut Context<Self>) {
        let before = self.style(cx);
        self.settings = settings;
        self.restyle(&before, cx);
    }

    fn restyle(&self, before: &Style, cx: &mut Context<Self>) {
        let now = self.style(cx);
        if now != *before {
            now.apply(cx);
            cx.emit(Signal::Restyle);
        }
    }

    /// Windows went from light to dark, or back.
    pub fn follow_windows(&mut self, cx: &mut Context<Self>) {
        let before = self.style(cx);
        self.system_dark = user::is_dark();
        self.restyle(&before, cx);
    }

    fn send(&mut self, request: Request) {
        if let Some(pipe) = &self.pipe {
            self.n += 1;
            send(pipe, &Numbered { n: self.n, request });
        }
    }

    pub fn change(&mut self, change: Change, cx: &mut Context<Self>) {
        let before = self.style(cx);
        change.clone().apply(&mut self.settings);
        self.send(Request::Change(change));
        self.restyle(&before, cx);
        cx.notify();
    }
}
