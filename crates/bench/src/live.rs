//! Everything the agent does, checked on a real Windows: real programs play real tones, a cable
//! brings them back, and their level says whether Rustudio did what it was asked.
//!
//! It needs an output connected to an input, such as a virtual cable, on a computer nobody uses: the
//! default devices change, keys are pressed and windows come to the front. Everything is put back at
//! the end. A few scenarios need administrator rights and say so.

use crate::agent::Studio;
use crate::measure::{self, Ear, db, find};
use crate::usage;
use rustudio_audio::com::Com;
use rustudio_audio::policy::Policy;
use rustudio_audio::session::Sessions;
use rustudio_audio::stream::{Options, Player};
use rustudio_audio::{Device, Devices, Flow, GUID, Level, Role};
use rustudio_core::protocol::{Change, Effect, Notice, Order};
use rustudio_core::settings::{Action, Correction, Fader, Hotkey, Monitor, Output, Pad, Voice};
use rustudio_core::{Group, wav};
use rustudio_dsp::{Band, OutputParams, Shape, VoiceParams};
use rustudio_link::Link;
use rustudio_system::process;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// Level of every tone sent.
const SENT: f64 = -20.;
/// Below this, only the noise of the computer is left.
const SILENCE: f64 = -90.;
const NO_WINDOW: u32 = 0x0800_0000;

type Outcome = Result<String, String>;

/// Fails unless a level is the one expected.
fn near(what: &str, level: f64, wanted: f64) -> Outcome {
    if (level - wanted).abs() < 0.3 {
        Ok(format!("{what} {level:.2} dB"))
    } else {
        Err(format!("{what} {level:.2} dB instead of {wanted:.2}"))
    }
}

fn silent(what: &str, level: f64) -> Outcome {
    if level < SILENCE { Ok(format!("{what} silent")) } else { Err(format!("{what} {level:.2} dB")) }
}

fn ensure(condition: bool, problem: impl Into<String>) -> Result<(), String> {
    if condition { Ok(()) } else { Err(problem.into()) }
}

fn ms(time: Duration) -> String {
    format!("{} ms", time.as_millis())
}

/// Ends with its owner.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Lab {
    devices: Devices,
    policy: Policy,
    out: Device,
    mic: Device,
    other: Option<Device>,
    ear: Ear,
    /// Program under test.
    program: PathBuf,
    folder: PathBuf,
    agent: Option<Running>,
}

impl Lab {
    fn settings(&self) -> PathBuf {
        self.folder.join("settings")
    }

    /// Starts a copy of this tool under another name, as if it were that program.
    fn start(&self, name: &str, arguments: &[&str]) -> Running {
        let file = self.folder.join(name);
        if !file.exists() {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::copy(std::env::current_exe().unwrap(), &file).unwrap();
        }
        let child =
            Command::new(file).args(arguments).stdout(Stdio::null()).creation_flags(NO_WINDOW).spawn();
        Running(child.expect("a program"))
    }

    /// A program that plays a tone, once it can be heard.
    fn playing(&self, name: &str, hz: f64) -> Result<Running, String> {
        let program = self.start(name, &["play", "default", &hz.to_string(), &SENT.to_string(), "3600"]);
        let start = Instant::now();
        while self.windows_volume(&program).is_none() {
            ensure(start.elapsed() < Duration::from_secs(5), format!("{name} does not play"))?;
            std::thread::sleep(Duration::from_millis(20));
        }
        // Windows remembers the volume of the last scenario.
        self.set_windows_volume(&program, 1.);
        self.ear.until(hz, SENT, Duration::from_secs(5))?;
        Ok(program)
    }

    /// Volume of a program, as the mixer of Windows shows it.
    fn windows_volume(&self, program: &Running) -> Option<Level> {
        let mut sessions = Sessions::new(GUID::from_u128(7), || {});
        sessions.refresh(&self.devices, &self.devices.list(Flow::Output).ok()?);
        sessions.iter().find(|s| s.process == program.0.id()).map(|s| s.level)
    }

    /// Moves a program in the mixer of Windows, like a person would.
    fn set_windows_volume(&self, program: &Running, volume: f32) {
        let mut sessions = Sessions::new(GUID::from_u128(7), || {});
        sessions.refresh(&self.devices, &self.devices.list(Flow::Output).expect("outputs"));
        for session in sessions.iter_mut().filter(|s| s.process == program.0.id()) {
            session.set(Level { volume, muted: false }).expect("volume");
        }
    }

    fn start_agent(&mut self) -> Result<Studio, String> {
        self.agent = None;
        let mut command = Command::new(&self.program);
        command.arg("--folder").arg(self.settings()).stdout(Stdio::null());
        self.agent = Some(Running(command.spawn().map_err(|e| format!("{}: {e}", self.program.display()))?));
        let session = process::session(std::process::id());
        Studio::connect(session, Duration::from_secs(5)).map_err(|e| e.to_string())
    }

    /// The agent as a new user finds it.
    fn fresh(&mut self) -> Result<Studio, String> {
        self.agent = None;
        let _ = std::fs::remove_dir_all(self.settings());
        self.start_agent()
    }

    fn quit(&mut self, mut studio: Studio) -> Result<Duration, String> {
        let start = Instant::now();
        studio.order(Order::Quit);
        let mut agent = self.agent.take().ok_or("no agent")?;
        while start.elapsed() < Duration::from_secs(5) {
            if agent.0.try_wait().is_ok_and(|s| s.is_some()) {
                return Ok(start.elapsed());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Err("the agent does not quit".into())
    }

    /// Asks for the effect on a device, and waits until Windows runs it.
    fn manage(&self, studio: &mut Studio, guid: &str) -> Result<Duration, String> {
        studio.order(Order::Manage { guid: guid.to_owned(), on: true });
        let effect = |s: &Studio| s.world.device(guid).map(|d| d.effect.clone()).unwrap_or_default();
        let time = studio.until(30_000, |s| matches!(effect(s), Effect::Ready | Effect::Failed(_)))?;
        match effect(studio) {
            Effect::Ready => Ok(time),
            other => Err(format!("{other:?}")),
        }
    }

    fn tone_pad(&self, hz: f64, level: f64, seconds: f64) -> Pad {
        let (rate, gain) = (f64::from(wav::RATE), measure::gain(level));
        let sound: Vec<[f32; 2]> = (0..(rate * seconds) as usize)
            .map(|i| [(gain * (std::f64::consts::TAU * hz * i as f64 / rate).sin()) as f32; 2])
            .collect();
        let sounds = self.settings().join("sounds");
        std::fs::create_dir_all(&sounds).unwrap();
        wav::write(&sounds.join("tone.wav"), &sound).unwrap();
        Pad { name: "Tone".into(), file: "tone.wav".into(), seconds: seconds as f32, ..Pad::default() }
    }

    fn set_default(&self, device: &Device) {
        for role in [Role::Main, Role::Calls] {
            self.policy.set_default(&device.id, role).expect("default device");
        }
    }

    /// Undoes what the previous scenario may have left behind.
    fn tidy(&mut self) {
        self.agent = None;
        for device in [&self.out, &self.mic] {
            self.set_default(device);
            if let Ok(volume) = self.devices.volume(&device.id, GUID::from_u128(7), || {}) {
                let _ = volume.set_muted(false);
                let _ = volume.set_volume(1.);
            }
            let file = rustudio_link::path_of(&rustudio_link::folder(), &device.guid);
            if let Some(link) = file.and_then(|file| Link::open(&file).ok()) {
                match device.flow {
                    Flow::Output => link.publish(&OutputParams::default()),
                    Flow::Input => link.publish(&VoiceParams::default()),
                }
            }
        }
    }
}

fn group(volume: f32) -> Fader {
    Fader { volume, ..Fader::default() }
}

// ---- Scenarios

fn starts_and_quits(lab: &mut Lab) -> Outcome {
    // Windows examines a program the first time it runs.
    drop(lab.fresh()?);
    let begin = Instant::now();
    let studio = lab.fresh()?;
    let ready = begin.elapsed();
    let mut second = Command::new(&lab.program).spawn().map_err(|e| e.to_string())?;
    let begin = Instant::now();
    while second.try_wait().map_err(|e| e.to_string())?.is_none() {
        if begin.elapsed() > Duration::from_secs(2) {
            let _ = second.kill();
            return Err("a second agent stays".into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let gone = lab.quit(studio)?;
    Ok(format!("answers after {}, leaves after {}", ms(ready), ms(gone)))
}

fn keeps_the_volumes_of_windows(lab: &mut Lab) -> Outcome {
    let chat = lab.playing("discord.exe", 700.)?;
    lab.set_windows_volume(&chat, 0.5);
    lab.ear.until(700., SENT + db(0.5), Duration::from_secs(1))?;
    let studio = lab.fresh()?;
    std::thread::sleep(Duration::from_millis(500));
    let own = studio.settings.profile().mixer.app("discord.exe").volume;
    ensure((own - 0.5).abs() < 0.001, format!("volume {own} in the mixer"))?;
    let app = studio.world.apps.iter().find(|a| a.key == "discord.exe").ok_or("the program is missing")?;
    ensure(app.group == Group::Chat && app.active, format!("{app:?}"))?;
    near("still", lab.ear.level(700.), SENT + db(0.5))
}

fn moves_mutes_and_balances_groups(lab: &mut Lab) -> Outcome {
    let _chat = lab.playing("discord.exe", 700.)?;
    let _game = lab.playing("steamapps/common/Game/game.exe", 1_100.)?;
    let mut studio = lab.fresh()?;
    studio.until(2_000, |s| s.world.apps.iter().filter(|a| a.active).count() == 2)?;
    studio.change(Change::Group { group: Group::Chat, fader: group(0.25) });
    let time = lab.ear.until(700., SENT + db(0.25), Duration::from_secs(1))?;
    let moved = near("chat", lab.ear.level(700.), SENT + db(0.25))?;
    near("game", lab.ear.level(1_100.), SENT)?;
    // The window shows what one hears of a program, not what it sends.
    let shows = |s: &Studio, key: &str, wanted: f64| {
        s.levels.iter().any(|(k, peak)| k == key && (db(f64::from(*peak)) - wanted).abs() < 1.)
    };
    studio.send(rustudio_core::protocol::Request::Watch);
    studio.until(1_000, |s| shows(s, "discord.exe", SENT + db(0.25)) && shows(s, "game.exe", SENT))?;
    studio.change(Change::Balance(0.5));
    lab.ear.until(1_100., SENT + db(0.5), Duration::from_secs(1))?;
    near("chat with the balance", lab.ear.level(700.), SENT + db(0.25))?;
    studio.change(Change::Group { group: Group::Games, fader: Fader { muted: true, ..group(1.) } });
    std::thread::sleep(Duration::from_millis(200));
    let muted = silent("game", lab.ear.level(1_100.))?;
    Ok(format!("{moved} after {}, {muted}", ms(time)))
}

fn follows_the_mixer_of_windows(lab: &mut Lab) -> Outcome {
    let music = lab.playing("spotify.exe", 900.)?;
    let mut studio = lab.fresh()?;
    // A change made in the first seconds comes from the program itself, and is refused.
    lab.set_windows_volume(&music, 0.2);
    studio.pause(500);
    let level = lab.windows_volume(&music).ok_or("the program is missing")?;
    ensure((level.volume - 1.).abs() < 0.001, format!("{} right after the start", level.volume))?;
    studio.pause(5_000);
    lab.set_windows_volume(&music, 0.3);
    let own = |s: &Studio| s.settings.profile().mixer.app("spotify.exe").volume;
    let time = studio.until(2_000, |s| (own(s) - 0.3).abs() < 0.001)?;
    studio.change(Change::Group { group: Group::Media, fader: group(0.5) });
    lab.ear.until(900., SENT + db(0.15), Duration::from_secs(1))?;
    // Moved again while the group is at half: the program's own volume is what is left.
    lab.set_windows_volume(&music, 0.4);
    studio.until(2_000, |s| (own(s) - 0.8).abs() < 0.001)?;
    Ok(format!("known after {}", ms(time)))
}

fn sends_a_program_elsewhere(lab: &mut Lab) -> Outcome {
    let other = lab.other.clone().ok_or("needs a second output")?;
    let _music = lab.playing("spotify.exe", 900.)?;
    let mut studio = lab.fresh()?;
    let place = |s: &Studio| s.world.apps.iter().find(|a| a.key == "spotify.exe").map(|a| a.output.clone());
    ensure(place(&studio).as_ref() == Some(&lab.out.guid), "not on the default output at first")?;
    let elsewhere = Fader { output: Some(other.guid.clone()), ..Fader::default() };
    studio.change(Change::App { app: "spotify.exe".into(), fader: elsewhere });
    let time = studio.until(3_000, |s| place(s).as_ref() == Some(&other.guid))?;
    studio.change(Change::App { app: "spotify.exe".into(), fader: Fader::default() });
    let back = studio.until(3_000, |s| place(s).as_ref() == Some(&lab.out.guid))?;
    ensure(studio.settings.routed.is_empty(), "Windows still remembers the output")?;
    Ok(format!("there after {}, back after {}", ms(time), ms(back)))
}

fn changes_the_default_output(lab: &mut Lab) -> Outcome {
    let other = lab.other.clone().ok_or("needs a second output")?;
    let mut studio = lab.fresh()?;
    let is_default =
        |s: &Studio, guid: &str| s.world.default_device(Flow::Output).is_some_and(|d| d.guid == guid);
    studio.order(Order::UseDevice { guid: other.guid.clone(), calls_only: false });
    let time = studio.until(2_000, |s| is_default(s, &other.guid))?;
    let windows = lab.devices.default(Flow::Output, Role::Main).map_err(|e| e.to_string())?;
    ensure(windows.as_deref() == Some(&*other.id), "Windows has another one")?;
    studio.order(Order::UseDevice { guid: lab.out.guid.clone(), calls_only: false });
    studio.until(2_000, |s| is_default(s, &lab.out.guid))?;
    let level = |s: &Studio| s.world.device(&lab.out.guid).map_or(0., |d| d.volume);
    let before = level(&studio);
    studio.order(Order::DeviceVolume { guid: lab.out.guid.clone(), volume: 0.5 });
    studio.until(1_000, |s| (level(s) - 0.5).abs() < 0.01)?;
    studio.order(Order::DeviceVolume { guid: lab.out.guid.clone(), volume: before });
    studio.until(1_000, |s| (level(s) - before).abs() < 0.01)?;
    Ok(format!("changed after {}", ms(time)))
}

fn shapes_the_output(lab: &mut Lab) -> Outcome {
    let _low = lab.playing("discord.exe", 100.)?;
    let _middle = lab.playing("spotify.exe", 1_000.)?;
    let mut studio = lab.fresh()?;
    let installed = lab.manage(&mut studio, &lab.out.guid)?;
    // Programs may have to open the device again.
    lab.ear.until(100., SENT, Duration::from_secs(3))?;
    std::thread::sleep(Duration::from_millis(200));
    near("off", lab.ear.level(1_000.), SENT)?;
    let guid = lab.out.guid.clone();
    let bell = |hz: f32, gain: f32| Band { on: true, ..Band::new(Shape::Bell, hz, gain, 1.) };
    let mut output = Output { on: true, bands: vec![bell(1_000., 6.)], ..Output::default() };
    let change = |output: &Output| Change::Output { guid: guid.clone(), output: Box::new(output.clone()) };
    studio.change(change(&output));
    let time = lab.ear.until(100., SENT - 6., Duration::from_secs(1))?;
    std::thread::sleep(Duration::from_millis(100));
    // Six decibels more at 1 kHz, and as many less everywhere so that nothing clips.
    near("1 kHz", lab.ear.level(1_000.), SENT)?;
    near("100 Hz", lab.ear.level(100.), SENT - 6.)?;
    let correction = Correction { name: "Test".into(), bands: vec![bell(100., 6.)] };
    output.headphones = Some(correction);
    studio.change(change(&output));
    std::thread::sleep(Duration::from_millis(200));
    near("100 Hz corrected", lab.ear.level(100.), SENT)?;
    studio.change(change(&Output::default()));
    lab.ear.until(100., SENT, Duration::from_secs(1))?;
    Ok(format!("installed in {}, heard after {}", ms(installed), ms(time)))
}

fn shapes_the_voice(lab: &mut Lab) -> Outcome {
    let _voice = lab.playing("discord.exe", 1_000.)?;
    let mut studio = lab.fresh()?;
    let installed = lab.manage(&mut studio, &lab.mic.guid)?;
    let guid = lab.mic.guid.clone();
    let change = |params: VoiceParams| Change::Voice {
        guid: guid.clone(),
        voice: Box::new(Voice { params, ..Voice::default() }),
    };
    lab.ear.until(1_000., SENT, Duration::from_secs(3))?;
    let params = VoiceParams { on: true, gain: 6., ..VoiceParams::default() };
    studio.change(change(params));
    let time = lab.ear.until(1_000., SENT + 6., Duration::from_secs(1))?;
    near("gain", lab.ear.level(1_000.), SENT + 6.)?;
    let mute = |muted| Order::DeviceMuted { guid: guid.clone(), muted };
    studio.order(mute(true));
    std::thread::sleep(Duration::from_millis(200));
    silent("muted", lab.ear.level(1_000.))?;
    studio.order(mute(false));
    lab.ear.until(1_000., SENT + 6., Duration::from_secs(1))?;
    Ok(format!("installed in {}, heard after {}", ms(installed), ms(time)))
}

fn takes_over_an_effect_left_there(lab: &mut Lab) -> Outcome {
    let _voice = lab.playing("discord.exe", 1_000.)?;
    let mut studio = lab.fresh()?;
    lab.manage(&mut studio, &lab.mic.guid)?;
    let voice =
        Voice { params: VoiceParams { on: true, gain: 6., ..Default::default() }, ..Voice::default() };
    studio.change(Change::Voice { guid: lab.mic.guid.clone(), voice: Box::new(voice) });
    lab.ear.until(1_000., SENT + 6., Duration::from_secs(3))?;
    lab.quit(studio)?;
    // The settings are lost, the effect is not.
    let mut studio = lab.fresh()?;
    let time = studio.until(5_000, |s| {
        s.world.device(&lab.mic.guid).is_some_and(|d| d.effect == Effect::Ready)
            && s.settings.is_managed(&lab.mic.guid)
    })?;
    lab.ear.until(1_000., SENT, Duration::from_secs(2))?;
    Ok(format!("neutral again after {}", ms(time)))
}

fn plays_sounds(lab: &mut Lab) -> Outcome {
    let mut studio = lab.fresh()?;
    lab.manage(&mut studio, &lab.mic.guid)?;
    let pad = lab.tone_pad(1_000., SENT, 2.);
    studio.change(Change::AddPad(pad));
    let sounds = |volume, to_voice, voice_volume| Change::Sounds { volume, to_voice, voice_volume };
    // In the headphones only, which the cable brings back.
    studio.change(sounds(1., false, 0.));
    studio.order(Order::Play(1));
    let first = lab.ear.first_sound(SENT - 20.).ok_or("no sound")?;
    let headphones = near("headphones", lab.ear.level(1_000.), SENT)?;
    ensure(studio.until(500, |s| s.world.playing.len() == 1).is_ok(), "nobody says it plays")?;
    studio.until(3_000, |s| s.world.playing.is_empty())?;
    std::thread::sleep(Duration::from_millis(200));
    silent("after the end", lab.ear.level(1_000.))?;
    // In the voice only.
    studio.change(sounds(0., true, 0.5));
    studio.order(Order::Play(1));
    lab.ear.until(1_000., SENT + db(0.5), Duration::from_secs(1))?;
    lab.ear.cuts();
    let voice = near("voice", lab.ear.level(1_000.), SENT + db(0.5))?;
    let start = Instant::now();
    studio.order(Order::StopSounds);
    studio.until(1_000, |s| s.world.playing.is_empty())?;
    let stopped = start.elapsed();
    std::thread::sleep(Duration::from_millis(100));
    silent("stopped", lab.ear.level(1_000.))?;
    Ok(format!("{headphones} after {}, {voice}, stopped within {}", ms(first), ms(stopped)))
}

/// The cable makes the monitoring come back into the microphone, twice as low each time: the distance
/// between two echoes of a click is the real delay.
fn monitors(lab: &mut Lab) -> Outcome {
    let mut studio = lab.fresh()?;
    studio.change(Change::Monitor(Monitor { volume: 0.5 }));
    let click = |lab: &Lab| -> Result<Vec<f32>, String> {
        let player = Player::open(&lab.devices, Some(&lab.out.id), Options::default());
        let player = player.map_err(|e| e.to_string())?;
        player.start().map_err(|e| e.to_string())?;
        std::thread::sleep(Duration::from_millis(50));
        measure::click(&player).map_err(|e| e.to_string())?;
        Ok(lab.ear.listen(600))
    };
    let peaks = |sound: &[f32], level: f32| -> Vec<usize> {
        let mut found = Vec::new();
        let hold = (lab.ear.rate * 0.005) as usize;
        for (i, x) in sound.iter().enumerate() {
            if x.abs() > level && found.last().is_none_or(|last| i - last > hold) {
                found.push(i);
            }
        }
        found
    };
    ensure(peaks(&click(lab)?, 0.15).len() == 1, "the click comes back without the monitoring")?;
    studio.order(Order::Monitor(Some(lab.mic.guid.clone())));
    studio.until(3_000, |s| s.world.monitor.as_ref().is_some_and(|m| m.delay > 0.))?;
    studio.pause(3_000);
    let told = studio.world.monitor.as_ref().map_or(0., |m| m.delay);
    let echoes = peaks(&click(lab)?, 0.15);
    ensure(echoes.len() == 2, format!("{} echoes", echoes.len()))?;
    let delay = (echoes[1] - echoes[0]) as f64 / lab.ear.rate * 1_000.;
    studio.order(Order::Monitor(None));
    studio.until(1_000, |s| s.world.monitor.is_none())?;
    std::thread::sleep(Duration::from_millis(200));
    ensure(peaks(&click(lab)?, 0.15).len() == 1, "the monitoring goes on")?;
    Ok(format!("{delay:.1} ms through the cable, {told:.1} ms announced"))
}

fn key(code: u8, down: bool) {
    let input = KEYBDINPUT {
        wVk: VIRTUAL_KEY(code.into()),
        dwFlags: if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP },
        ..Default::default()
    };
    let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: input } };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}

fn press(codes: &[u8]) {
    codes.iter().for_each(|code| key(*code, true));
    std::thread::sleep(Duration::from_millis(30));
    codes.iter().rev().for_each(|code| key(*code, false));
}

fn hotkey(keys: &str, action: Action) -> Hotkey {
    Hotkey { keys: keys.parse().expect("a shortcut"), action }
}

fn push_to_talk(lab: &mut Lab) -> Outcome {
    let _voice = lab.playing("discord.exe", 1_000.)?;
    let mut studio = lab.fresh()?;
    let mut results = Vec::new();
    // First with the mute of Windows, unless this device ignores it, then with the effect.
    let mute = |muted| Order::DeviceMuted { guid: lab.mic.guid.clone(), muted };
    studio.order(mute(true));
    std::thread::sleep(Duration::from_millis(300));
    let obeys = lab.ear.level(1_000.) < SILENCE;
    studio.order(mute(false));
    for effect in [false, true] {
        if effect {
            lab.manage(&mut studio, &lab.mic.guid)?;
            lab.ear.until(1_000., SENT, Duration::from_secs(3))?;
        } else if !obeys {
            results.push("Windows cannot mute this device".to_owned());
            continue;
        }
        studio.change(Change::Hotkeys(vec![hotkey("F13", Action::PushToTalk)]));
        std::thread::sleep(Duration::from_millis(300));
        silent("closed", lab.ear.level(1_000.))?;
        ensure(studio.world.waiting_for_key, "the window does not know")?;
        key(0x7c, true);
        let opened = lab.ear.until(1_000., SENT, Duration::from_secs(1));
        key(0x7c, false);
        let start = Instant::now();
        let opened = opened?;
        while db(measure::amplitude(&lab.ear.listen(30), 1_000., lab.ear.rate)) > -60. {
            ensure(start.elapsed() < Duration::from_secs(2), "stays open")?;
        }
        let closed = start.elapsed();
        results.push(format!("open within {}, closed after {}", ms(opened), ms(closed)));
        studio.change(Change::Hotkeys(Vec::new()));
        lab.ear.until(1_000., SENT, Duration::from_secs(1))?;
    }
    Ok(results.join("; with the effect: "))
}

fn message_window() -> Option<HWND> {
    let window = unsafe { FindWindowW(w!("RustudioMessage"), None) }.ok()?;
    unsafe { IsWindowVisible(window) }.as_bool().then_some(window)
}

fn hears_shortcuts(lab: &mut Lab) -> Outcome {
    const CTRL: u8 = 0x11;
    const ALT: u8 = 0x12;
    let mut studio = lab.fresh()?;
    studio.change(Change::Hotkeys(vec![
        hotkey("Ctrl+Alt+F14", Action::MuteVoice),
        hotkey("Ctrl+Alt+F15", Action::GroupVolume(Group::Chat, -20)),
        hotkey("VolumeUp", Action::GroupVolume(Group::Chat, 10)),
        hotkey("F16", Action::Equalizer),
        hotkey("F17", Action::NextOutput),
        hotkey("Alt+F4", Action::StopSounds),
    ]));
    studio.pause(300);
    let muted = |s: &Studio| s.world.device(&lab.mic.guid).is_some_and(|d| d.muted);
    press(&[CTRL, ALT, 0x7d]);
    let time = studio.until(1_000, muted)?;
    studio.pause(300);
    let shown = message_window().is_some();
    press(&[CTRL, ALT, 0x7d]);
    studio.until(1_000, |s| !muted(s))?;
    let chat = |s: &Studio| s.settings.profile().mixer.group(Group::Chat).volume;
    press(&[CTRL, ALT, 0x7e]);
    studio.until(1_000, |s| (chat(s) - 0.8).abs() < 0.001)?;
    press(&[0xaf]);
    studio.until(1_000, |s| (chat(s) - 0.9).abs() < 0.001)?;
    let output = |s: &Studio| s.world.default_device(Flow::Output).map(|d| d.guid.clone());
    let before = output(&studio);
    if lab.other.is_some() {
        press(&[0x80]);
        studio.until(2_000, |s| output(s) != before)?;
        lab.set_default(&lab.out);
        studio.until(2_000, |s| output(s) == before)?;
    }
    ensure(shown, "no message on screen")?;
    studio.pause(2_200);
    ensure(message_window().is_none(), "the message stays on screen")?;
    let taken: Vec<String> = studio.world.taken.iter().map(ToString::to_string).collect();
    Ok(format!("done after {}, taken: {taken:?}", ms(time)))
}

/// A window that comes to the front, stays a while and leaves.
pub fn window(seconds: f64) {
    unsafe extern "system" fn message(
        window: HWND,
        code: u32,
        w: windows::Win32::Foundation::WPARAM,
        l: windows::Win32::Foundation::LPARAM,
    ) -> windows::Win32::Foundation::LRESULT {
        unsafe { DefWindowProcW(window, code, w, l) }
    }
    unsafe {
        let instance = GetModuleHandleW(None).expect("module").into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(message),
            hInstance: instance,
            lpszClassName: w!("RustudioBench"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let style = WS_OVERLAPPEDWINDOW | WS_VISIBLE;
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class.lpszClassName,
            w!("Bench"),
            style,
            100,
            100,
            500,
            300,
            None,
            None,
            Some(instance),
            None,
        );
        // Windows only lets the program that received the last key come to the front.
        press(&[0x87]);
        let _ = SetForegroundWindow(window.expect("window"));
        let end = Instant::now() + Duration::from_secs_f64(seconds);
        let mut news = MSG::default();
        while Instant::now() < end {
            while PeekMessageW(&mut news, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&news);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn follows_the_program_in_front(lab: &mut Lab) -> Outcome {
    let mut studio = lab.fresh()?;
    studio.change(Change::AddProfile { name: "Game".into(), color: 2 });
    let game = studio.settings.active;
    let edit = |apps: Vec<String>| Change::EditProfile {
        id: game,
        name: "Game".into(),
        color: 2,
        apps,
        output: None,
        input: None,
    };
    studio.change(edit(vec!["game.exe".into()]));
    studio.change(Change::UseProfile(1));
    let program = lab.start("steamapps/common/Game/game.exe", &["window", "60"]);
    let time = studio.until(3_000, |s| s.settings.active == game)?;
    drop(program);
    let back = studio.until(3_000, |s| s.settings.active == 1)?;
    // Refused by the person: the program does not insist.
    let _program = lab.start("steamapps/common/Game/game.exe", &["window", "60"]);
    studio.until(3_000, |s| s.settings.active == game)?;
    studio.change(Change::UseProfile(1));
    studio.pause(1_000);
    ensure(studio.settings.active == 1, "the profile comes back against the person's will")?;
    Ok(format!("called after {}, left after {}", ms(time), ms(back)))
}

fn saves_and_restores(lab: &mut Lab) -> Outcome {
    let mut studio = lab.fresh()?;
    let pad = lab.tone_pad(500., SENT, 0.5);
    studio.change(Change::AddPad(pad));
    studio.change(Change::Group { group: Group::Media, fader: group(0.4) });
    let file = lab.folder.join("backup.rustudio");
    studio.order(Order::Export(file.to_string_lossy().into_owned()));
    studio.until(3_000, |s| s.notices.contains(&Notice::Exported))?;
    let size = std::fs::metadata(&file).map_err(|e| e.to_string())?.len();
    let before = studio.settings.clone();
    // The same settings on a new computer.
    drop(studio);
    let mut studio = lab.fresh()?;
    studio.order(Order::Import(file.to_string_lossy().into_owned()));
    studio.until(3_000, |s| s.notices.contains(&Notice::Imported) && !s.settings.sounds.pads.is_empty())?;
    let mut sounds = studio.settings.sounds.clone();
    let sound = lab.settings().join("sounds").join(&sounds.pads[0].file);
    ensure(sound.exists(), "the sound is missing")?;
    // It gets another name, so as not to replace a sound already there.
    sounds.pads[0].file.clone_from(&before.sounds.pads[0].file);
    ensure(sounds == before.sounds, "sounds differ")?;
    ensure(studio.settings.profiles == before.profiles, "profiles differ")?;
    // And after a restart.
    lab.quit(studio)?;
    let studio = lab.start_agent()?;
    ensure(studio.settings.profile().mixer.group(Group::Media).volume == 0.4, "volume lost")?;
    Ok(format!("{} KB", size / 1024))
}

fn survives_a_device_leaving(lab: &mut Lab) -> Outcome {
    let mut studio = lab.fresh()?;
    lab.manage(&mut studio, &lab.out.guid)?;
    let output = Output { on: true, preamp: Some(-10.), ..Output::default() };
    studio.change(Change::Output { guid: lab.out.guid.clone(), output: Box::new(output) });
    if let Err(e) = lab.policy.set_visible(&lab.out.id, false) {
        return Err(format!("needs administrator rights: {e}"));
    }
    let gone = studio.until(3_000, |s| s.world.device(&lab.out.guid).is_none());
    std::thread::sleep(Duration::from_secs(1));
    lab.policy.set_visible(&lab.out.id, true).map_err(|e| e.to_string())?;
    let gone = gone?;
    let start = Instant::now();
    studio.until(5_000, |s| s.world.device(&lab.out.guid).is_some_and(|d| d.effect == Effect::Ready))?;
    lab.set_default(&lab.out);
    let _music = lab.start("music.exe", &["play", "default", "900", &SENT.to_string(), "3600"]);
    lab.ear.until(900., SENT - 10., Duration::from_secs(5))?;
    Ok(format!("gone after {}, sounds right {} after its return", ms(gone), ms(start.elapsed())))
}

fn survives_the_audio_service(lab: &mut Lab) -> Outcome {
    let mut studio = lab.fresh()?;
    lab.manage(&mut studio, &lab.mic.guid)?;
    let _chat = lab.playing("discord.exe", 700.)?;
    studio.change(Change::Group { group: Group::Chat, fader: group(0.5) });
    lab.ear.until(700., SENT + db(0.5), Duration::from_secs(1))?;
    let restart = Command::new("powershell")
        .args(["-NoProfile", "-Command", "Restart-Service audiosrv -Force -ErrorAction Stop"])
        .creation_flags(NO_WINDOW)
        .status();
    ensure(restart.is_ok_and(|s| s.success()), "needs administrator rights")?;
    let start = Instant::now();
    lab.ear.until(700., SENT + db(0.5), Duration::from_secs(20))?;
    let heard = start.elapsed();
    studio.change(Change::Group { group: Group::Chat, fader: group(0.25) });
    let start = Instant::now();
    lab.ear.until(700., SENT + db(0.25), Duration::from_secs(90))?;
    let obeys = start.elapsed();
    let voice =
        Voice { params: VoiceParams { on: true, gain: 6., ..Default::default() }, ..Voice::default() };
    studio.change(Change::Voice { guid: lab.mic.guid.clone(), voice: Box::new(voice) });
    lab.ear.until(700., SENT + db(0.25) + 6., Duration::from_secs(5))?;
    Ok(format!("sound after {}, in charge {} later", ms(heard), ms(obeys)))
}

fn rests(lab: &mut Lab) -> Outcome {
    let _chat = lab.playing("discord.exe", 700.)?;
    let _music = lab.playing("spotify.exe", 900.)?;
    let mut studio = lab.fresh()?;
    let agent = lab.agent.as_ref().ok_or("no agent")?.0.id();
    studio.pause(3_000);
    let alone = usage::of(agent, Duration::from_secs(15));
    let end = Instant::now() + Duration::from_secs(17);
    let watched = std::thread::spawn(move || usage::of(agent, Duration::from_secs(15)));
    let mut count = 0;
    while Instant::now() < end {
        studio.send(rustudio_core::protocol::Request::Watch);
        studio.pause(1_000);
        count += usize::from(!studio.levels.is_empty());
    }
    let watched = watched.join().map_err(|_| "no measure")?;
    ensure(count > 10, "no levels")?;
    Ok(format!(
        "{:.3} % of a core, {:.1} MB; {:.2} % while a window shows the levels",
        alone.load, alone.private, watched.load
    ))
}

type Scenario = (&'static str, fn(&mut Lab) -> Outcome);

const SCENARIOS: [Scenario; 18] = [
    ("starts and quits", starts_and_quits),
    ("keeps the volumes of Windows", keeps_the_volumes_of_windows),
    ("moves, mutes and balances groups", moves_mutes_and_balances_groups),
    ("follows the mixer of Windows", follows_the_mixer_of_windows),
    ("sends a program elsewhere", sends_a_program_elsewhere),
    ("changes the default output", changes_the_default_output),
    ("shapes the output", shapes_the_output),
    ("shapes the voice", shapes_the_voice),
    ("takes over an effect left there", takes_over_an_effect_left_there),
    ("plays sounds", plays_sounds),
    ("monitors", monitors),
    ("push to talk", push_to_talk),
    ("hears shortcuts", hears_shortcuts),
    ("follows the program in front", follows_the_program_in_front),
    ("saves and restores", saves_and_restores),
    ("survives a device leaving", survives_a_device_leaving),
    ("survives the audio service", survives_the_audio_service),
    ("rests", rests),
];

/// Runs the scenarios whose name contains one of these texts, or all of them. Returns how many failed.
pub fn run(out: &str, input: &str, program: &str, only: &[String]) -> i32 {
    let _com = Com::new();
    let devices = Devices::new().expect("devices");
    let policy = Policy::new().expect("settings of Windows");
    let (out, mic) = (find(&devices, Flow::Output, out), find(&devices, Flow::Input, input));
    let others = devices.list(Flow::Output).expect("outputs");
    let before = [Flow::Output, Flow::Input].map(|flow| devices.default(flow, Role::Main).ok().flatten());
    let folder = std::env::temp_dir().join(format!("rustudio-live-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    let ear = Ear::open(&mic.id);
    let mut lab = Lab {
        other: others.into_iter().find(|d| d.id != out.id),
        devices,
        policy,
        out,
        mic,
        ear,
        program: Path::new(program).to_owned(),
        folder,
        agent: None,
    };
    let mut failed = 0;
    for (name, scenario) in SCENARIOS {
        if !only.is_empty() && !only.iter().any(|text| name.contains(text.as_str())) {
            continue;
        }
        lab.tidy();
        let start = Instant::now();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| scenario(&mut lab)));
        let outcome = outcome.unwrap_or_else(|_| Err("fault".into()));
        lab.agent = None;
        let seconds = start.elapsed().as_secs_f64();
        match outcome {
            Ok(text) => println!("ok    {name} ({seconds:.1} s): {text}"),
            Err(text) => {
                failed += 1;
                println!("FAIL  {name} ({seconds:.1} s): {text}");
                let journal = std::fs::read_to_string(lab.settings().join("agent.log")).unwrap_or_default();
                journal.lines().for_each(|line| println!("      | {line}"));
            }
        }
    }
    lab.tidy();
    for id in before.iter().flatten() {
        for role in [Role::Main, Role::Calls] {
            let _ = lab.policy.set_default(id, role);
        }
    }
    let _ = std::fs::remove_dir_all(&lab.folder);
    println!("{failed} failed");
    failed
}
