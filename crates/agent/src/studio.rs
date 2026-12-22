//! The state of the studio, and everything that keeps Windows in line with it.
//!
//! One thread owns the state. It sleeps until a message arrives: from Windows, from a window of
//! Rustudio, from a shortcut. After any change, everything is compared with what is wanted and only
//! the differences are applied, so that no path can forget a part of it.

use crate::board::{self, Board, Mix};
use crate::clients::{Client, Talk};
use crate::desk::{self, Command, Desk, Menu};
use crate::devices::Devices;
use crate::engine::{self, Engine, Job};
use crate::keys::{self, Held};
use crate::monitor::{self, Monitor};
use crate::programs::Programs;
use crate::{backup, updates};
use rustudio_audio::{Flow, GUID};
use rustudio_core::protocol::{
    self, Change, Effect, Event, Failure, Monitoring, Notice, Numbered, Order, Playing, Request, Update,
    World,
};
use rustudio_core::settings::{Action, Hotkey};
use rustudio_core::store::{Origin, Store};
use rustudio_core::{Keys, Settings, apps, devices as decide, t, text};
use rustudio_system::{log, process, sound, user};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Signature of the changes Rustudio makes itself, so that Windows does not report them back.
const SOURCE: GUID = GUID::from_u128(0x6f0d_43b1_52c8_4d0a_9a58_1f1c_0b1e_7e01);

/// How long a device counts as new: Windows takes a moment to decide what to do with it.
const SETTLING: u64 = 3_000;

pub enum Message {
    Window(u64, Talk),
    /// Windows has something new: see [`Signals`].
    Signal,
    Desk(desk::News),
    Keys(keys::News),
    Engine(engine::News),
    Board(board::News),
    Monitor(monitor::News),
    Found(Update),
    /// The program that called a profile is over.
    Ended(u32),
    Imported(Result<Box<Settings>, Failure>),
    Exported(Result<(), Failure>),
}

/// What has changed in Windows. Callbacks come in bursts, from threads that must not wait: they only
/// leave a mark here, and the first one sends a message.
pub struct Signals {
    marks: AtomicU8,
    out: Sender<Message>,
}

const DEVICES: u8 = 1;
const LEVELS: u8 = 2;
const PROGRAMS: u8 = 4;

impl Signals {
    fn raise(&self, mark: u8) {
        if self.marks.fetch_or(mark, SeqCst) == 0 {
            let _ = self.out.send(Message::Signal);
        }
    }
}

/// Something to do later. Asking again does not put it off.
#[derive(Default)]
struct Due(Option<Instant>);

impl Due {
    fn within(&mut self, ms: u64) {
        let time = Instant::now() + Duration::from_millis(ms);
        self.0 = Some(self.0.map_or(time, |t| t.min(time)));
    }

    fn take(&mut self) -> bool {
        let due = self.0.is_some_and(|t| t <= Instant::now());
        if due {
            self.0 = None;
        }
        due
    }
}

/// A profile called by a program, until this program ends.
struct Call {
    process: u32,
    profile: u32,
    previous: u32,
}

pub struct Studio {
    pub settings: Settings,
    pub desk: Desk,
    pub devices: Devices,
    pub board: Board,
    out: Sender<Message>,
    signals: Arc<Signals>,
    programs: Programs,
    engine: Engine,
    monitor: Option<Monitor>,
    delay: f32,
    clients: HashMap<u64, Client>,
    world: World,
    menu: Menu,
    update: Update,
    playing: Vec<Playing>,
    /// Shortcuts in force, and those another program already has.
    hotkeys: Vec<Hotkey>,
    taken: Vec<Keys>,
    watch: Option<keys::Watch>,
    held: Held,
    following: bool,
    /// Another account uses the computer: its own agent is in charge.
    away: bool,
    call: Option<Call>,
    /// Program whose profile the person has refused.
    refused: Option<u32>,
    watched: HashSet<u32>,
    /// The last levels sent were those of silence.
    silent: bool,
    /// Outputs, then inputs, once Windows had settled. The default one comes first.
    settled: [Vec<String>; 2],
    /// Devices the service has already tried to repair since they arrived.
    tried: HashSet<String>,
    /// The person waits for the result of a repair.
    asked: bool,
    /// Folder of the settings, and of the sounds.
    folder: PathBuf,
    saver: Option<(Sender<Settings>, JoinHandle<()>)>,
    _notifications: Option<rustudio_audio::device::Watch>,
    // Things to do later.
    refresh: Due,
    save: Due,
    tell: Due,
    levels: Due,
    repair: Due,
    settle: Due,
    look: Due,
    check: Due,
}

impl Studio {
    pub fn new(folder: PathBuf, desk: Desk, out: Sender<Message>) -> rustudio_audio::Result<Self> {
        let store = Store::new(&folder);
        let (mut settings, origin) = store.load();
        if origin != Origin::File {
            log!("settings: {origin:?}");
        }
        if origin == Origin::New {
            settings.notes_read = env!("CARGO_PKG_VERSION").to_owned();
        }
        backup::tidy(&settings, &folder.join("sounds"));
        let signals = Arc::new(Signals { marks: AtomicU8::new(0), out: out.clone() });
        let raise = |mark: u8| {
            let signals = signals.clone();
            move || signals.raise(mark)
        };
        let devices = Devices::new(SOURCE, raise(LEVELS))?;
        let notifications = devices.windows.watch(raise(DEVICES));
        let (saves, inbox) = channel::<Settings>();
        let writer = std::thread::spawn(move || {
            for settings in inbox {
                if let Err(e) = store.save(&settings) {
                    log!("settings not saved: {e}");
                }
            }
        });
        let (a, b) = (out.clone(), out.clone());
        let mut studio = Self {
            programs: Programs::new(SOURCE, raise(PROGRAMS)),
            engine: Engine::new(move |news| drop(a.send(Message::Engine(news)))),
            board: Board::new(move |news| drop(b.send(Message::Board(news)))),
            settings,
            desk,
            devices,
            out,
            signals,
            monitor: None,
            delay: 0.,
            clients: HashMap::new(),
            world: World::default(),
            menu: Menu::default(),
            update: Update::Unknown,
            playing: Vec::new(),
            hotkeys: Vec::new(),
            taken: Vec::new(),
            watch: None,
            held: Held::default(),
            following: false,
            away: false,
            call: None,
            refused: None,
            watched: HashSet::new(),
            silent: false,
            settled: Default::default(),
            tried: HashSet::new(),
            asked: false,
            folder,
            saver: Some((saves, writer)),
            _notifications: notifications.ok(),
            refresh: Due::default(),
            save: Due::default(),
            tell: Due::default(),
            levels: Due::default(),
            repair: Due::default(),
            settle: Due::default(),
            look: Due::default(),
            check: Due::default(),
        };
        if let Some(failure) = updates::failure(&crate::folder()) {
            studio.update = Update::Failed(failure);
        }
        if origin == Origin::New {
            studio.save.within(0);
        }
        studio.choose_language();
        studio.look_at_devices();
        studio.settled = studio.connected();
        studio.look_at_programs();
        studio.apply();
        // New settings may find an effect already there: it has to appear, and to obey.
        let known = studio.settings.devices.values().any(|d| d.managed);
        if known || (origin == Origin::New && Engine::is_there()) {
            studio.engine.ask(Job::Repair);
        }
        // Once the computer has finished starting.
        studio.look.within(60_000);
        studio.check.within(60_000);
        Ok(studio)
    }

    /// Works until somebody asks to quit.
    pub fn run(mut self, inbox: &Receiver<Message>) {
        loop {
            let next = [
                &self.refresh,
                &self.save,
                &self.tell,
                &self.levels,
                &self.repair,
                &self.settle,
                &self.look,
                &self.check,
            ]
            .into_iter()
            .filter_map(|due| due.0)
            .min();
            let message = match next {
                None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(time) => inbox.recv_timeout(time.saturating_duration_since(Instant::now())),
            };
            match message {
                Ok(Message::Desk(desk::News::Do(Order::Quit))) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(Message::Window(_, Talk::Says(Numbered { request: Request::Do(Order::Quit), .. }))) => {
                    break;
                }
                Ok(message) => self.hear(message),
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.catch_up();
        }
        self.close();
    }

    fn close(mut self) {
        log!("closing");
        // Nobody would be left to open the microphone again.
        self.devices.publish(&self.settings, false);
        self.monitor = None;
        self.board.stop();
        if let Some((saves, writer)) = self.saver.take() {
            let _ = saves.send(self.settings.clone());
            drop(saves);
            let _ = writer.join();
        }
        self.desk.tell(Command::Quit);
    }

    fn hear(&mut self, message: Message) {
        match message {
            Message::Signal => self.refresh.within(25),
            Message::Window(id, Talk::Open(client)) => {
                self.clients.insert(id, client);
            }
            Message::Window(id, Talk::Gone) => {
                self.clients.remove(&id);
            }
            Message::Window(id, Talk::Says(Numbered { n, request })) => self.answer(id, n, request),
            Message::Desk(news) => self.hear_desk(news),
            Message::Keys(keys::News::Pressed(action)) => self.act(action),
            Message::Keys(keys::News::Held(held)) => {
                self.held = held;
                self.apply();
            }
            Message::Engine(news) => self.hear_engine(news),
            Message::Board(board::News::Playing(playing)) => {
                self.playing = playing;
                self.tell_world();
            }
            Message::Monitor(monitor::News::Delay(delay)) => {
                self.delay = delay;
                self.tell_world();
            }
            Message::Monitor(monitor::News::Failed(failure)) => {
                self.monitor = None;
                self.fail(failure);
            }
            Message::Board(board::News::Failed(failure))
            | Message::Imported(Err(failure))
            | Message::Exported(Err(failure)) => self.fail(failure),
            Message::Exported(Ok(())) => self.notify(&Notice::Exported),
            Message::Imported(Ok(settings)) => {
                self.settings = *settings;
                self.settings.general.welcomed = true;
                self.settings.notes_read = env!("CARGO_PKG_VERSION").to_owned();
                self.choose_language();
                self.look_at_devices();
                self.look_at_programs();
                self.changed();
                self.repair.within(0);
                self.notify(&Notice::Imported);
            }
            Message::Found(update) => {
                self.update = update;
                self.tell_world();
            }
            Message::Ended(process) => {
                self.watched.remove(&process);
                if self.refused == Some(process) {
                    self.refused = None;
                }
                if let Some(call) = self.call.take_if(|c| c.process == process)
                    && self.settings.active == call.profile
                {
                    self.use_profile(call.previous);
                }
            }
        }
    }

    /// Does what has become due.
    fn catch_up(&mut self) {
        if self.refresh.take() {
            let marks = self.signals.marks.swap(0, SeqCst);
            if marks & DEVICES != 0 {
                self.look_at_devices();
            } else if marks & LEVELS != 0 {
                self.devices.refresh_levels();
            }
            if marks & (DEVICES | PROGRAMS) != 0 {
                self.look_at_programs();
            }
            self.apply();
        }
        if self.settle.take() {
            self.settled = self.connected();
        }
        if self.repair.take() && self.settings.devices.values().any(|d| d.managed) {
            self.engine.ask(Job::Repair);
        }
        if self.levels.take() {
            self.tell_levels();
        }
        if self.tell.take() {
            self.tell_settings();
        }
        if self.save.take()
            && let Some((saves, _)) = &self.saver
        {
            let _ = saves.send(self.settings.clone());
        }
        if self.look.take() {
            self.look.within(24 * 3_600_000);
            if self.settings.general.check_updates && !self.is_updating() {
                self.look_for_update(false);
            }
        }
        if self.check.take() {
            self.check.within(60_000);
            if self.devices.are_stale() {
                log!("the audio service of Windows has started again");
                self.programs.forget();
                self.look_at_devices();
                self.look_at_programs();
                self.apply();
            }
        }
    }

    /// The settings have changed: Windows, the other windows and the file have to follow.
    pub fn changed(&mut self) {
        self.apply();
        self.save.within(400);
        self.tell.within(80);
    }

    /// Brings everything in line with the settings.
    pub fn apply(&mut self) {
        if self.away {
            return self.tell_world();
        }
        if self.programs.apply(&mut self.settings) {
            self.save.within(400);
        }
        self.devices.publish(&self.settings, self.is_closed());
        let sounds = &self.settings.sounds;
        self.board.set(Mix {
            output: self.devices.default(Flow::Output).map(|d| d.id.clone()),
            volume: sounds.volume,
            voices: if sounds.to_voice { self.devices.voices() } else { Vec::new() },
            voice_volume: sounds.voice_volume,
        });
        if let Some(monitor) = &self.monitor {
            monitor.set_volume(self.settings.monitor.volume);
        }
        if self.hotkeys != self.settings.hotkeys {
            self.hotkeys = self.settings.hotkeys.clone();
            let out = self.out.clone();
            self.watch = keys::watch(&self.hotkeys, move |news| drop(out.send(Message::Keys(news))));
            self.held = Held::default();
            let pressed = self.hotkeys.iter().copied().filter(|h| !keys::is_watched(h)).collect();
            self.desk.tell(Command::Hotkeys(pressed));
            self.devices.publish(&self.settings, self.is_closed());
        }
        let follow = self.settings.profiles.iter().any(|p| !p.apps.is_empty());
        if self.following != follow {
            self.following = follow;
            self.desk.tell(Command::Follow(follow));
        }
        self.tell_world();
    }

    fn choose_language(&self) {
        text::choose(self.settings.general.language, &user::language());
    }

    // ---- Windows of Rustudio

    fn answer(&mut self, id: u64, n: u64, request: Request) {
        if let Some(client) = self.clients.get_mut(&id) {
            client.after = n;
        }
        match request {
            Request::Hello { .. } => {
                self.refresh_facts();
                let Some(client) = self.clients.get_mut(&id) else { return };
                client.ready = true;
                client.send(&Event::Hello { version: protocol::VERSION });
                client.send(&Event::Settings { after: n, settings: Box::new(self.settings.clone()) });
                client.send(&Event::World(Box::new(self.world.clone())));
            }
            Request::Change(change) => self.change(change),
            Request::Do(order) => self.obey(id, order),
            Request::Watch => {
                if let Some(client) = self.clients.get_mut(&id) {
                    client.watching = Some(Instant::now() + Duration::from_secs(2));
                    self.levels.within(0);
                }
            }
        }
    }

    pub fn change(&mut self, change: Change) {
        let (profile, language) = (self.settings.active, self.settings.general.language);
        if let Change::RemovePad(pad) = change {
            self.board.forget(pad);
        }
        change.apply(&mut self.settings);
        if self.settings.general.language != language {
            self.choose_language();
        }
        if self.settings.active != profile {
            // Chosen by the person: the program in front has no say any more.
            if let Some(call) = self.call.take() {
                self.refused = Some(call.process);
            }
            self.use_devices_of_profile();
        }
        self.changed();
    }

    fn obey(&mut self, id: u64, order: Order) {
        match order {
            Order::Manage { guid, on } => {
                let Some(flow) = self.devices.find(&guid).map(|d| d.flow) else {
                    return self.fail(Failure::Unplugged);
                };
                self.devices.set_effect(&guid, Effect::Busy);
                self.engine.ask(if on { Job::Attach(flow, guid) } else { Job::Detach(flow, guid) });
                self.tell_world();
            }
            Order::UseDevice { guid, calls_only } => {
                if let Err(failure) = self.devices.choose(&guid, calls_only) {
                    self.fail(failure);
                }
            }
            Order::DeviceVolume { guid, volume } => {
                self.devices.set_volume(&guid, volume);
                self.tell_world();
            }
            Order::DeviceMuted { guid, muted } => {
                self.devices.set_muted(&guid, muted);
                // The effect closes too: some drivers ignore the mute of Windows.
                self.apply();
            }
            Order::Play(pad) => self.play(pad),
            Order::StopSounds => self.board.stop(),
            Order::Monitor(guid) => self.listen_to(guid),
            Order::Examine => {
                self.refresh_facts();
                self.tell_world();
            }
            Order::Center(guid) => {
                self.devices.center(&guid);
                self.tell_world();
            }
            Order::KeepVolumes => {
                if let Err(e) = sound::keep_volumes_during_calls() {
                    self.fail(e.into());
                }
                self.refresh_facts();
                self.tell_world();
            }
            Order::RestartSound => self.engine.ask(Job::RestartSound),
            Order::Repair => {
                self.asked = true;
                self.refresh_facts();
                self.tried.clear();
                self.look_at_devices();
                self.look_at_programs();
                self.apply();
                self.engine.ask(Job::Repair);
            }
            Order::LookForUpdate => self.look_for_update(true),
            Order::Update(version) => {
                if !self.is_updating() {
                    self.update = Update::Downloading(0.);
                    self.engine.ask(Job::Update(version));
                    self.tell_world();
                }
            }
            Order::Export(path) => {
                let (settings, sounds, out) = (self.settings.clone(), self.sounds(), self.out.clone());
                std::thread::spawn(move || {
                    let _ = out.send(Message::Exported(backup::export(&settings, &sounds, Path::new(&path))));
                });
            }
            Order::Import(path) => {
                let (sounds, out) = (self.sounds(), self.out.clone());
                std::thread::spawn(move || {
                    let settings = backup::import(Path::new(&path), &sounds).map(Box::new);
                    let _ = out.send(Message::Imported(settings));
                });
            }
            Order::Show => {
                for (_, client) in self.clients.iter().filter(|(other, _)| **other != id) {
                    client.send(&Event::Show);
                }
            }
            // Handled by the main loop.
            Order::Quit => {}
        }
    }

    pub fn sounds(&self) -> PathBuf {
        self.folder.join("sounds")
    }

    fn broadcast(&self, event: &Event) {
        if self.clients.values().any(|c| c.ready)
            && let Ok(line) = serde_json::to_string(event)
        {
            let line: Arc<str> = line.into();
            for client in self.clients.values().filter(|c| c.ready) {
                client.send_line(line.clone());
            }
        }
    }

    fn notify(&self, notice: &Notice) {
        self.broadcast(&Event::Notice(notice.clone()));
    }

    pub fn fail(&mut self, failure: Failure) {
        self.notify(&Notice::Failed(failure));
        self.tell_world();
    }

    fn tell_settings(&self) {
        for client in self.clients.values().filter(|c| c.ready) {
            let settings = Box::new(self.settings.clone());
            client.send(&Event::Settings { after: client.after, settings });
        }
    }

    fn tell_levels(&mut self) {
        let now = Instant::now();
        let watching = |c: &Client| c.watching.is_some_and(|t| t > now);
        if !self.clients.values().any(watching) {
            return;
        }
        let peaks = self.programs.peaks();
        let silent = peaks.iter().all(|(_, peak)| *peak < 0.001);
        // Silence is said once.
        if !(silent && self.silent) {
            let event = Event::Levels(peaks);
            for client in self.clients.values().filter(|c| watching(c)) {
                client.send(&event);
            }
        }
        self.silent = silent;
        self.levels.within(if silent { 80 } else { 33 });
    }

    /// Things that only matter when somebody looks.
    fn refresh_facts(&mut self) {
        self.world.no_engine = !Engine::is_there();
        self.world.microphone_denied = sound::microphone_denied();
        self.world.lowers_during_calls = sound::lowers_during_calls();
    }

    /// Tells the windows and the tray icon how things are, if anything is new.
    pub fn tell_world(&mut self) {
        let world = World {
            devices: self.devices.describe(),
            apps: self.programs.describe(&self.settings),
            playing: self.playing.clone(),
            monitor: self.monitor.as_ref().map(|m| Monitoring { guid: m.guid.clone(), delay: self.delay }),
            update: self.update.clone(),
            taken: self.taken.clone(),
            waiting_for_key: self.is_waiting(),
            microphone_denied: self.world.microphone_denied,
            lowers_during_calls: self.world.lowers_during_calls,
            no_engine: self.world.no_engine,
        };
        if world != self.world {
            self.world = world;
            self.broadcast(&Event::World(Box::new(self.world.clone())));
        }
        let menu = self.describe_menu();
        if menu != self.menu {
            self.menu = menu.clone();
            self.desk.tell(Command::Menu(menu));
        }
    }

    fn describe_menu(&self) -> Menu {
        let muted = self.is_muted();
        let profile = self.settings.profile();
        let mut tip = "Rustudio".to_owned();
        if self.settings.profiles.len() > 1 {
            tip = format!("{tip} \u{2013} {}", profile_name(&profile.name));
        }
        if muted {
            tip = format!("{tip}\n{}", t("Microphone muted"));
        }
        let outputs = self.world.of(Flow::Output);
        let profiles = self.settings.profiles.iter();
        Menu {
            tip,
            muted,
            outputs: outputs.map(|d| (d.name.clone(), d.guid.clone(), d.default)).collect(),
            profiles: profiles.map(|p| (profile_name(&p.name), p.id, p.id == profile.id)).collect(),
        }
    }

    // ---- Devices

    fn connected(&self) -> [Vec<String>; 2] {
        decide::FLOWS.map(|flow| self.devices.of(flow).map(|d| d.guid.clone()).collect())
    }

    fn look_at_devices(&mut self) {
        let before = self.connected();
        self.devices.refresh();
        let now = self.connected();
        let known = self.devices.known();
        let mut changed = false;
        for (old, new) in decide::moved(&self.settings, &known) {
            log!("{old} is back as {new}");
            self.settings.adopt(&old, &new);
            changed = true;
        }
        for (guid, mut device) in known {
            device.managed = self.settings.is_managed(&guid);
            if self.settings.devices.get(&guid) != Some(&device) {
                self.settings.devices.insert(guid, device);
                changed = true;
            }
        }
        if changed {
            self.save.within(400);
            self.tell.within(80);
        }
        let new = |guid: &String| !before.iter().flatten().any(|g| g == guid);
        if now.iter().flatten().any(|g| new(g) && self.settings.is_managed(g)) {
            // Windows may still be putting the device in place.
            self.repair.within(1_500);
        }
        self.tried.retain(|guid| now.iter().flatten().any(|g| g == guid));
        if before.iter().flatten().count() > 0 && before != now {
            self.settle.0 = None;
            self.settle.within(SETTLING);
        }
        if self.settings.general.follow_devices {
            self.return_to_preferred(&now);
        }
        self.follow_monitor();
    }

    fn return_to_preferred(&self, now: &[Vec<String>; 2]) {
        for (before, now) in self.settled.iter().zip(now) {
            let [before, now] =
                [before, now].map(|guids| guids.iter().map(String::as_str).collect::<Vec<&str>>());
            let change = decide::Change { before: &before, now: &now };
            if let Some(guid) = change.preferred(&self.settings.ranking) {
                log!("back to {guid}");
                let _ = self.devices.choose(&guid, false);
            }
        }
    }

    fn look_at_programs(&mut self) {
        let outputs = self.devices.outputs();
        if self.programs.refresh(&self.devices.windows, &outputs, &mut self.settings) {
            self.save.within(400);
            self.tell.within(80);
        }
    }

    // ---- Microphone

    /// Push-to-talk exists and its key is up.
    fn is_waiting(&self) -> bool {
        self.settings.hotkeys.iter().any(|h| h.action == Action::PushToTalk) && !self.held.talk
    }

    fn is_closed(&self) -> bool {
        self.is_waiting() || self.held.mute
    }

    /// People do not hear the person at all.
    pub fn is_muted(&self) -> bool {
        let microphones = self.devices.microphones();
        !microphones.is_empty() && microphones.iter().all(|guid| self.world_muted(guid))
    }

    fn world_muted(&self, guid: &str) -> bool {
        // As the window sees it: a microphone closed by push-to-talk is not muted.
        self.world.device(guid).map_or_else(|| self.devices.is_muted(guid), |d| d.muted)
    }

    pub fn listen_to(&mut self, guid: Option<String>) {
        self.monitor = None;
        self.delay = 0.;
        if let Some(guid) = guid {
            let devices = (self.devices.find(&guid), self.devices.default(Flow::Output));
            let (Some(input), Some(output)) = devices else { return self.fail(Failure::Unplugged) };
            let out = self.out.clone();
            self.monitor = Some(Monitor::start(
                guid,
                input.id.clone(),
                output.id.clone(),
                self.settings.monitor.volume,
                move |news| drop(out.send(Message::Monitor(news))),
            ));
        }
        self.tell_world();
    }

    pub fn monitored(&self) -> Option<&str> {
        self.monitor.as_ref().map(|m| m.guid.as_str())
    }

    /// The monitoring goes with its microphone, and moves with the default output.
    fn follow_monitor(&mut self) {
        let Some(monitor) = &self.monitor else { return };
        let input = self.devices.find(&monitor.guid).map(|d| d.id.clone());
        let output = self.devices.default(Flow::Output).map(|d| d.id.clone());
        if input.as_ref() != Some(&monitor.input) {
            self.listen_to(None);
        } else if output.as_ref() != Some(&monitor.output) {
            let guid = monitor.guid.clone();
            self.listen_to(Some(guid));
        }
    }

    // ---- Sounds and profiles

    pub fn play(&mut self, id: u32) {
        if let Some(pad) = self.settings.sounds.pads.iter().find(|p| p.id == id) {
            self.board.press(pad.clone(), &self.sounds());
        }
    }

    pub fn use_profile(&mut self, id: u32) {
        if self.settings.active != id && self.settings.profiles.iter().any(|p| p.id == id) {
            self.settings.active = id;
            self.use_devices_of_profile();
            self.changed();
            self.show_profile();
        }
    }

    fn use_devices_of_profile(&self) {
        let profile = self.settings.profile();
        for guid in [&profile.output, &profile.input].into_iter().flatten() {
            if self.devices.find(guid).is_some_and(|d| !d.default) {
                let _ = self.devices.choose(guid, false);
            }
        }
    }

    /// A program has come to the front: it may have a profile of its own.
    fn follow_front(&mut self, front: u32) {
        let Some(path) = process::path_of(front) else { return };
        let key = apps::key(&path.to_string_lossy());
        let Some(profile) = self.settings.profiles.iter().find(|p| p.is_called_by(&key)).map(|p| p.id) else {
            return;
        };
        if self.refused == Some(front) || self.call.as_ref().is_some_and(|c| c.process == front) {
            return;
        }
        let previous = self.call.as_ref().map_or(self.settings.active, |c| c.previous);
        self.call = Some(Call { process: front, profile, previous });
        self.use_profile(profile);
        if self.watched.insert(front) {
            let out = self.out.clone();
            std::thread::spawn(move || {
                process::wait_end(front);
                let _ = out.send(Message::Ended(front));
            });
        }
    }

    fn hear_desk(&mut self, news: desk::News) {
        match news {
            desk::News::Pressed(action) => self.act(action),
            desk::News::Taken(keys) => {
                self.taken = keys;
                self.tell_world();
            }
            desk::News::Front(process) => self.follow_front(process),
            desk::News::Resumed => {
                // Devices come back one after the other when the computer wakes up.
                log!("awake");
                self.signals.raise(DEVICES | PROGRAMS);
                self.repair.within(4_000);
                if let Some(guid) = self.monitored().map(str::to_owned) {
                    self.listen_to(Some(guid));
                }
            }
            desk::News::Away(away) => {
                log!("{}", if away { "another account is in front" } else { "this account is back" });
                self.away = away;
                if away {
                    self.listen_to(None);
                    self.board.stop();
                } else {
                    self.devices.renew();
                    self.signals.raise(DEVICES | PROGRAMS);
                }
            }
            desk::News::Theme => {}
            desk::News::Do(order) => self.obey(u64::MAX, order),
            desk::News::UseProfile(id) => self.change(Change::UseProfile(id)),
            desk::News::Open => self.open_window(),
        }
    }

    pub fn open_window(&self) {
        crate::let_window_come_forward();
        if let Some(client) = self.clients.values().find(|c| c.ready) {
            client.send(&Event::Show);
        } else if let Err(e) = std::process::Command::new(crate::folder().join(protocol::APP)).spawn() {
            log!("window: {e}");
        }
    }

    // ---- Service and updates

    fn hear_engine(&mut self, news: engine::News) {
        match news {
            engine::News::Done(job, all) => {
                self.world.no_engine = false;
                let removed = match &job {
                    Job::Detach(_, guid) => Some(guid),
                    _ => None,
                };
                let repaired = all.iter().filter(|a| a.repaired).count();
                for device in &all {
                    if let Some(known) = self.settings.devices.get_mut(&device.guid) {
                        known.managed = Some(&device.guid) != removed;
                    }
                }
                if let Some(known) = removed.and_then(|guid| self.settings.devices.get_mut(guid)) {
                    known.managed = false;
                }
                self.devices.attached(&all);
                if job == Job::Repair {
                    self.attach_missing(&all);
                    if std::mem::take(&mut self.asked) || repaired > 0 {
                        self.notify(&Notice::Repaired(repaired));
                    }
                }
                if job == Job::RestartSound {
                    // Nothing opened before answers any more.
                    self.check.within(0);
                    self.notify(&Notice::SoundRestarted);
                }
                self.changed();
            }
            engine::News::Failed(Job::Update(_), failure) => {
                self.update = Update::Failed(failure);
                self.tell_world();
            }
            engine::News::Failed(job, failure) => {
                self.world.no_engine = !Engine::is_there();
                self.asked &= job != Job::Repair;
                if let Job::Attach(_, guid) | Job::Detach(_, guid) = &job {
                    // A device that has just been unplugged will come back as it was.
                    if failure != Failure::Unplugged
                        && let (Job::Attach(..), Some(known)) = (&job, self.settings.devices.get_mut(guid))
                    {
                        known.managed = false;
                    }
                    self.devices.set_effect(guid, Effect::Failed(failure.clone()));
                    self.changed();
                }
                self.fail(failure);
            }
            engine::News::Progress(part) => {
                self.update = Update::Downloading(part);
                self.tell_world();
            }
            engine::News::Installing => {
                self.update = Update::Installing;
                self.tell_world();
            }
        }
    }

    /// Devices Rustudio has to take care of and that the service does not know: they moved to
    /// another port, or come from a backup.
    fn attach_missing(&mut self, all: &[protocol::Attached]) {
        let missing: Vec<(Flow, String)> = decide::FLOWS
            .into_iter()
            .flat_map(|flow| self.devices.of(flow))
            .filter(|d| self.settings.is_managed(&d.guid) && !all.iter().any(|a| a.guid == d.guid))
            .map(|d| (d.flow, d.guid.clone()))
            .collect();
        for (flow, guid) in missing {
            if self.tried.insert(guid.clone()) {
                self.devices.set_effect(&guid, Effect::Busy);
                self.engine.ask(Job::Attach(flow, guid));
            }
        }
    }

    fn is_updating(&self) -> bool {
        matches!(self.update, Update::Downloading(_) | Update::Installing)
    }

    fn look_for_update(&mut self, asked: bool) {
        if self.is_updating() {
            return;
        }
        if asked {
            self.update = Update::Looking;
            self.tell_world();
        }
        let out = self.out.clone();
        std::thread::spawn(move || match updates::look() {
            // Nobody asked: a missing connection is not worth a message.
            Update::Failed(_) if !asked => {}
            update => drop(out.send(Message::Found(update))),
        });
    }
}

/// The first profile has no name until the person gives it one.
pub fn profile_name(name: &str) -> String {
    if name.is_empty() { t("Everyday").to_owned() } else { name.to_owned() }
}
