//! The computer the pictures show: devices, programs and sounds that do not exist.

use crate::live;
use crate::probe::Probe;
use crate::studio::{self, studio};
use gpui::App;
use rustudio_core::protocol::{App as Program, Device, Effect, Form, Monitoring, Playing, World};
use rustudio_core::release::Release;
use rustudio_core::settings::{
    Fader, Group, Hotkey, Known, Language, Output, Pad, Profile, Settings, Theme, Voice,
};
use rustudio_core::{Keys, headphones, presets, settings, wav};
use rustudio_dsp::{Flow, OutputMeters, OutputParams, VoiceMeters, gain_to_db};
use rustudio_link::Status;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

const MICROPHONE: &str = "{00000000-0000-0000-0000-000000000001}";
const HEADPHONES: &str = "{00000000-0000-0000-0000-000000000002}";
pub const SPEAKERS: &str = "{00000000-0000-0000-0000-000000000003}";
const SCREEN: &str = "{00000000-0000-0000-0000-000000000004}";
const WEBCAM: &str = "{00000000-0000-0000-0000-000000000005}";

/// A version that does not exist.
pub fn release() -> Release {
    let notes = "Tes sons gagnent un clavier, et ton micro garde la même voix partout.

**Nouveau**
- **Un clavier de sons** : range tes plaquettes par pages, et change de page d'une touche.
- **Une voix par profil** : le même micro peut sonner autrement en jeu et en direct.

**Amélioré**
- **Mesure de la voix** : cinq secondes suffisent, même dans une pièce bruyante.

**Corrigé**
- **Casques Bluetooth** : le volume ne remonte plus quand l'écouteur revient.

### English

Your sounds get a keyboard, and your microphone keeps the same voice everywhere.

**New**
- **A keyboard of sounds**: arrange your pads in pages, and turn the page with a key.
- **One voice per profile**: the same microphone can sound different in a game and on a stream.

**Improved**
- **Measuring your voice**: five seconds are enough, even in a noisy room.

**Fixed**
- **Bluetooth headsets**: the volume no longer goes up when the headset comes back.";
    Release { version: "7.4.0".into(), notes: notes.into(), size: 14_200_000, ..Release::default() }
}

fn device(guid: &str, name: &str, detail: &str, form: Form, volume: f32) -> Device {
    Device {
        guid: guid.into(),
        output: !matches!(form, Form::Microphone),
        name: name.into(),
        detail: detail.into(),
        form,
        default: matches!(guid, MICROPHONE | HEADPHONES),
        default_calls: matches!(guid, MICROPHONE | HEADPHONES),
        volume,
        effect: if matches!(guid, MICROPHONE | HEADPHONES) { Effect::Ready } else { Effect::Absent },
        ..Device::default()
    }
}

fn world(french: bool) -> World {
    let say = |english: &'static str, other: &'static str| if french { other } else { english };
    let program = |key: &str, name: &str, folders: &[&str], group, active| Program {
        key: key.into(),
        name: name.into(),
        path: folders.iter().map(|f| installed(f, key)).find(|p| !p.is_empty()).unwrap_or_default(),
        group,
        active,
        output: HEADPHONES.into(),
    };
    World {
        devices: vec![
            device(HEADPHONES, say("Headphones", "Casque"), "Studio USB", Form::Headphones, 0.46),
            device(SPEAKERS, say("Speakers", "Haut-parleurs"), "High Definition Audio", Form::Speakers, 0.3),
            device(SCREEN, say("Living room screen", "Écran du salon"), "HDMI", Form::Screen, 1.),
            device(MICROPHONE, "Microphone", "Studio USB", Form::Microphone, 0.82),
            device(WEBCAM, say("Webcam microphone", "Micro de la webcam"), "USB", Form::Microphone, 0.9),
        ],
        apps: vec![
            program("nordhavn.exe", "Nordhavn", &[], Group::Games, true),
            program("discord.exe", "Discord", &["%LOCALAPPDATA%\\Discord"], Group::Chat, true),
            program("spotify.exe", "Spotify", &["%APPDATA%\\Spotify"], Group::Media, true),
            program("firefox.exe", "Firefox", &["%ProgramFiles%\\Mozilla Firefox"], Group::Media, true),
            program(
                "obs64.exe",
                "OBS Studio",
                &["%ProgramFiles%\\obs-studio\\bin\\64bit"],
                Group::Other,
                true,
            ),
        ],
        playing: vec![Playing { pad: 5, at: 1.4 }],
        monitor: None::<Monitoring>,
        ..World::default()
    }
}

/// Path of a program that may be on this computer, for its icon.
fn installed(folder: &str, file: &str) -> String {
    let mut folder = folder.to_owned();
    for name in ["LOCALAPPDATA", "APPDATA", "ProgramFiles"] {
        folder = folder.replace(&format!("%{name}%"), &std::env::var(name).unwrap_or_default());
    }
    let here = PathBuf::from(folder);
    let versions = std::fs::read_dir(&here).into_iter().flatten().flatten().map(|e| e.path());
    let found = std::iter::once(here.clone()).chain(versions).map(|f| f.join(file)).find(|p| p.is_file());
    found.map(|p| p.display().to_string()).unwrap_or_default()
}

fn settings(theme: Theme, language: Language) -> Settings {
    let french = language == Language::French;
    let say = |english: &str, other: &str| if french { other } else { english }.to_owned();
    let mut s = Settings::default();
    (s.general.theme, s.general.language, s.general.welcomed) = (theme, language, true);
    for (guid, flow) in [(MICROPHONE, Flow::Input), (HEADPHONES, Flow::Output)] {
        let known = Known { flow, name: String::new(), adapter: String::new(), managed: true };
        s.devices.insert(guid.into(), known);
    }
    let profile = &mut s.profiles[0];
    for (group, volume) in [(Group::Games, 0.85), (Group::Chat, 1.), (Group::Media, 0.5), (Group::Other, 0.7)]
    {
        profile.mixer.groups.insert(group, Fader { volume, ..Fader::default() });
    }
    for (app, volume) in [("discord.exe", 0.8), ("spotify.exe", 0.65), ("firefox.exe", 0.9)] {
        profile.mixer.apps.insert(app.into(), Fader { volume, ..Fader::default() });
    }
    if let Some(style) = presets::voice_style("broadcast") {
        let mut params = presets::voice(style, None, &Default::default());
        params.on = true;
        let voice = Voice { preset: Some("broadcast".into()), calibration: None, params };
        profile.voices.insert(MICROPHONE.into(), voice);
    }
    if let Some(curve) = presets::curve("music") {
        profile.outputs.insert(
            HEADPHONES.into(),
            Output {
                on: true,
                preset: Some("music".into()),
                bands: curve.bands.to_vec(),
                headphones: headphones::search("HD 560S", 1).first().map(|m| m.correction()),
                ..Output::default()
            },
        );
    }
    let copy = profile.clone();
    for (id, name, color) in [(2, say("Evening games", "Jeux du soir"), 1), (3, say("Stream", "Direct"), 2)] {
        s.profiles.push(Profile { id, name, color, ..copy.clone() });
    }
    // As a person would have set them: each profile has its programs and its volumes.
    let games = r"D:\SteamLibrary\steamapps\common";
    s.profiles[1].apps =
        vec![format!(r"{games}\Nordhavn\nordhavn.exe"), format!(r"{games}\Isarstrand\isar.exe")];
    s.profiles[1].output = Some(HEADPHONES.into());
    s.profiles[1].mixer.groups.insert(Group::Media, Fader { volume: 0.2, ..Fader::default() });
    s.profiles[2].apps = vec![installed("%ProgramFiles%\\obs-studio\\bin\\64bit", "obs64.exe")];
    s.profiles[2].apps.retain(|a| !a.is_empty());
    for (i, (english, other, seconds, _)) in SOUNDS.into_iter().enumerate() {
        s.sounds.pads.push(Pad {
            id: i as u32 + 1,
            name: say(english, other),
            file: format!("demo-{i}.wav"),
            color: i as u8,
            seconds,
            repeat: seconds > 30.,
            ..Pad::default()
        });
    }
    let keys = |ctrl, code| Keys { ctrl, alt: ctrl, shift: false, win: false, code };
    s.hotkeys = vec![
        Hotkey { keys: keys(true, 0x4D), action: settings::Action::MuteVoice },
        Hotkey { keys: keys(false, 0x7C), action: settings::Action::PlayPad(1) },
        Hotkey { keys: keys(false, 0x7D), action: settings::Action::PlayPad(5) },
        Hotkey { keys: keys(false, 0x7E), action: settings::Action::PlayPad(10) },
        Hotkey { keys: keys(true, 0x26), action: settings::Action::GroupVolume(Group::Media, 5) },
        Hotkey { keys: keys(true, 0x28), action: settings::Action::GroupVolume(Group::Media, -5) },
    ];
    s
}

/// Highest level of each program, as long as nothing plays for real.
const STILL: [(&str, f32); 4] =
    [("nordhavn.exe", 0.365), ("discord.exe", 0.15), ("spotify.exe", 0.615), ("firefox.exe", 0.111)];

/// When the sounds started to go by. Before that, everything stands still.
static PLAYING: OnceLock<Instant> = OnceLock::new();
/// No device has its effect yet: only Windows gives levels.
pub static NEW: AtomicBool = AtomicBool::new(false);
/// What the programs send, when their sounds lie next to the pictures, as `spotify.exe.wav`.
static PROGRAMS: Mutex<Vec<(String, Vec<[f32; 2]>)>> = Mutex::new(Vec::new());
static NOW: Mutex<Option<Now>> = Mutex::new(None);

/// What the settings make of the sounds at this moment.
#[derive(Clone, Copy, Default)]
struct Now {
    /// The voice is processed.
    voice: bool,
    output: OutputParams,
    /// Level of all the programs together, left and right.
    sides: [f32; 2],
}

fn now() -> Now {
    NOW.lock().unwrap().unwrap_or_default()
}

pub fn play() {
    PLAYING.get_or_init(Instant::now);
}

/// Milliseconds since the sounds started to go by.
pub fn elapsed() -> u64 {
    PLAYING.get().map_or(0, |start| start.elapsed().as_millis() as u64)
}

/// Frames that have gone by.
fn played() -> Option<usize> {
    PLAYING.get().map(|start| (start.elapsed().as_secs_f32() * SECOND) as usize)
}

pub fn start(theme: Theme, language: Language, folder: PathBuf, cx: &mut App) {
    write_pads(&folder.join("sounds"));
    let world = world(language == Language::French);
    *PROGRAMS.lock().unwrap() = world
        .apps
        .iter()
        .filter_map(|app| {
            let sound = wav::read(&folder.join(format!("{}.wav", app.key))).ok()?;
            Some((app.key.clone(), sound.iter().map(|f| f.map(|x| f32::from(x) / 32_768.)).collect()))
        })
        .collect();
    live::start(Box::new(Demo { folder: folder.clone(), sounds: HashMap::new() }), cx);
    studio::start(settings(theme, language), world, false, folder, cx);
    follow(cx);
}

/// Volume given to Windows for a program.
fn volume(app: &Program, settings: &Settings) -> f32 {
    let (volume, muted) = settings.profile().mixer.level(&app.key, app.group);
    if muted { 0. } else { volume }
}

/// The levels follow the sounds and the settings, as those the agent sends.
pub fn follow(cx: &App) {
    let studio = studio(cx);
    let (sounds, played) = (PROGRAMS.lock().unwrap(), played());
    let mut now = Now::default();
    let levels = studio.world.apps.iter().map(|app| {
        let sound = sounds.iter().find(|(key, _)| *key == app.key).map(|(_, sound)| sound);
        let sides = match (sound, played) {
            (Some(sound), Some(end)) => (end.saturating_sub(wav::RATE as usize / 30)..end)
                .map(|i| sound[i % sound.len()])
                .fold([0f32; 2], |top, x| [top[0].max(x[0].abs()), top[1].max(x[1].abs())]),
            _ => [STILL.iter().find(|(key, _)| *key == app.key).map_or(0., |(_, level)| *level); 2],
        };
        let sides = sides.map(|x| x * volume(app, &studio.settings));
        now.sides = [now.sides[0].hypot(sides[0]), now.sides[1].hypot(sides[1])];
        (app.key.clone(), sides[0].max(sides[1]))
    });
    live::receive(levels.collect(), cx);
    let profile = studio.settings.profile();
    now.voice = profile.voices.get(MICROPHONE).is_some_and(|v| v.params.on);
    now.output = profile.outputs.get(HEADPHONES).map(Output::params).unwrap_or_default();
    *NOW.lock().unwrap() = Some(now);
}

/// Milliseconds since the sounds started, volume of each program, processing of the voice and of the
/// output: what it takes to make the sound of a film.
pub fn moment(cx: &App) -> Value {
    let studio = studio(cx);
    let volumes = studio.world.apps.iter().map(|app| (app.key.clone(), volume(app, &studio.settings)));
    json!({
        "ms": elapsed(),
        "volumes": volumes.collect::<HashMap<_, _>>(),
        "voice": now().voice,
        "output": studio.settings.profile().outputs.get(HEADPHONES),
    })
}

/// A computer where someone speaks while music plays.
struct Demo {
    folder: PathBuf,
    sounds: HashMap<String, Heard>,
}

struct Heard {
    before: Vec<f32>,
    /// The voice, once processed.
    after: Vec<f32>,
    /// How much has gone by.
    given: Option<usize>,
    /// The real processing of the output.
    effect: Option<rustudio_dsp::Output>,
}

impl Probe for Demo {
    fn voice(&mut self, guid: &str) -> Option<VoiceMeters> {
        (guid == MICROPHONE && !NEW.load(Relaxed)).then_some(VoiceMeters {
            input: -19.4,
            output: -13.2,
            compressor: 4.6,
            deesser: 1.8,
            leveler: 1.2,
            loudness: -18.6,
            speech: 0.97,
            ..VoiceMeters::default()
        })
    }

    fn output(&mut self, guid: &str) -> Option<OutputMeters> {
        let real = !PROGRAMS.lock().unwrap().is_empty() && PLAYING.get().is_some();
        let [left, right] = if real { now().sides.map(gain_to_db) } else { [-9.6, -11.8] };
        (guid == HEADPHONES && !NEW.load(Relaxed)).then_some(OutputMeters {
            left,
            right,
            limiter: 0.,
            leveler: 0.,
            loudness: -21.,
        })
    }

    fn status(&mut self, guid: &str) -> Option<Status> {
        let state = |channels, latency, mean| {
            let (rate, block) = (wav::RATE, wav::RATE / 100);
            Status { rate, channels, block, latency, mean, callbacks: 1, ..Status::default() }
        };
        match guid {
            _ if NEW.load(Relaxed) => None,
            HEADPHONES => Some(state(2, 71, 25.)),
            MICROPHONE => Some(state(1, 1_511, 138.)),
            _ => None,
        }
    }

    fn peak(&mut self, _: Flow, _: &str) -> f32 {
        -26.
    }

    fn listen(&mut self, flow: Flow, guid: &str, before: &mut Vec<f32>, after: &mut Vec<f32>) -> Option<u32> {
        if NEW.load(Relaxed) && flow == Flow::Output {
            return None;
        }
        // The first time, a long sound, so that the page is full. Then only what goes by.
        if !self.sounds.contains_key(guid) {
            let sound = self.heard(flow);
            self.sounds.insert(guid.to_owned(), sound);
        }
        let sound = self.sounds.get_mut(guid)?;
        let end = played().unwrap_or_default();
        let from = sound.given.replace(end);
        let goes_by = from.unwrap_or(0)..if from.is_some() { end } else { sound.before.len() };
        let start = after.len();
        let clean = if flow == Flow::Input && now().voice { &sound.after } else { &sound.before };
        for i in goes_by {
            before.push(sound.before[i % sound.before.len()]);
            after.push(clean[i % clean.len()]);
        }
        if let Some(effect) = &mut sound.effect {
            effect.set(now().output);
            effect.process(&mut after[start..]);
        }
        Some(wav::RATE)
    }

    fn open(&mut self, _: Option<&str>) {}

    fn forget(&mut self) {}
}

/// The same sound before and after the processing.
type Sides = (Vec<f32>, Vec<f32>);

impl Demo {
    /// Real sounds, when there are some next to the pictures: `voice-before.wav` and `voice-after.wav`,
    /// `music.wav`.
    fn recorded(&self, name: &str) -> Option<Vec<f32>> {
        let sound = wav::read(&self.folder.join(name).with_extension("wav")).ok()?;
        Some(sound.iter().map(|f| f32::from(f[0]) / 32_768.).collect())
    }

    fn heard(&self, flow: Flow) -> Heard {
        let ((before, after), effect) = match flow {
            Flow::Input => {
                let sides = self.recorded("voice-before").zip(self.recorded("voice-after"));
                (sides.unwrap_or_else(speech), None)
            }
            Flow::Output => {
                let sound = self.recorded("music").unwrap_or_else(music);
                ((sound, Vec::new()), rustudio_dsp::Output::new(wav::RATE, 1, now().output))
            }
        };
        Heard { before, after, given: None, effect }
    }
}

/// Name in both languages, seconds, and level from the start to the end.
type Invented = (&'static str, &'static str, f32, fn(f32) -> f32);

/// The soundboard, whose drawings look like what their names say.
const SOUNDS: [Invented; 18] =
    [
        ("Applause", "Applaudissements", 4.2, |t| {
            (t * 9.).min(1.) * (1. - t).sqrt() * (0.7 + 0.3 * (t * 90.).sin())
        }),
        ("Drum roll", "Roulement", 2.8, |t| 0.25 + 0.6 * t.powi(2) + if t > 0.93 { 0.4 } else { 0. }),
        ("Door bell", "Sonnette", 1.4, |t| beats(t, 2., 2) * if t < 0.5 { 1. } else { 0.7 }),
        ("Crickets", "Grillons", 6., |t| {
            if (t * 7.).fract() < 0.45 { 0.5 + 0.4 * (t * 200.).sin() } else { 0.02 }
        }),
        ("Victory", "Victoire", 3.1, |t| {
            [0.5, 0.65, 0.8, 1.][((t * 4.) as usize).min(3)] * (1. - (t * 4.).fract() * 0.6)
        }),
        ("Rain", "Pluie", 42., |t| 0.5 + 0.12 * (t * 37.).sin() + 0.1 * (t * 91.).cos()),
        ("Gong", "Gong", 2.2, |t| (-(t * 5.)).exp()),
        ("Camera", "Appareil photo", 1.1, |t| if t < 0.18 { 1. } else { (1. - t) * 0.35 }),
        ("Starting soon", "On commence", 94., |t| 0.45 + 0.35 * (t * 19.).sin().abs()),
        ("Laughter", "Rires", 3.4, |t| beats(t, 9., 1) * (1. - t * 0.6)),
        ("Countdown", "Compte à rebours", 5., |t| beats(t, 5., 4) * if t < 0.8 { 0.6 } else { 1. }),
        ("Sad trombone", "Trombone triste", 3.8, |t| (1. - (t * 4.).min(3.).fract() * 0.5) * (1. - t * 0.4)),
        ("Thunder", "Tonnerre", 7.5, |t| (-(t * 3.)).exp() * (0.8 + 0.2 * (t * 60.).sin()) + 0.05),
        ("Coin", "Pièce", 0.6, |t| if t < 0.2 { 0.6 } else { 1. - t }),
        ("Typewriter", "Machine à écrire", 5.2, |t| beats(t, 17., 5)),
        ("Whistle", "Sifflet", 1.8, |t| if t < 0.35 || t > 0.5 { 0.85 } else { 0.02 }),
        ("Campfire", "Feu de camp", 65., |t| 0.2 + 0.7 * beats(t, 23., 7)),
        ("Good night", "Bonne nuit", 2.4, |t| {
            (t * std::f32::consts::PI).sin() * (0.6 + 0.4 * (t * 25.).cos())
        }),
    ];

/// Strokes that fade, `count` of them.
fn beats(t: f32, count: f32, speed: i32) -> f32 {
    (1. - (t * count).fract()).powi(speed)
}

fn write_pads(folder: &Path) {
    let _ = std::fs::create_dir_all(folder);
    for (i, (_, _, seconds, shape)) in SOUNDS.into_iter().enumerate() {
        let mut chance = chance();
        let count = (seconds * SECOND) as usize;
        let sound: Vec<_> =
            (0..count).map(|k| [(chance() * 2. - 1.) * shape(k as f32 / count as f32) * 0.8; 2]).collect();
        let _ = wav::write(&folder.join(format!("demo-{i}.wav")), &sound);
    }
}

/// Numbers from 0 to 1, always the same.
fn chance() -> impl FnMut() -> f32 {
    let mut seed = 0x2545_F491u32;
    move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32
    }
}

const SECOND: f32 = wav::RATE as f32;

/// Syllables and pauses over a fan, then the same ones without it.
fn speech() -> Sides {
    let mut chance = chance();
    let resonance = |hz: f32, center: f32, width: f32| 1. / (1. + ((hz - center) / width).powi(2));
    let (mut raw, mut clean) = (Vec::new(), Vec::new());
    let (mut left, mut length, mut strength, mut pitch) = (0f32, 1f32, 0f32, 110f32);
    let (mut phase, mut fan) = (0f32, 0f32);
    let total = 24. * SECOND;
    while (raw.len() as f32) < total {
        if left <= 0. {
            // Someone is speaking at the moment of the picture.
            let ending = total - raw.len() as f32;
            let pause = chance() < 0.24 && ending > SECOND;
            length = SECOND * if pause { 0.1 + 0.4 * chance() } else { 0.08 + 0.2 * chance() };
            strength = if pause { 0. } else { 0.2 + 0.8 * chance() };
            pitch = 100. + 45. * chance();
            if ending < 0.6 * SECOND {
                (length, strength) = (ending * 2., 0.9);
            }
            left = length;
        }
        left -= 1.;
        phase = (phase + pitch / SECOND).fract();
        let level = strength * (left / length * std::f32::consts::PI).sin().max(0.).powf(0.7);
        let voice: f32 = (1..30)
            .map(|k| {
                let hz = pitch * k as f32;
                let tone = resonance(hz, 480., 160.)
                    + 0.45 * resonance(hz, 1_500., 220.)
                    + 0.3 * resonance(hz, 2_700., 300.);
                (phase * k as f32 * std::f32::consts::TAU).sin() * (tone + 0.12 / k as f32)
            })
            .sum();
        fan += (chance() * 2. - 1. - fan) * 0.1;
        let hiss = (chance() * 2. - 1.) * 0.004;
        raw.push(voice * level * 0.09 + fan * 0.1 + hiss);
        clean.push((voice * level.powf(0.75) * 0.16).clamp(-0.86, 0.86) + fan * 0.0006);
    }
    (raw, clean)
}

/// A few chords over a soft noise.
fn music() -> Vec<f32> {
    let mut chance = chance();
    let (mut pink, mut raw) = ([0f32; 6], Vec::new());
    for i in 0..SECOND as usize {
        let t = i as f32 / SECOND;
        let noise = chance() * 2. - 1.;
        for (k, low) in pink.iter_mut().enumerate() {
            *low += (noise - *low) * 0.5f32.powi(2 * k as i32 + 1);
        }
        let noise: f32 = pink.iter().sum();
        let notes = [55., 82.4, 110., 220., 277.2, 329.6, 440., 659.3, 880., 1_318.5, 2_637.];
        let notes: f32 =
            notes.iter().map(|hz| (t * hz * std::f32::consts::TAU).sin() * (60. / (hz + 60.)).sqrt()).sum();
        raw.push(notes * 0.035 + noise * 0.035);
    }
    raw
}
