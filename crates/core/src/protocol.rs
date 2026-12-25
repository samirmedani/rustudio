//! Messages between the window, the agent and the service, one JSON object per line.

use crate::release::Release;
use crate::settings::{
    Fader, General, Group, Hotkey, Monitor, Output, Pad, Profile, Settings, Sounds, Theme, Voice,
};
use crate::{Keys, t, text};
use rustudio_dsp::params::OUTPUT_BANDS;
use rustudio_dsp::{Band, Flow, VoiceParams};
use serde::{Deserialize, Serialize};

/// Raised when a message changes: programs of two versions refuse to talk to each other.
pub const VERSION: u32 = 2;

/// Longest line accepted.
pub const MAX_LINE: usize = 4 << 20;

/// Programs of an installation.
pub const APP: &str = "Rustudio.exe";
pub const AGENT: &str = "rustudio-agent.exe";
pub const ENGINE: &str = "rustudio-engine.exe";
/// Name of the agent among the programs Windows starts with the session.
pub const STARTUP: &str = "Rustudio";
/// Windows service, and the pipe it listens to.
pub const SERVICE: &str = "RustudioEngine";
pub const ENGINE_PIPE: &str = "rustudio-engine";

/// Pipe of the agent of a Windows session.
pub fn agent_pipe(session: u32) -> String {
    format!("rustudio-agent-{session}")
}

/// A change of settings. The window applies it at once, the agent does the same on its side.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    General(General),
    Voice {
        guid: String,
        voice: Box<Voice>,
    },
    Output {
        guid: String,
        output: Box<Output>,
    },
    Group {
        group: Group,
        fader: Fader,
    },
    Balance(f32),
    App {
        app: String,
        fader: Fader,
    },
    /// `None` returns to the group Rustudio guesses.
    AppGroup {
        app: String,
        group: Option<Group>,
    },
    Sounds {
        volume: f32,
        to_voice: bool,
        voice_volume: f32,
    },
    /// A sound whose file is already in the folder of the soundboard. It gets a free number.
    AddPad(Pad),
    Pad(Pad),
    RemovePad(u32),
    /// Moves a sound to another place of the grid.
    MovePad {
        id: u32,
        to: usize,
    },
    Monitor(Monitor),
    Hotkeys(Vec<Hotkey>),
    /// A copy of the current profile under a new name. It becomes the current one.
    AddProfile {
        name: String,
        color: u8,
    },
    /// Name, colour, programs and default devices. Volumes and effects stay.
    EditProfile {
        id: u32,
        name: String,
        color: u8,
        apps: Vec<String>,
        output: Option<String>,
        input: Option<String>,
    },
    RemoveProfile(u32),
    UseProfile(u32),
    Ranking(Vec<String>),
    /// This device is meant for calls, even when everything else uses another one.
    ExpectCalls(String),
    /// `None` removes it.
    SaveCurve {
        name: String,
        bands: Option<Vec<Band>>,
    },
    SaveVoice {
        name: String,
        params: Option<Box<VoiceParams>>,
    },
    /// The release notes of this version have been read.
    NotesRead(String),
}

impl Change {
    pub fn apply(self, s: &mut Settings) {
        match self {
            Self::General(general) => s.general = general,
            Self::Voice { guid, voice } => {
                s.profile_mut().voices.insert(guid, *voice);
            }
            Self::Output { guid, output } => {
                s.profile_mut().outputs.insert(guid, *output);
            }
            Self::Group { group, fader } => {
                s.profile_mut().mixer.groups.insert(group, fader);
            }
            Self::Balance(balance) => s.profile_mut().mixer.balance = balance,
            Self::App { app, fader } => s.profile_mut().mixer.set_app(&app, fader),
            Self::AppGroup { app, group: Some(group) } => {
                s.groups.insert(app, group);
            }
            Self::AppGroup { app, group: None } => {
                s.groups.remove(&app);
            }
            Self::Sounds { volume, to_voice, voice_volume } => {
                s.sounds =
                    Sounds { volume, to_voice, voice_volume, pads: std::mem::take(&mut s.sounds.pads) };
            }
            Self::AddPad(pad) => {
                let id = Settings::free_id(s.sounds.pads.iter().map(|p| p.id));
                s.sounds.pads.push(Pad { id, ..pad });
            }
            Self::Pad(pad) => match s.sounds.pads.iter_mut().find(|p| p.id == pad.id) {
                Some(old) => *old = Pad { file: std::mem::take(&mut old.file), ..pad },
                None => return,
            },
            Self::RemovePad(id) => {
                s.sounds.pads.retain(|p| p.id != id);
                s.hotkeys.retain(|h| h.action != crate::settings::Action::PlayPad(id));
            }
            Self::MovePad { id, to } => {
                if let Some(from) = s.sounds.pads.iter().position(|p| p.id == id) {
                    let pad = s.sounds.pads.remove(from);
                    s.sounds.pads.insert(to.min(s.sounds.pads.len()), pad);
                }
            }
            Self::Monitor(monitor) => s.monitor = monitor,
            Self::Hotkeys(hotkeys) => s.hotkeys = hotkeys,
            Self::AddProfile { name, color } => {
                let id = Settings::free_id(s.profiles.iter().map(|p| p.id));
                let copy = Profile { id, name, color, apps: Vec::new(), ..s.profile().clone() };
                s.profiles.push(copy);
                s.active = id;
            }
            Self::EditProfile { id, name, color, apps, output, input } => {
                if !s.profiles.iter().any(|p| p.id == id) {
                    return;
                }
                // A program calls one profile: the last one it was given to.
                let given: Vec<String> = apps.iter().map(|a| crate::apps::key(a)).collect();
                for p in &mut s.profiles {
                    if p.id == id {
                        let (name, apps) = (name.clone(), apps.clone());
                        let (output, input) = (output.clone(), input.clone());
                        *p = Profile { name, color, apps, output, input, ..std::mem::take(p) };
                    } else {
                        p.apps.retain(|a| !given.contains(&crate::apps::key(a)));
                    }
                }
            }
            Self::RemoveProfile(id) => {
                if s.profiles.len() > 1 {
                    s.profiles.retain(|p| p.id != id);
                    s.hotkeys.retain(|h| h.action != crate::settings::Action::Profile(id));
                }
            }
            Self::UseProfile(id) => {
                if s.profiles.iter().any(|p| p.id == id) {
                    s.active = id;
                }
            }
            Self::Ranking(ranking) => s.ranking = ranking,
            Self::ExpectCalls(guid) => {
                s.for_calls.insert(guid);
            }
            Self::SaveCurve { name, bands: Some(mut bands) } => {
                bands.truncate(OUTPUT_BANDS);
                s.curves.insert(name, bands);
            }
            Self::SaveCurve { name, bands: None } => {
                s.curves.remove(&name);
            }
            Self::SaveVoice { name, params: Some(params) } => {
                s.voices.insert(name, *params);
            }
            Self::SaveVoice { name, params: None } => {
                s.voices.remove(&name);
            }
            Self::NotesRead(version) => s.notes_read = version,
        }
        let clean = std::mem::take(s).repaired();
        *s = clean;
    }
}

/// Something to do at once, that settings do not describe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    /// Installs the effect on a device, or gives the device back to Windows.
    Manage {
        guid: String,
        on: bool,
    },
    /// Makes a device the default one: for everything, or only for calls.
    UseDevice {
        guid: String,
        calls_only: bool,
    },
    DeviceVolume {
        guid: String,
        volume: f32,
    },
    DeviceMuted {
        guid: String,
        muted: bool,
    },
    Play(u32),
    StopSounds,
    /// Listens to a microphone in the headphones, or stops.
    Monitor(Option<String>),
    /// Somebody looks at the diagnosis: what only matters then has to be read again.
    Examine,
    /// Gives both sides of an output the same volume again.
    Center(String),
    /// Looks at everything again and puts back what Windows or a driver has undone.
    Repair,
    /// Starts the audio service of Windows again: the last resort when nothing plays any more.
    RestartSound,
    /// Windows no longer lowers the other sounds during calls.
    KeepVolumes,
    LookForUpdate,
    /// Installs the version whose notes have just been shown.
    Update(String),
    Export(String),
    Import(String),
    /// Brings the window to the front: somebody started the program again.
    Show,
    Quit,
}

/// From the window to the agent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Request {
    Hello {
        version: u32,
    },
    Change(Change),
    Do(Order),
    /// Levels are wanted for the next two seconds.
    Watch,
}

/// A request and its number: the agent says which one its settings take into account.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Numbered {
    pub n: u64,
    pub request: Request,
}

/// From the agent to the window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    Hello {
        version: u32,
    },
    /// Settings after request number `after` of this window.
    Settings {
        after: u64,
        settings: Box<Settings>,
    },
    World(Box<World>),
    /// Peak of each program, from 0 to 1.
    Levels(Vec<(String, f32)>),
    Notice(Notice),
    /// The window has to come to the front.
    Show,
}

/// Short message for the person.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Notice {
    Failed(Failure),
    /// Number of devices whose effect had to be put back.
    Repaired(usize),
    SoundRestarted,
    Exported,
    Imported,
    /// The settings file was damaged: the previous one is in use.
    Recovered,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    Speakers,
    Headphones,
    Headset,
    Microphone,
    Digital,
    Screen,
    Line,
    #[default]
    Other,
}

/// State of the effect on a device.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// Never asked for.
    #[default]
    Absent,
    /// Being installed or removed.
    Busy,
    Ready,
    /// Asked for, but Windows does not run it.
    Broken,
    Failed(Failure),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Device {
    /// Windows endpoint identifier, between braces.
    pub guid: String,
    pub output: bool,
    /// What tells this device from the others.
    pub name: String,
    pub detail: String,
    pub form: Form,
    /// Listening to a Bluetooth microphone puts the whole headset in call quality.
    pub bluetooth: bool,
    pub virtual_cable: bool,
    pub default: bool,
    pub default_calls: bool,
    pub volume: f32,
    pub muted: bool,
    /// Windows does not give both sides the same volume.
    pub lopsided: bool,
    pub effect: Effect,
    /// Equalizer APO works on the same device.
    pub equalizer_apo: bool,
}

impl Device {
    pub fn flow(&self) -> Flow {
        if self.output { Flow::Output } else { Flow::Input }
    }
}

/// A program that plays sound, or did a moment ago.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct App {
    /// File name in lower case.
    pub key: String,
    pub name: String,
    pub path: String,
    pub group: Group,
    pub active: bool,
    /// Device it plays on.
    pub output: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Update {
    #[default]
    Unknown,
    Looking,
    Current,
    Available(Box<Release>),
    /// Part already downloaded, from 0 to 1.
    Downloading(f32),
    Installing,
    Failed(Failure),
}

/// A sound of the soundboard being played.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Playing {
    pub pad: u32,
    /// Place reached when the message was sent, in seconds.
    pub at: f32,
}

/// The microphone somebody listens to in the headphones.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Monitoring {
    pub guid: String,
    /// Delay between the microphone and the headphones, in milliseconds.
    pub delay: f32,
}

/// Everything the window shows that is not a setting.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct World {
    pub devices: Vec<Device>,
    pub apps: Vec<App>,
    pub playing: Vec<Playing>,
    pub monitor: Option<Monitoring>,
    pub update: Update,
    /// Shortcuts another program already uses.
    pub taken: Vec<Keys>,
    /// Push-to-talk keeps the microphone closed for now.
    pub waiting_for_key: bool,
    /// Windows refuses the microphone to desktop programs.
    pub microphone_denied: bool,
    /// Windows makes everything else quieter as soon as a call starts.
    pub lowers_during_calls: bool,
    /// The service that installs the effect is not there.
    pub no_engine: bool,
}

impl World {
    pub fn device(&self, guid: &str) -> Option<&Device> {
        self.devices.iter().find(|d| d.guid == guid)
    }

    pub fn default_device(&self, flow: Flow) -> Option<&Device> {
        self.devices.iter().find(|d| d.default && d.flow() == flow)
    }

    pub fn of(&self, flow: Flow) -> impl Iterator<Item = &Device> {
        self.devices.iter().filter(move |d| d.flow() == flow)
    }
}

/// Why something could not be done.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    Unplugged,
    /// Windows did not load the effect at any place of this device.
    NotLoaded,
    /// The person said no to Windows, or has no administrator account.
    Denied,
    NoEngine,
    Network,
    /// The published version is incomplete or gone.
    NotPublished,
    /// The downloaded file is not the published one.
    Altered,
    NoSpace,
    /// Once in place, this version did not answer: what was there before is back.
    DoesNotStart,
    /// This file is not a sound Windows can read.
    NotASound,
    /// This file is not a Rustudio backup.
    NotABackup,
    TooMany,
    Other(String),
}

impl Failure {
    /// Result of a program that has only a number to say what went wrong.
    pub fn code(&self) -> i32 {
        match self {
            Self::Denied => 2,
            Self::Altered => 3,
            Self::NoSpace => 4,
            Self::DoesNotStart => 5,
            // What Windows said goes through.
            Self::Other(detail) => windows_error(detail).unwrap_or(1),
            _ => 1,
        }
    }

    pub fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => None,
            2 => Some(Self::Denied),
            3 => Some(Self::Altered),
            4 => Some(Self::NoSpace),
            5 => Some(Self::DoesNotStart),
            WINDOWS..0x2_0000 | 0x8000_0000.. => {
                let error = if code < 0x2_0000 { code - WINDOWS } else { code };
                Some(std::io::Error::from_raw_os_error(error as i32).into())
            }
            _ => Some(Self::Other(String::new())),
        }
    }

    /// Name for a report: the same in every language.
    pub fn key(&self) -> String {
        match self {
            Self::Other(detail) => detail.clone(),
            other => format!("{other:?}"),
        }
    }

    pub fn message(&self) -> String {
        t(match self {
            Self::Unplugged => text!("This device is not connected."),
            Self::NotLoaded => text!("Windows does not accept audio effects on this device."),
            Self::Denied => text!("Windows did not give the permission."),
            Self::NoEngine => {
                text!("The Rustudio service does not answer. Install Rustudio again to repair it.")
            }
            Self::Network => text!("GitHub cannot be reached. Check your connection."),
            Self::NotPublished => text!("This version is not available any more."),
            Self::Altered => text!("The downloaded file is not the published one. Nothing was installed."),
            Self::NoSpace => text!("Not enough free space on the disk."),
            Self::DoesNotStart => text!("This version does not start on this computer."),
            Self::NotASound => text!("Windows cannot read this audio file."),
            Self::NotABackup => text!("This file is not a Rustudio backup."),
            Self::TooMany => text!("The soundboard is full."),
            Self::Other(detail) => return detail.replace("(os error ", "("),
        })
        .to_owned()
    }
}

/// Where the errors of Windows start among the results of a program.
const WINDOWS: u32 = 0x1_0000;

/// Result for the number at the end of « Access is denied. (os error 5) ».
fn windows_error(detail: &str) -> Option<i32> {
    let number: i32 = detail.strip_suffix(')')?.rsplit_once("(os error ")?.1.parse().ok()?;
    match number {
        0 | 0x1_0000.. => None,
        1.. => Some(number + WINDOWS as i32),
        _ => Some(number),
    }
}

impl From<std::io::Error> for Failure {
    fn from(e: std::io::Error) -> Self {
        use std::io::ErrorKind as K;
        match e.kind() {
            K::PermissionDenied => Self::Denied,
            K::StorageFull => Self::NoSpace,
            _ => Self::Other(e.to_string()),
        }
    }
}

/// From the agent to the service. One request per connection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineRequest {
    Hello,
    Attach {
        flow: Flow,
        guid: String,
    },
    Detach {
        flow: Flow,
        guid: String,
    },
    /// Puts back what Windows or a driver has undone. Changes nothing otherwise.
    Repair,
    /// Starts the audio service of Windows again.
    RestartSound,
    /// Downloads this published version, checks it and installs it. Closing the connection gives up
    /// the download.
    Update {
        version: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineReply {
    Hello {
        version: String,
    },
    /// Every device with the effect, once the work is done.
    Devices(Vec<Attached>),
    /// Part of the update already downloaded: more replies follow.
    Progress(f32),
    /// The new version takes over: every program will be stopped and started again.
    Installing,
    Failed(Failure),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Attached {
    pub guid: String,
    /// Windows has the effect in its settings, in the version of this installation.
    pub present: bool,
    /// It was missing a moment ago.
    pub repaired: bool,
}

/// How the window looks to someone: used by the overlay too.
pub fn is_dark(theme: Theme, system_dark: bool) -> bool {
    match theme {
        Theme::System => system_dark,
        Theme::Light => false,
        Theme::Dark => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Action;

    #[test]
    fn a_failure_goes_through_the_result_of_a_program() {
        let windows = |number| Failure::from(std::io::Error::from_raw_os_error(number));
        for failure in [Failure::Denied, Failure::Altered, Failure::NoSpace, windows(2), windows(4_551)] {
            assert_eq!(Failure::from_code(failure.code() as u32), Some(failure));
        }
        assert!(!windows(2).message().contains("os error"), "{}", windows(2).message());
        // The device is in use, as the audio functions say it.
        let busy = windows(0x8889_000Au32 as i32);
        assert_eq!(Failure::from_code(busy.code() as u32), Some(busy));
        assert_eq!(Failure::from_code(0), None);
        assert_eq!(Failure::from_code(Failure::NoEngine.code() as u32), Some(Failure::Other(String::new())));
    }

    #[test]
    fn a_new_profile_starts_from_the_current_one() {
        let mut s = Settings::default();
        Change::Balance(0.4).apply(&mut s);
        Change::AddProfile { name: "Stream".into(), color: 2 }.apply(&mut s);
        assert_eq!((s.active, s.profiles.len()), (2, 2));
        assert_eq!((s.profile().mixer.balance, s.profile().name.as_str()), (0.4, "Stream"));
        Change::Balance(-0.2).apply(&mut s);
        Change::UseProfile(1).apply(&mut s);
        assert_eq!(s.profile().mixer.balance, 0.4);
        Change::UseProfile(9).apply(&mut s);
        assert_eq!(s.active, 1);
        s.hotkeys = vec![Hotkey { keys: "F5".parse().unwrap(), action: Action::Profile(2) }];
        Change::RemoveProfile(2).apply(&mut s);
        Change::RemoveProfile(1).apply(&mut s);
        assert_eq!((s.profiles.len(), s.active, s.hotkeys.len()), (1, 1, 0));
    }

    #[test]
    fn editing_a_profile_keeps_its_sound() {
        let mut s = Settings::default();
        Change::Balance(0.4).apply(&mut s);
        let edit = Change::EditProfile {
            id: 1,
            name: "Games".into(),
            color: 3,
            apps: vec!["game.exe".into()],
            output: None,
            input: None,
        };
        edit.apply(&mut s);
        assert_eq!((s.profile().name.as_str(), s.profile().mixer.balance), ("Games", 0.4));
        // Given to another profile, the program leaves the first one, even from another folder.
        Change::AddProfile { name: "Stream".into(), color: 0 }.apply(&mut s);
        let edit = Change::EditProfile {
            id: 2,
            name: "Stream".into(),
            color: 0,
            apps: vec![r"D:\Games\Game.exe".into()],
            output: None,
            input: None,
        };
        edit.apply(&mut s);
        assert!(s.profiles[0].apps.is_empty() && s.profiles[1].is_called_by("game.exe"));
    }

    #[test]
    fn a_sound_keeps_its_file_and_stays_in_its_folder() {
        let mut s = Settings::default();
        let pad = |file: &str| Pad { file: file.into(), ..Pad::default() };
        Change::AddPad(pad("a.wav")).apply(&mut s);
        Change::AddPad(pad(r"..\b.wav")).apply(&mut s);
        Change::Pad(Pad { id: 1, name: "New".into(), ..pad("b.wav") }).apply(&mut s);
        Change::Pad(Pad { id: 7, ..pad("c.wav") }).apply(&mut s);
        assert_eq!(s.sounds.pads.len(), 1);
        assert_eq!((s.sounds.pads[0].file.as_str(), s.sounds.pads[0].name.as_str()), ("a.wav", "New"));
        Change::AddPad(pad("b.wav")).apply(&mut s);
        assert_eq!(s.sounds.pads[1].id, 2);
    }

    #[test]
    fn sounds_can_be_put_in_another_order() {
        let mut s = Settings::default();
        s.sounds.pads = (1..=4).map(|id| Pad { id, file: "a.wav".into(), ..Pad::default() }).collect();
        Change::MovePad { id: 1, to: 2 }.apply(&mut s);
        assert_eq!(s.sounds.pads.iter().map(|p| p.id).collect::<Vec<_>>(), [2, 3, 1, 4]);
        Change::MovePad { id: 2, to: 99 }.apply(&mut s);
        assert_eq!(s.sounds.pads.iter().map(|p| p.id).collect::<Vec<_>>(), [3, 1, 4, 2]);
    }

    #[test]
    fn messages_survive_the_trip() {
        let voice = Voice { preset: Some("clear".into()), ..Voice::default() };
        let all = [
            Request::Hello { version: VERSION },
            Request::Change(Change::Voice { guid: "{x}".into(), voice: Box::new(voice) }),
            Request::Do(Order::DeviceVolume { guid: "{x}".into(), volume: 0.5 }),
            Request::Watch,
        ];
        for request in all {
            let sent = Numbered { n: 3, request };
            let line = serde_json::to_string(&sent).unwrap();
            assert!(!line.contains('\n'));
            assert_eq!(serde_json::from_str::<Numbered>(&line).unwrap(), sent);
        }
        let event = Event::World(Box::new(World {
            update: Update::Available(Box::default()),
            devices: vec![Device { effect: Effect::Failed(Failure::Other("x".into())), ..Device::default() }],
            ..World::default()
        }));
        let line = serde_json::to_string(&event).unwrap();
        assert_eq!(serde_json::from_str::<Event>(&line).unwrap(), event);
    }
}
