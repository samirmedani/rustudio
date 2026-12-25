//! Everything a person can set, as written in `settings.json`.
//!
//! A profile holds what changes from one use to another: volumes, voice and outputs. The rest
//! (sounds, shortcuts, known devices) is common to all profiles.

use crate::guide::Calibration;
use crate::keys::Keys;
use rustudio_dsp::analysis::peak_boost_db;
use rustudio_dsp::params::OUTPUT_BANDS;
use rustudio_dsp::{Band, Flow, OutputParams, VoiceParams};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Raised when an older Rustudio could not read the file any more.
pub const VERSION: u32 = 1;

pub const MAX_PROFILES: usize = 32;
pub const MAX_PADS: usize = 64;
const MAX_HOTKEYS: usize = 96;
const MAX_PROGRAMS: usize = 1_000;

/// Family of programs moved by one fader.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    Games,
    Chat,
    Media,
    #[default]
    Other,
}

impl Group {
    pub const ALL: [Self; 4] = [Self::Games, Self::Chat, Self::Media, Self::Other];

    pub fn name(self) -> &'static str {
        match self {
            Self::Games => crate::text!("Games"),
            Self::Chat => crate::text!("Chat"),
            Self::Media => crate::text!("Media"),
            Self::Other => crate::text!("Other"),
        }
    }
}

/// Volume of a program or of a group.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fader {
    /// From 0 to 1, on the same scale as the Windows volume mixer.
    pub volume: f32,
    pub muted: bool,
    /// Output device, or the one chosen in Windows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
}

impl Default for Fader {
    fn default() -> Self {
        Self { volume: 1., muted: false, output: None }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mixer {
    pub groups: BTreeMap<Group, Fader>,
    /// From -1 (games only) to 1 (chat only).
    pub balance: f32,
    /// Programs with a volume or an output of their own, by file name in lower case.
    pub apps: BTreeMap<String, Fader>,
}

impl Mixer {
    pub fn group(&self, group: Group) -> Fader {
        self.groups.get(&group).cloned().unwrap_or_default()
    }

    pub fn app(&self, app: &str) -> Fader {
        self.apps.get(app).cloned().unwrap_or_default()
    }

    /// What the group and the balance leave of a program's own volume.
    pub fn share(&self, group: Group) -> f32 {
        let balance = match group {
            Group::Games => 1. - self.balance.max(0.),
            Group::Chat => 1. + self.balance.min(0.),
            _ => 1.,
        };
        self.group(group).volume * balance
    }

    /// Volume and mute to give to Windows for a program.
    pub fn level(&self, app: &str, group: Group) -> (f32, bool) {
        let own = self.app(app);
        ((own.volume * self.share(group)).clamp(0., 1.), own.muted || self.group(group).muted)
    }

    /// Output wanted for a program: its own, or the one of its group.
    pub fn output(&self, app: &str, group: Group) -> Option<String> {
        self.app(app).output.or_else(|| self.group(group).output)
    }

    /// Someone moved this program in the Windows mixer: keep that as its own volume. Returns
    /// false when nothing has to be stored.
    pub fn moved(&mut self, app: &str, group: Group, volume: f32) -> bool {
        let share = self.share(group);
        let own = self.app(app);
        if share <= 0.001 || (own.volume * share - volume).abs() < 0.004 {
            return false;
        }
        let volume = (volume / share).clamp(0., 1.);
        self.set_app(app, Fader { volume, ..own });
        true
    }

    /// Stores a program's fader, or forgets it once it is back to its default.
    pub fn set_app(&mut self, app: &str, fader: Fader) {
        if fader == Fader::default() {
            self.apps.remove(app);
        } else {
            self.apps.insert(app.to_owned(), fader);
        }
    }
}

/// Voice chain of one microphone.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Voice {
    /// Preset the settings come from, until a piece of the chain changes. The three sliders of the
    /// simple page keep it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// What the guided setup measured on this person's voice, in this room.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub calibration: Option<Calibration>,
    #[serde(flatten)]
    pub params: VoiceParams,
}

/// Headphone correction, copied from the library so that a backup is complete.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Correction {
    pub name: String,
    pub bands: Vec<Band>,
}

/// Sound of one output device.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Output {
    pub on: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// Up to ten bands.
    pub bands: Vec<Band>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headphones: Option<Correction>,
    /// Gain before the equalizer. `None` leaves exactly the room its boosts need.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preamp: Option<f32>,
    /// Evens out loud and quiet passages, from 0 to 100.
    pub leveling: f32,
    /// From -1 (left) to 1 (right).
    pub balance: f32,
    pub mono: bool,
}

fn slots(bands: &[Band]) -> [Band; OUTPUT_BANDS] {
    std::array::from_fn(|i| bands.get(i).copied().unwrap_or_default())
}

impl Output {
    /// Gain that keeps the boosts of the equalizer from clipping.
    pub fn automatic_preamp(&self) -> f32 {
        let all: Vec<Band> =
            self.headphones.iter().flat_map(|h| &h.bands).chain(&self.bands).map(|b| b.sanitized()).collect();
        -peak_boost_db(&all, 48_000.) as f32
    }

    pub fn params(&self) -> OutputParams {
        OutputParams {
            on: self.on,
            preamp: self.preamp.unwrap_or_else(|| self.automatic_preamp()),
            correction: self.headphones.as_ref().map(|h| slots(&h.bands)).unwrap_or_default(),
            eq: slots(&self.bands),
            leveling: self.leveling,
            balance: self.balance,
            mono: self.mono,
            ..OutputParams::default()
        }
        .sanitized()
    }
}

/// A whole desk under one name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub id: u32,
    pub name: String,
    /// Place in the palette of the interface.
    pub color: u8,
    /// Files of the programs that call this profile when they come to the front.
    pub apps: Vec<String>,
    /// Default devices this profile asks for. `None` leaves the current ones.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    pub mixer: Mixer,
    pub voices: BTreeMap<String, Voice>,
    pub outputs: BTreeMap<String, Output>,
}

impl Profile {
    /// Whether a program calls this profile, whatever folder it is in today.
    pub fn is_called_by(&self, app: &str) -> bool {
        self.apps.iter().any(|a| crate::apps::key(a) == app)
    }
}

/// Sound of the soundboard.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pad {
    pub id: u32,
    pub name: String,
    /// File name in the `sounds` folder.
    pub file: String,
    pub color: u8,
    /// Gain, in decibels.
    pub gain: f32,
    pub repeat: bool,
    /// A second press stops the sound instead of starting it again.
    pub toggle: bool,
    pub seconds: f32,
}

impl Default for Pad {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            file: String::new(),
            color: 0,
            gain: 0.,
            repeat: false,
            toggle: true,
            seconds: 0.,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sounds {
    pub pads: Vec<Pad>,
    /// Volume in the headphones, from 0 to 1.
    pub volume: f32,
    /// Sounds also go into the microphone.
    pub to_voice: bool,
    /// Volume in the microphone, from 0 to 1.
    pub voice_volume: f32,
}

impl Default for Sounds {
    fn default() -> Self {
        Self { pads: Vec::new(), volume: 0.7, to_voice: true, voice_volume: 0.6 }
    }
}

/// Listening to one's own microphone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Monitor {
    pub volume: f32,
}

impl Default for Monitor {
    fn default() -> Self {
        Self { volume: 0.8 }
    }
}

/// What a shortcut does.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    MuteVoice,
    /// The microphone is open only while the key is held.
    PushToTalk,
    /// The microphone is closed while the key is held.
    PushToMute,
    /// Step in hundredths, negative to turn down.
    GroupVolume(Group, i8),
    MuteGroup(Group),
    /// Step in hundredths, towards the chat when positive.
    Balance(i8),
    PlayPad(u32),
    StopSounds,
    Profile(u32),
    NextOutput,
    Equalizer,
    Monitor,
    Open,
}

impl Action {
    /// These last as long as the key is held.
    pub fn is_held(self) -> bool {
        matches!(self, Self::PushToTalk | Self::PushToMute)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hotkey {
    pub keys: Keys,
    pub action: Action,
}

/// A device Rustudio has already seen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Known {
    pub flow: Flow,
    pub name: String,
    pub adapter: String,
    /// The effect has been wanted on this device.
    #[serde(default)]
    pub managed: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    System,
    English,
    French,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

/// Choices about Rustudio itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    pub language: Language,
    pub theme: Theme,
    /// Look for a new version once a day. Nothing is ever installed without a click.
    pub check_updates: bool,
    /// Short message on screen when a shortcut changes something.
    pub overlay: bool,
    /// Return to the preferred device when it comes back.
    pub follow_devices: bool,
    /// The first steps have been shown.
    pub welcomed: bool,
    /// Every piece of the voice, rather than three sliders. Nothing in a file from before this choice
    /// existed: `repaired` decides then.
    #[serde(default)]
    pub expert: Option<bool>,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: Language::System,
            theme: Theme::System,
            check_updates: true,
            overlay: true,
            follow_devices: false,
            welcomed: false,
            expert: Some(false),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub general: General,
    pub profiles: Vec<Profile>,
    /// Profile in use.
    pub active: u32,
    /// Groups chosen by hand, by program.
    pub groups: BTreeMap<String, Group>,
    /// Programs Rustudio has already met. The volume Windows remembers for any other one is a
    /// choice made before Rustudio, and has to be kept.
    pub programs: BTreeSet<String>,
    /// Programs whose output Rustudio has chosen. Windows remembers it until told otherwise.
    pub routed: BTreeSet<String>,
    pub sounds: Sounds,
    pub monitor: Monitor,
    pub hotkeys: Vec<Hotkey>,
    pub devices: BTreeMap<String, Known>,
    /// Devices in order of preference, for a return to the best one available.
    pub ranking: Vec<String>,
    /// Devices meant for calls: the diagnosis does not wonder about them any more.
    pub for_calls: BTreeSet<String>,
    /// Equalizer curves and voices saved by name.
    pub curves: BTreeMap<String, Vec<Band>>,
    pub voices: BTreeMap<String, VoiceParams>,
    /// Last version whose release notes have been read.
    pub notes_read: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: VERSION,
            general: General::default(),
            profiles: vec![Profile { id: 1, ..Profile::default() }],
            active: 1,
            groups: BTreeMap::new(),
            programs: BTreeSet::new(),
            routed: BTreeSet::new(),
            sounds: Sounds::default(),
            monitor: Monitor::default(),
            hotkeys: Vec::new(),
            devices: BTreeMap::new(),
            ranking: Vec::new(),
            for_calls: BTreeSet::new(),
            curves: BTreeMap::new(),
            voices: BTreeMap::new(),
            notes_read: String::new(),
        }
    }
}

fn unit(value: f32, default: f32) -> f32 {
    if value.is_finite() { value.clamp(0., 1.) } else { default }
}

fn short(text: &mut String) {
    if let Some((end, _)) = text.char_indices().nth(120) {
        text.truncate(end);
    }
}

impl Settings {
    pub fn profile(&self) -> &Profile {
        self.profiles.iter().find(|p| p.id == self.active).unwrap_or(&self.profiles[0])
    }

    pub fn profile_mut(&mut self) -> &mut Profile {
        let at = self.profiles.iter().position(|p| p.id == self.active).unwrap_or(0);
        &mut self.profiles[at]
    }

    pub fn voice(&self, guid: &str) -> Voice {
        self.profile().voices.get(guid).cloned().unwrap_or_default()
    }

    pub fn output(&self, guid: &str) -> Output {
        self.profile().outputs.get(guid).cloned().unwrap_or_default()
    }

    /// Group of a program: the person's choice, or a guess from its file.
    pub fn group_of(&self, app: &str, path: &str) -> Group {
        self.groups.get(app).copied().unwrap_or_else(|| crate::apps::guess(path))
    }

    /// Meets a program for the first time: the volume it already has in Windows becomes its own, in
    /// every profile. Returns false for a program already known.
    pub fn meet(&mut self, app: &str, volume: f32, muted: bool) -> bool {
        if !self.programs.insert(app.to_owned()) {
            return false;
        }
        for profile in &mut self.profiles {
            if !profile.mixer.apps.contains_key(app) {
                profile.mixer.set_app(app, Fader { volume, muted, output: None });
            }
        }
        true
    }

    /// First free number for a new profile or sound.
    pub fn free_id(used: impl Iterator<Item = u32>) -> u32 {
        used.max().unwrap_or(0).wrapping_add(1).max(1)
    }

    pub fn is_managed(&self, guid: &str) -> bool {
        self.devices.get(guid).is_some_and(|d| d.managed)
    }

    /// Copies the settings of a device to its new identity. Windows gives a new one when a USB
    /// device moves to another port.
    pub fn adopt(&mut self, old: &str, new: &str) {
        if let Some(known) = self.devices.remove(old) {
            self.devices.insert(new.to_owned(), known);
        }
        for profile in &mut self.profiles {
            if let Some(voice) = profile.voices.remove(old) {
                profile.voices.insert(new.to_owned(), voice);
            }
            if let Some(output) = profile.outputs.remove(old) {
                profile.outputs.insert(new.to_owned(), output);
            }
            let faders = profile.mixer.groups.values_mut().chain(profile.mixer.apps.values_mut());
            for place in
                faders.map(|f| &mut f.output).chain([&mut profile.output, &mut profile.input]).flatten()
            {
                if place == old {
                    *place = new.to_owned();
                }
            }
        }
        if self.for_calls.remove(old) {
            self.for_calls.insert(new.to_owned());
        }
        for place in self.ranking.iter_mut().filter(|g| *g == old) {
            *place = new.to_owned();
        }
    }

    /// Repairs anything a damaged or hand-edited file may contain.
    pub fn repaired(mut self) -> Self {
        self.version = VERSION;
        self.profiles.truncate(MAX_PROFILES);
        self.profiles.retain({
            let mut seen = Vec::new();
            move |p| {
                p.id != 0 && !seen.contains(&p.id) && {
                    seen.push(p.id);
                    true
                }
            }
        });
        if self.profiles.is_empty() {
            self.profiles.push(Profile { id: 1, ..Profile::default() });
        }
        if !self.profiles.iter().any(|p| p.id == self.active) {
            self.active = self.profiles[0].id;
        }
        for profile in &mut self.profiles {
            short(&mut profile.name);
            let mixer = &mut profile.mixer;
            mixer.balance = if mixer.balance.is_finite() { mixer.balance.clamp(-1., 1.) } else { 0. };
            for fader in mixer.groups.values_mut().chain(mixer.apps.values_mut()) {
                fader.volume = unit(fader.volume, 1.);
            }
            for voice in profile.voices.values_mut() {
                voice.params = voice.params.sanitized();
            }
            for output in profile.outputs.values_mut() {
                output.bands.truncate(OUTPUT_BANDS);
                output.bands.iter_mut().for_each(|b| *b = b.sanitized());
                output.leveling = unit(output.leveling / 100., 0.) * 100.;
                output.balance = if output.balance.is_finite() { output.balance.clamp(-1., 1.) } else { 0. };
                output.preamp = output.preamp.filter(|p| p.is_finite()).map(|p| p.clamp(-30., 24.));
            }
        }
        self.sounds.pads.truncate(MAX_PADS);
        for pad in &mut self.sounds.pads {
            short(&mut pad.name);
            pad.gain = if pad.gain.is_finite() { pad.gain.clamp(-40., 12.) } else { 0. };
        }
        // A sound only ever lives in its folder.
        self.sounds.pads.retain(|p| crate::archive::is_plain(&p.file) && p.id != 0);
        self.sounds.volume = unit(self.sounds.volume, 0.7);
        self.sounds.voice_volume = unit(self.sounds.voice_volume, 0.6);
        self.monitor.volume = unit(self.monitor.volume, 0.8);
        self.hotkeys.truncate(MAX_HOTKEYS);
        // Somebody who has already set a voice keeps the page they know.
        let has_a_voice = self.profiles.iter().any(|p| !p.voices.is_empty());
        self.general.expert.get_or_insert(has_a_voice);
        for names in [&mut self.programs, &mut self.routed, &mut self.for_calls] {
            while names.len() > MAX_PROGRAMS {
                names.pop_first();
            }
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustudio_dsp::Shape;

    #[test]
    fn a_new_installation_changes_nothing_to_the_sound() {
        let s = Settings::default();
        assert_eq!(s.profile().mixer.level("discord.exe", Group::Chat), (1., false));
        assert!(!s.voice("{x}").params.on && !s.output("{x}").params().on);
        assert_eq!(s.clone().repaired(), s);
    }

    #[test]
    fn those_who_had_set_their_voice_keep_every_piece_of_it() {
        let read = |text: &str| serde_json::from_str::<Settings>(text).unwrap().repaired().general.expert;
        let voice = r#""profiles":[{"id":1,"voices":{"{x}":{"preset":"clear"}}}]"#;
        assert_eq!(read(&format!(r#"{{"general":{{}},{voice}}}"#)), Some(true));
        assert_eq!(read(r#"{"general":{}}"#), Some(false));
        assert_eq!(read(&format!(r#"{{"general":{{"expert":false}},{voice}}}"#)), Some(false));
        assert_eq!(Settings::default().general.expert, Some(false));
    }

    #[test]
    fn group_app_and_balance_multiply() {
        let mut m = Mixer::default();
        m.groups.insert(Group::Games, Fader { volume: 0.5, ..Fader::default() });
        m.set_app("game.exe", Fader { volume: 0.8, ..Fader::default() });
        assert_eq!(m.level("game.exe", Group::Games), (0.4, false));
        m.balance = 0.5;
        assert_eq!(m.level("game.exe", Group::Games), (0.2, false));
        assert_eq!(m.level("discord.exe", Group::Chat), (1., false));
        m.balance = -1.;
        assert_eq!(m.level("discord.exe", Group::Chat), (0., false));
        assert_eq!(m.level("spotify.exe", Group::Media), (1., false));
    }

    #[test]
    fn a_move_in_the_windows_mixer_becomes_the_volume_of_the_program() {
        let mut m = Mixer::default();
        m.groups.insert(Group::Media, Fader { volume: 0.5, ..Fader::default() });
        assert!(!m.moved("spotify.exe", Group::Media, 0.5), "our own value is not a change");
        assert!(m.moved("spotify.exe", Group::Media, 0.25));
        assert_eq!(m.level("spotify.exe", Group::Media).0, 0.25);
        assert!(m.moved("spotify.exe", Group::Media, 0.5));
        assert!(m.apps.is_empty(), "back to the default: nothing to remember");
        m.balance = -1.;
        assert!(!m.moved("discord.exe", Group::Chat, 0.3), "a closed group says nothing about the program");
    }

    #[test]
    fn the_volume_a_program_had_before_rustudio_is_kept() {
        let mut s = Settings::default();
        s.profiles.push(Profile { id: 2, ..Profile::default() });
        s.profile_mut().mixer.groups.insert(Group::Media, Fader { volume: 0.5, ..Fader::default() });
        assert!(s.meet("spotify.exe", 0.4, false));
        assert_eq!(s.profile().mixer.level("spotify.exe", Group::Media), (0.2, false));
        assert_eq!(s.profiles[1].mixer.level("spotify.exe", Group::Media), (0.4, false));
        assert!(!s.meet("spotify.exe", 1., true));
        assert_eq!(s.profile().mixer.app("spotify.exe").volume, 0.4);
    }

    #[test]
    fn a_boost_leaves_the_room_it_needs() {
        let mut o = Output { on: true, ..Output::default() };
        assert_eq!(o.params().preamp, 0.);
        o.bands.push(Band::new(Shape::Bell, 1_000., 6., 1.));
        assert!((o.params().preamp + 6.).abs() < 0.05, "{}", o.params().preamp);
        o.headphones =
            Some(Correction { name: "X".into(), bands: vec![Band::new(Shape::Bell, 1_000., -6., 1.)] });
        assert!(o.params().preamp.abs() < 0.05);
        o.preamp = Some(-3.);
        assert_eq!(o.params().preamp, -3.);
    }

    #[test]
    fn a_device_keeps_its_settings_on_another_port() {
        let mut s = Settings::default();
        let known = Known { flow: Flow::Input, name: "Mic".into(), adapter: "USB".into(), managed: true };
        s.devices.insert("{old}".into(), known);
        s.ranking.push("{old}".into());
        let p = s.profile_mut();
        p.voices.insert("{old}".into(), Voice { preset: Some("clear".into()), ..Voice::default() });
        p.input = Some("{old}".into());
        s.adopt("{old}", "{new}");
        assert!(s.is_managed("{new}") && !s.is_managed("{old}"));
        assert_eq!(s.voice("{new}").preset.as_deref(), Some("clear"));
        assert_eq!((s.profile().input.as_deref(), s.ranking[0].as_str()), (Some("{new}"), "{new}"));
    }

    #[test]
    fn a_damaged_file_gives_usable_settings() {
        let text = r#"{"version":9,"active":44,"unknown":1,
            "profiles":[{"id":2,"name":"A","mixer":{"balance":7,"groups":{"games":{"volume":-3}}},
                "outputs":{"{x}":{"on":true,"bands":[{"on":true,"shape":"Bell","hz":1,"db":99,"q":0}],"leveling":900}}},
                {"id":2,"name":"twin"},{"id":0}],
            "sounds":{"pads":[{"id":1,"file":"..\\evil.wav"},{"id":2,"file":"ok.wav","gain":1e9}]}}"#;
        let s = serde_json::from_str::<Settings>(text).unwrap().repaired();
        assert_eq!((s.profiles.len(), s.active), (1, 2));
        assert_eq!(s.profile().mixer.level("x", Group::Games), (0., false));
        assert_eq!(s.profile().mixer.balance, 1.);
        let band = s.profile().outputs["{x}"].bands[0];
        assert_eq!((band.hz, band.db), (20., 24.));
        assert_eq!(s.profile().outputs["{x}"].leveling, 100.);
        assert_eq!(s.sounds.pads.len(), 1);
        assert_eq!(s.sounds.pads[0].gain, 12.);
    }

    #[test]
    fn everything_survives_a_round_trip() {
        let mut s = Settings::default();
        s.hotkeys.push(Hotkey {
            keys: "Ctrl+Alt+F13".parse().unwrap(),
            action: Action::GroupVolume(Group::Media, -5),
        });
        s.hotkeys.push(Hotkey { keys: "F5".parse().unwrap(), action: Action::MuteVoice });
        s.profile_mut()
            .voices
            .insert("{m}".into(), Voice { preset: Some("clear".into()), ..Voice::default() });
        s.curves.insert("Mine".into(), vec![Band::new(Shape::LowShelf, 90., 4., 0.7)]);
        let text = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), s);
    }
}
