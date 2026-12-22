//! Outputs and microphones: which ones are there, their volume, and the settings of the audio
//! effect on those Rustudio takes care of.

use rustudio_audio::device::{Form, Volume};
use rustudio_audio::policy::Policy;
use rustudio_audio::{Device, Flow, GUID, Level, Role};
use rustudio_core::protocol::{self, Attached, Effect, Failure};
use rustudio_core::settings::Known;
use rustudio_core::{Settings, devices};
use rustudio_dsp::VoiceParams;
use rustudio_dsp::params::{WORDS, Wire, Words};
use rustudio_link::Link;
use rustudio_system::sound;
use std::collections::HashMap;
use std::sync::Arc;

struct Entry {
    device: Device,
    volume: Option<Volume>,
    level: Level,
    lopsided: bool,
    link: Option<Link>,
    /// Settings last given to the effect.
    sent: Option<[u32; WORDS]>,
    equalizer_apo: bool,
}

impl Entry {
    fn give(&mut self, settings: &impl Wire) {
        let words = Words::of(settings).into_array();
        if let Some(link) = &self.link
            && self.sent != Some(words)
        {
            link.publish(settings);
            self.sent = Some(words);
        }
    }
}

pub struct Devices {
    pub windows: rustudio_audio::Devices,
    policy: Option<Policy>,
    source: GUID,
    notify: Arc<dyn Fn() + Send + Sync>,
    list: Vec<Entry>,
    /// What the service said about each device last.
    effects: HashMap<String, Effect>,
    /// Microphones closed by push-to-talk with the mute of Windows, for lack of the effect.
    closed: Vec<String>,
}

impl Devices {
    pub fn new(source: GUID, notify: impl Fn() + Send + Sync + 'static) -> rustudio_audio::Result<Self> {
        Ok(Self {
            windows: rustudio_audio::Devices::new()?,
            policy: Policy::new().inspect_err(|e| rustudio_system::log!("default device: {e}")).ok(),
            source,
            notify: Arc::new(notify),
            list: Vec::new(),
            effects: HashMap::new(),
            closed: Vec::new(),
        })
    }

    /// Looks at the devices again. A device that stays keeps everything it has.
    pub fn refresh(&mut self) {
        let mut before = std::mem::take(&mut self.list);
        for flow in devices::FLOWS {
            let found = match self.windows.list(flow) {
                Ok(found) => found,
                Err(e) => {
                    rustudio_system::log!("devices: {e}");
                    continue;
                }
            };
            for device in found {
                let known = before.iter().position(|e| e.device.id == device.id);
                let entry = match known.map(|at| before.swap_remove(at)) {
                    Some(entry) => Entry { device, ..entry },
                    None => {
                        let notify = self.notify.clone();
                        Entry {
                            volume: self.windows.volume(&device.id, self.source, move || notify()).ok(),
                            level: Level { volume: 1., muted: false },
                            lopsided: false,
                            link: None,
                            sent: None,
                            equalizer_apo: sound::has_equalizer_apo(&device.guid),
                            device,
                        }
                    }
                };
                self.list.push(entry);
            }
        }
        self.refresh_levels();
    }

    pub fn refresh_levels(&mut self) {
        for entry in &mut self.list {
            if let Some(volume) = &entry.volume
                && let Ok(level) = volume.level()
            {
                (entry.level, entry.lopsided) = (level, volume.is_lopsided());
            }
        }
    }

    /// The audio service of Windows has started again: nothing answers any more, without a word.
    /// Everything then has to be opened again.
    pub fn are_stale(&mut self) -> bool {
        let stale = self.list.iter().any(|e| e.volume.as_ref().is_some_and(|v| v.level().is_err()));
        if stale {
            self.list.clear();
        }
        stale
    }

    pub fn of(&self, flow: Flow) -> impl Iterator<Item = &Device> {
        self.list.iter().map(|e| &e.device).filter(move |d| d.flow == flow)
    }

    pub fn outputs(&self) -> Vec<Device> {
        self.of(Flow::Output).cloned().collect()
    }

    /// Default device, or nothing when there is none.
    pub fn default(&self, flow: Flow) -> Option<&Device> {
        self.of(flow).find(|d| d.default)
    }

    pub fn find(&self, guid: &str) -> Option<&Device> {
        self.entry(guid).map(|e| &e.device)
    }

    fn entry(&self, guid: &str) -> Option<&Entry> {
        self.list.iter().find(|e| e.device.guid == guid)
    }

    fn entry_mut(&mut self, guid: &str) -> Option<&mut Entry> {
        self.list.iter_mut().find(|e| e.device.guid == guid)
    }

    /// Everything connected, for the list of known devices.
    pub fn known(&self) -> Vec<(String, Known)> {
        let one = |d: &Device| Known {
            flow: d.flow,
            name: d.name.clone(),
            adapter: d.adapter.clone(),
            managed: false,
        };
        self.list.iter().map(|e| (e.device.guid.clone(), one(&e.device))).collect()
    }

    pub fn set_volume(&mut self, guid: &str, volume: f32) {
        self.change(guid, |v| v.set_volume(volume));
    }

    pub fn set_muted(&mut self, guid: &str, muted: bool) {
        self.change(guid, |v| v.set_muted(muted));
    }

    pub fn center(&mut self, guid: &str) {
        self.change(guid, Volume::center);
    }

    fn change(&mut self, guid: &str, work: impl FnOnce(&Volume) -> rustudio_audio::Result<()>) {
        let Some(entry) = self.entry_mut(guid) else { return };
        let Some(volume) = &entry.volume else { return };
        if let Err(e) = work(volume) {
            rustudio_system::log!("volume of {guid}: {e}");
        }
        if let Ok(level) = volume.level() {
            (entry.level, entry.lopsided) = (level, volume.is_lopsided());
        }
    }

    pub fn is_muted(&self, guid: &str) -> bool {
        self.entry(guid).is_some_and(|e| e.level.muted)
    }

    /// Makes a device the default one.
    pub fn choose(&self, guid: &str, calls_only: bool) -> Result<(), Failure> {
        let device = self.find(guid).ok_or(Failure::Unplugged)?;
        let policy = self.policy.as_ref().ok_or_else(|| Failure::Other(String::new()))?;
        let roles: &[Role] = if calls_only { &[Role::Calls] } else { &[Role::Main, Role::Calls] };
        let done = roles.iter().try_for_each(|role| policy.set_default(&device.id, *role));
        done.map_err(|e| Failure::Other(e.message()))
    }

    /// Microphones people hear: the default one, and the one for calls when it differs.
    pub fn microphones(&self) -> Vec<String> {
        let used = self.of(Flow::Input).filter(|d| d.default || d.default_calls);
        used.map(|d| d.guid.clone()).collect()
    }

    /// Gives its settings to the effect of every device. `closed` keeps the microphones silent for
    /// as long as push-to-talk asks for it.
    pub fn publish(&mut self, settings: &Settings, closed: bool) {
        let microphones = self.microphones();
        for entry in &mut self.list {
            let guid = &entry.device.guid.clone();
            if !settings.is_managed(guid) {
                entry.link = None;
                continue;
            }
            if entry.link.is_none() {
                entry.link = rustudio_link::path_of(&rustudio_link::folder(), guid)
                    .and_then(|path| Link::open(&path).ok())
                    .filter(|link| link.flow() == Some(entry.device.flow));
                entry.sent = None;
            }
            match entry.device.flow {
                Flow::Output => entry.give(&settings.output(guid).params()),
                Flow::Input => {
                    // Some drivers accept the mute of Windows and do nothing with it.
                    let muted = entry.level.muted || closed && microphones.contains(guid);
                    entry.give(&VoiceParams { muted, ..settings.voice(guid).params });
                }
            }
        }
        self.close(&microphones, closed);
    }

    /// Somebody else may have changed the settings of the effects: give them all again.
    pub fn renew(&mut self) {
        for entry in &mut self.list {
            entry.sent = None;
        }
    }

    /// Push-to-talk for the microphones without the effect: the mute of Windows does the work.
    fn close(&mut self, microphones: &[String], closed: bool) {
        for guid in std::mem::take(&mut self.closed) {
            if closed && microphones.contains(&guid) {
                self.closed.push(guid);
            } else {
                self.set_muted(&guid, false);
            }
        }
        for guid in microphones.iter().filter(|_| closed) {
            let plain = self.entry(guid).is_some_and(|e| e.link.is_none() && !e.level.muted);
            if plain && !self.closed.contains(guid) {
                self.set_muted(guid, true);
                self.closed.push(guid.clone());
            }
        }
    }

    /// Microphones with the effect, where the sounds of the soundboard can go.
    pub fn voices(&self) -> Vec<String> {
        let linked = self.list.iter().filter(|e| e.device.flow == Flow::Input && e.link.is_some());
        linked.map(|e| e.device.guid.clone()).collect()
    }

    /// The service has installed or removed the effect somewhere: its files may be new.
    pub fn attached(&mut self, all: &[Attached]) {
        self.effects = all
            .iter()
            .map(|a| (a.guid.clone(), if a.present { Effect::Ready } else { Effect::Broken }))
            .collect();
        for entry in &mut self.list {
            entry.link = None;
        }
    }

    pub fn set_effect(&mut self, guid: &str, effect: Effect) {
        self.effects.insert(guid.to_owned(), effect);
    }

    pub fn describe(&self) -> Vec<protocol::Device> {
        let one = |e: &Entry| {
            let d = &e.device;
            let (name, detail) = devices::title(&d.name, &d.adapter);
            protocol::Device {
                guid: d.guid.clone(),
                output: d.flow == Flow::Output,
                name,
                detail,
                form: form(d.form),
                bluetooth: d.bluetooth,
                virtual_cable: d.virtual_cable,
                default: d.default,
                default_calls: d.default_calls,
                volume: e.level.volume,
                muted: e.level.muted && !self.closed.contains(&d.guid),
                lopsided: e.lopsided,
                effect: self.effects.get(&d.guid).cloned().unwrap_or_default(),
                equalizer_apo: e.equalizer_apo,
            }
        };
        self.list.iter().map(one).collect()
    }
}

fn form(form: Form) -> protocol::Form {
    use protocol::Form as F;
    match form {
        Form::Speakers => F::Speakers,
        Form::Headphones => F::Headphones,
        Form::Headset => F::Headset,
        Form::Microphone => F::Microphone,
        Form::Digital => F::Digital,
        Form::Screen => F::Screen,
        Form::Line => F::Line,
        Form::Other => F::Other,
    }
}
