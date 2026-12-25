//! « Why do I hear nothing? » Looks for everything that keeps the sound from going where one expects
//! it, and for the way out.

use crate::protocol::{Change, Device, Effect, Order, World};
use crate::settings::{Action, Fader, Group, Output, Settings};
use crate::{apps, t, tf};
use Weight::{Chosen, Serious, Surprise};
use rustudio_dsp::Flow;

/// Where something has been found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Output,
    Microphone,
    Programs,
    Effects,
    Shortcuts,
    Windows,
}

impl Area {
    pub const ALL: [Self; 6] =
        [Self::Output, Self::Microphone, Self::Programs, Self::Effects, Self::Shortcuts, Self::Windows];
}

/// What one click does about it.
#[derive(Clone, Debug, PartialEq)]
pub enum Remedy {
    Order(Order),
    Change(Change),
    /// A page of the settings of Windows.
    Windows(&'static str),
    /// Page of the shortcuts.
    Shortcuts,
    /// Page where Rustudio is downloaded.
    Download,
}

/// How much something matters, the worst first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weight {
    /// Something is stopped.
    Serious,
    /// Nobody decided this in Rustudio: it may be a surprise.
    Surprise,
    /// The person has chosen it here. Worth knowing, never a warning.
    Chosen,
}

/// What a person comes to complain about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    HearNothing,
    NobodyHears,
    BadSound,
}

impl Problem {
    pub const ALL: [Self; 3] = [Self::HearNothing, Self::NobodyHears, Self::BadSound];

    /// Whether this may be the cause.
    pub fn may_come_from(self, finding: &Finding) -> bool {
        let spoils = matches!(
            finding.key,
            "output-lopsided" | "output-side" | "bluetooth-microphone" | "lowered-during-calls"
        );
        match self {
            Self::BadSound => spoils || finding.area == Area::Effects,
            _ if spoils => false,
            Self::HearNothing => matches!(finding.area, Area::Output | Area::Programs),
            Self::NobodyHears => matches!(finding.area, Area::Microphone | Area::Shortcuts),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub area: Area,
    /// Name for a report: the same in every language.
    pub key: &'static str,
    pub weight: Weight,
    pub title: String,
    pub words: String,
    pub remedy: Option<(String, Remedy)>,
}

impl Finding {
    /// What to remember when the person says that this is meant.
    pub fn is_meant(&self, world: &World, settings: &Settings) -> Option<Change> {
        let flow = match self.key {
            "calls-elsewhere" => Flow::Output,
            "calls-microphone" => Flow::Input,
            _ => return None,
        };
        calls_apart(world, settings, flow).map(|d| Change::ExpectCalls(d.guid.clone()))
    }
}

/// Under this, a volume is a silence.
const SILENCE: f32 = 0.03;

pub fn examine(world: &World, settings: &Settings) -> Vec<Finding> {
    let mut all = Vec::new();
    look_at_output(world, settings, &mut all);
    look_at_microphone(world, settings, &mut all);
    look_at_programs(world, settings, &mut all);
    look_at_effects(world, settings, &mut all);
    if !world.taken.is_empty() {
        let keys: Vec<String> = world.taken.iter().map(ToString::to_string).collect();
        all.push(Finding {
            area: Area::Shortcuts,
            key: "keys-taken",
            weight: Surprise,
            title: t("Another program already uses these keys").into(),
            words: keys.join(", "),
            remedy: Some((t("Change them").into(), Remedy::Shortcuts)),
        });
    }
    if world.lowers_during_calls {
        all.push(Finding {
            area: Area::Windows,
            key: "lowered-during-calls",
            weight: Surprise,
            title: t("Windows lowers the other sounds during calls").into(),
            words: t("As soon as a program opens a call, games and music become much quieter.").into(),
            remedy: Some((t("Never lower them").into(), Remedy::Order(Order::KeepVolumes))),
        });
    }
    all.sort_by_key(|f| f.weight);
    all
}

/// The device a person most likely wants instead: a real one, and not that one.
fn other(world: &World, flow: Flow, not: &str) -> Option<(String, Remedy)> {
    let real = world.of(flow).filter(|d| d.guid != not && !d.virtual_cable);
    real.min_by_key(|d| d.bluetooth).map(|d| use_device(d, false))
}

fn use_device(device: &Device, calls_only: bool) -> (String, Remedy) {
    let words = if calls_only { t("Use “{}” for calls too") } else { t("Use “{}”") };
    let order = Order::UseDevice { guid: device.guid.clone(), calls_only };
    (tf(words, &[&device.name]), Remedy::Order(order))
}

/// Device Windows gives to calls, when it is not the usual one and nobody has asked for that here.
fn calls_apart<'a>(world: &'a World, settings: &Settings, flow: Flow) -> Option<&'a Device> {
    let device = world.of(flow).find(|d| d.default_calls && !d.default)?;
    let chat = settings.profile().mixer.group(Group::Chat).output;
    let wanted = settings.for_calls.contains(&device.guid) || chat.as_ref() == Some(&device.guid);
    (!wanted).then_some(device)
}

fn look_at_output(world: &World, settings: &Settings, all: &mut Vec<Finding>) {
    let mut add = |key, weight, title: String, words: String, remedy| {
        all.push(Finding { area: Area::Output, key, weight, title, words, remedy });
    };
    let Some(device) = world.default_device(Flow::Output) else {
        let title = t("No sound output is connected").into();
        let words = t("Plug in headphones or speakers, or turn them back on in Windows.").into();
        let remedy = (t("Sound settings").into(), Remedy::Windows("ms-settings:sound"));
        return add("no-output", Serious, title, words, Some(remedy));
    };
    let guid = device.guid.clone();
    if device.virtual_cable {
        add(
            "virtual-output",
            Serious,
            t("The sound goes into a virtual cable").into(),
            tf(
                "What plays on “{}” only reaches your ears if another program brings it there.",
                &[&device.name],
            ),
            other(world, Flow::Output, &guid),
        );
    }
    if device.muted {
        add(
            "output-muted",
            Serious,
            tf("“{}” is muted", &[&device.name]),
            t("Nothing comes out of it.").into(),
            Some((
                t("Turn the sound back on").into(),
                Remedy::Order(Order::DeviceMuted { guid: guid.clone(), muted: false }),
            )),
        );
    } else if device.volume < SILENCE {
        add(
            "output-low",
            Serious,
            tf("The volume of “{}” is almost at zero", &[&device.name]),
            t("Nothing can be heard at that level.").into(),
            Some((
                t("Set it to 30%").into(),
                Remedy::Order(Order::DeviceVolume { guid: guid.clone(), volume: 0.3 }),
            )),
        );
    }
    let output = settings.output(&guid);
    if device.lopsided {
        add(
            "output-lopsided",
            Serious,
            t("One side is louder than the other").into(),
            t("Windows does not give both ears the same volume.").into(),
            Some((t("Same volume on both sides").into(), Remedy::Order(Order::Center(guid.clone())))),
        );
    } else if output.on && settings.is_managed(&guid) && output.balance.abs() > 0.8 {
        let output = Output { balance: 0., ..output };
        add(
            "output-side",
            Serious,
            t("Only one side can be heard").into(),
            tf("The balance of “{}” is almost all the way to one side.", &[&device.name]),
            Some((
                t("Back to the middle").into(),
                Remedy::Change(Change::Output { guid: guid.clone(), output: Box::new(output) }),
            )),
        );
    }
    if let Some(calls) = calls_apart(world, settings, Flow::Output) {
        add(
            "calls-elsewhere",
            Surprise,
            t("Voices play somewhere else").into(),
            tf("Windows sends calls to “{}”, and everything else to “{}”.", &[&calls.name, &device.name]),
            Some(use_device(device, true)),
        );
    }
}

fn look_at_microphone(world: &World, settings: &Settings, all: &mut Vec<Finding>) {
    let mut add = |key, weight, title: String, words: String, remedy| {
        all.push(Finding { area: Area::Microphone, key, weight, title, words, remedy });
    };
    if world.microphone_denied {
        add(
            "microphone-denied",
            Serious,
            t("Windows keeps programs away from the microphone").into(),
            t("They receive silence, without being told. Allow desktop programs to use it.").into(),
            Some((t("Open the setting").into(), Remedy::Windows("ms-settings:privacy-microphone"))),
        );
    }
    let Some(device) = world.default_device(Flow::Input) else { return };
    let guid = device.guid.clone();
    if device.virtual_cable {
        add(
            "virtual-microphone",
            Surprise,
            t("Your microphone is a virtual cable").into(),
            tf("People only hear what another program sends into “{}”.", &[&device.name]),
            other(world, Flow::Input, &guid),
        );
    }
    if device.muted {
        add(
            "microphone-muted",
            Serious,
            t("Your microphone is muted").into(),
            t("Nobody hears you.").into(),
            Some((
                t("Turn it back on").into(),
                Remedy::Order(Order::DeviceMuted { guid: guid.clone(), muted: false }),
            )),
        );
    } else if world.waiting_for_key {
        let hotkey = settings.hotkeys.iter().find(|h| h.action == Action::PushToTalk);
        let keys = hotkey.map(|h| h.keys.to_string()).unwrap_or_default();
        add(
            "waiting-for-key",
            Chosen,
            t("Your microphone waits for its key").into(),
            tf("It only opens while you hold {}.", &[&keys]),
            Some((t("Change it").into(), Remedy::Shortcuts)),
        );
    }
    if device.volume < SILENCE {
        add(
            "microphone-low",
            Serious,
            t("The volume of your microphone is almost at zero").into(),
            t("Even a loud voice does not get through.").into(),
            Some((
                t("Set it to 80%").into(),
                Remedy::Order(Order::DeviceVolume { guid: guid.clone(), volume: 0.8 }),
            )),
        );
    }
    if let Some(calls) = calls_apart(world, settings, Flow::Input) {
        add(
            "calls-microphone",
            Surprise,
            t("Calls use another microphone").into(),
            tf("Windows gives them “{}”, and “{}” to everything else.", &[&calls.name, &device.name]),
            Some(use_device(device, true)),
        );
    }
    let headset = world.default_device(Flow::Output).is_some_and(|d| d.bluetooth);
    if device.bluetooth && headset {
        let better = world.of(Flow::Input).find(|d| !d.bluetooth && !d.virtual_cable);
        add(
            "bluetooth-microphone",
            Surprise,
            t("This Bluetooth microphone spoils the sound of your headphones").into(),
            t("As soon as a program opens it, Windows plays everything in telephone quality.").into(),
            better.map(|d| use_device(d, false)),
        );
    }
}

/// A program or a family that is silent, or that plays elsewhere.
fn look_at_programs(world: &World, settings: &Settings, all: &mut Vec<Finding>) {
    let mut add = |key, weight, title: String, words: String, remedy| {
        all.push(Finding { area: Area::Programs, key, weight, title, words, remedy });
    };
    let mixer = &settings.profile().mixer;
    let playing = |group| world.apps.iter().any(|a| a.active && a.group == group);
    let is_silent = |f: &Fader| f.muted || f.volume < SILENCE;
    for group in Group::ALL {
        let fader = mixer.group(group);
        if is_silent(&fader) {
            let volume = if fader.volume < SILENCE { 1. } else { fader.volume };
            let words = t("Every program of this family is silent, whatever its own volume.").into();
            let title =
                if fader.muted { t("“{}” is muted in the mixer") } else { t("“{}” is at zero") };
            let change = Change::Group { group, fader: Fader { volume, muted: false, ..fader } };
            let remedy = (t("Turn the sound back on").into(), Remedy::Change(change));
            add(
                "family-silent",
                if playing(group) { Serious } else { Chosen },
                tf(title, &[&t(group.name())]),
                words,
                Some(remedy),
            );
        }
    }
    for (side, silent) in [(1., Group::Games), (-1., Group::Chat)] {
        if mixer.balance * side > 1. - SILENCE {
            add(
                "balance-at-the-end",
                if playing(silent) { Serious } else { Chosen },
                tf("The balance leaves nothing for “{}”", &[&t(silent.name())]),
                t("It is all the way to the other side.").into(),
                Some((t("Back to the middle").into(), Remedy::Change(Change::Balance(0.)))),
            );
        }
    }
    let default = world.default_device(Flow::Output);
    for app in world.apps.iter().filter(|a| a.active && a.key != apps::SYSTEM) {
        let fader = mixer.app(&app.key);
        if is_silent(&fader) {
            let volume = if fader.volume < SILENCE { 1. } else { fader.volume };
            let change =
                Change::App { app: app.key.clone(), fader: Fader { volume, muted: false, ..fader.clone() } };
            add(
                "program-silent",
                Serious,
                tf("“{}” plays, but you have silenced it", &[&app.name]),
                t("Its own volume is at zero, or muted.").into(),
                Some((t("Turn the sound back on").into(), Remedy::Change(change))),
            );
        }
        let (Some(default), Some(output)) = (default, world.device(&app.output)) else { continue };
        if output.guid == default.guid {
            continue;
        }
        let chosen = || tf("“{}” plays on “{}”, as you chose", &[&app.name, &output.name]);
        let family = mixer.group(app.group);
        let words = tf("The other programs play on “{}”.", &[&default.name]);
        let back = tf("Bring it back to “{}”", &[&default.name]);
        if fader.output.is_some() {
            let change = Change::App { app: app.key.clone(), fader: Fader { output: None, ..fader } };
            add("program-elsewhere", Chosen, chosen(), words, Some((back, Remedy::Change(change))));
        } else if family.output.is_some() {
            let change = Change::Group { group: app.group, fader: Fader { output: None, ..family } };
            let words = tf("You have sent the whole family “{}” there.", &[&t(app.group.name())]);
            add("family-elsewhere", Chosen, chosen(), words, Some((back, Remedy::Change(change))));
        } else {
            let words =
                t("It has been chosen in the program itself, or in the volume mixer of Windows.").into();
            let title = tf("“{}” plays on “{}”", &[&app.name, &output.name]);
            let remedy = (t("Volume mixer").into(), Remedy::Windows("ms-settings:apps-volume"));
            add("program-elsewhere", Surprise, title, words, Some(remedy));
        }
    }
}

fn look_at_effects(world: &World, settings: &Settings, all: &mut Vec<Finding>) {
    let mut add = |key, weight, title: String, words: String, remedy| {
        all.push(Finding { area: Area::Effects, key, weight, title, words, remedy });
    };
    let repair = || Some((t("Repair").into(), Remedy::Order(Order::Repair)));
    if world.no_engine {
        add(
            "no-service",
            Serious,
            t("The service of Rustudio is missing").into(),
            t("Without it, no effect can be installed or repaired. Install Rustudio again: your settings stay.")
                .into(),
            Some((t("Download").into(), Remedy::Download)),
        );
    }
    for device in &world.devices {
        match &device.effect {
            Effect::Broken => add(
                "effect-broken",
                Serious,
                tf("Your settings are not heard on “{}”", &[&device.name]),
                t("Windows does not run the effect of this device any more.").into(),
                repair(),
            ),
            Effect::Failed(failure) => {
                let title = tf("The effect could not be installed on “{}”", &[&device.name]);
                add("effect-failed", Serious, title, failure.message(), repair());
            }
            _ => {}
        }
        if device.equalizer_apo && settings.is_managed(&device.guid) {
            add(
                "equalizer-apo",
                Surprise,
                tf("Equalizer APO also works on “{}”", &[&device.name]),
                t("Both settings add up. Remove this device in its Configurator to keep only one.").into(),
                None,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{App, Failure};
    use crate::settings::{Hotkey, Known};

    fn device(guid: &str, output: bool, default: bool) -> Device {
        Device {
            guid: guid.into(),
            output,
            name: guid.to_uppercase(),
            default,
            default_calls: default,
            volume: 0.5,
            ..Device::default()
        }
    }

    fn healthy() -> (World, Settings) {
        let devices = vec![
            device("phones", true, true),
            device("speakers", true, false),
            device("mic", false, true),
            device("webcam", false, false),
        ];
        let app = |key: &str, group| App {
            key: key.into(),
            name: key.into(),
            group,
            active: true,
            output: "phones".into(),
            ..App::default()
        };
        let apps = vec![app("game.exe", Group::Games), app("chat.exe", Group::Chat)];
        let mut settings = Settings::default();
        for (guid, flow) in [("phones", Flow::Output), ("mic", Flow::Input)] {
            let known = Known { flow, name: guid.into(), adapter: String::new(), managed: true };
            settings.devices.insert(guid.into(), known);
        }
        (World { devices, apps, ..World::default() }, settings)
    }

    fn keys(world: &World, settings: &Settings) -> Vec<&'static str> {
        examine(world, settings).iter().map(|f| f.key).collect()
    }

    /// Applies the remedy of a finding when it is a change of the settings.
    fn cured(world: &World, settings: &Settings, key: &str) -> Settings {
        let mut settings = settings.clone();
        let finding = examine(world, &settings).into_iter().find(|f| f.key == key).unwrap();
        let Some((_, Remedy::Change(change))) = finding.remedy else { panic!("{key}") };
        change.apply(&mut settings);
        settings
    }

    #[test]
    fn a_healthy_computer_has_nothing_to_declare() {
        let (world, settings) = healthy();
        assert!(examine(&world, &settings).is_empty());
        // Neither does a computer without a microphone.
        let without: Vec<Device> = world.devices.iter().filter(|d| d.output).cloned().collect();
        assert!(examine(&World { devices: without, ..world }, &settings).is_empty());
    }

    #[test]
    fn every_silence_of_a_device_is_found() {
        let (healthy_world, settings) = healthy();
        type Break = fn(&mut World);
        let cases: [(Break, &str); 13] = [
            (|w| w.devices.retain(|d| !d.output), "no-output"),
            (|w| w.devices[0].muted = true, "output-muted"),
            (|w| w.devices[0].volume = 0.01, "output-low"),
            (|w| w.devices[0].lopsided = true, "output-lopsided"),
            (|w| w.devices[0].virtual_cable = true, "virtual-output"),
            (|w| (w.devices[0].default_calls, w.devices[1].default_calls) = (false, true), "calls-elsewhere"),
            (|w| w.devices[2].muted = true, "microphone-muted"),
            (|w| w.devices[2].volume = 0., "microphone-low"),
            (|w| w.microphone_denied = true, "microphone-denied"),
            (|w| w.devices[2].virtual_cable = true, "virtual-microphone"),
            (
                |w| (w.devices[2].default_calls, w.devices[3].default_calls) = (false, true),
                "calls-microphone",
            ),
            (|w| (w.devices[0].bluetooth, w.devices[2].bluetooth) = (true, true), "bluetooth-microphone"),
            (|w| w.lowers_during_calls = true, "lowered-during-calls"),
        ];
        for (break_it, key) in cases {
            let mut world = healthy_world.clone();
            break_it(&mut world);
            assert_eq!(keys(&world, &settings), [key]);
            let found = examine(&world, &settings).remove(0);
            assert!(found.remedy.is_some(), "{key}");
            let problems = Problem::ALL.into_iter().filter(|p| p.may_come_from(&found)).count();
            assert_eq!(problems, 1, "{key} answers one complaint");
        }
    }

    #[test]
    fn another_device_is_a_real_one() {
        let (mut world, settings) = healthy();
        (world.devices[0].virtual_cable, world.devices[1].bluetooth) = (true, true);
        let remedy = |world: &World| examine(world, &settings)[0].remedy.clone().map(|(_, r)| r);
        let wanted = |guid: &str| Remedy::Order(Order::UseDevice { guid: guid.into(), calls_only: false });
        assert_eq!(remedy(&world), Some(wanted("speakers")));
        world.devices.push(device("screen", true, false));
        assert_eq!(remedy(&world), Some(wanted("screen")), "rather than a Bluetooth one");
        world.devices.retain(|d| !matches!(d.guid.as_str(), "screen" | "speakers"));
        assert_eq!(remedy(&world), None);
    }

    #[test]
    fn a_silence_of_the_mixer_is_found_and_cured() {
        let (world, mut settings) = healthy();
        let mute = Fader { muted: true, ..Fader::default() };
        Change::Group { group: Group::Games, fader: mute.clone() }.apply(&mut settings);
        Change::Group { group: Group::Media, fader: Fader { volume: 0., ..Fader::default() } }
            .apply(&mut settings);
        let found = examine(&world, &settings);
        let seen: Vec<_> = found.iter().map(|f| (f.key, f.weight)).collect();
        assert_eq!(
            seen,
            [("family-silent", Serious), ("family-silent", Chosen)],
            "nothing plays in the second"
        );
        let cured_once = cured(&world, &settings, "family-silent");
        assert_eq!(keys(&world, &cured(&world, &cured_once, "family-silent")), [""; 0]);

        let (_, mut settings) = healthy();
        Change::App { app: "chat.exe".into(), fader: mute }.apply(&mut settings);
        assert_eq!(keys(&world, &settings), ["program-silent"]);
        assert!(examine(&world, &cured(&world, &settings, "program-silent")).is_empty());

        let (_, mut settings) = healthy();
        for (balance, name) in [(1., "Games"), (-1., "Chat")] {
            Change::Balance(balance).apply(&mut settings);
            assert!(examine(&world, &settings)[0].title.contains(name));
            assert!(examine(&world, &cured(&world, &settings, "balance-at-the-end")).is_empty());
        }

        let (_, mut settings) = healthy();
        let output = Output { on: true, balance: -1., ..Output::default() };
        Change::Output { guid: "phones".into(), output: Box::new(output) }.apply(&mut settings);
        assert_eq!(keys(&world, &settings), ["output-side"]);
        assert!(examine(&world, &cured(&world, &settings, "output-side")).is_empty());
    }

    #[test]
    fn a_program_that_plays_elsewhere_comes_back() {
        let (mut world, mut settings) = healthy();
        world.apps[0].output = "speakers".into();
        let found = examine(&world, &settings);
        assert!(matches!(found[0].remedy, Some((_, Remedy::Windows(_)))), "not our doing");
        let sent = Fader { output: Some("speakers".into()), volume: 0.4, muted: false };
        Change::Group { group: Group::Games, fader: sent.clone() }.apply(&mut settings);
        assert_eq!(examine(&world, &settings)[0].weight, Chosen, "never a warning about a choice");
        let cured_family = cured(&world, &settings, "family-elsewhere");
        assert_eq!(cured_family.profile().mixer.group(Group::Games), Fader { output: None, ..sent.clone() });
        Change::App { app: "game.exe".into(), fader: sent.clone() }.apply(&mut settings);
        let cured_app = cured(&world, &settings, "program-elsewhere");
        assert_eq!(cured_app.profile().mixer.app("game.exe"), Fader { output: None, ..sent });
        // An output that has just left is no longer the place where it plays.
        world.devices.retain(|d| d.guid != "speakers");
        assert!(examine(&world, &settings).is_empty());
    }

    #[test]
    fn a_device_kept_for_calls_is_no_longer_a_surprise() {
        let (mut world, mut settings) = healthy();
        (world.devices[0].default_calls, world.devices[1].default_calls) = (false, true);
        let meant = examine(&world, &settings)[0].is_meant(&world, &settings).unwrap();
        let sent = Fader { output: Some("speakers".into()), ..Fader::default() };
        let mut family = settings.clone();
        Change::Group { group: Group::Chat, fader: sent }.apply(&mut family);
        assert!(examine(&world, &family).is_empty(), "the voices were sent there on purpose");
        meant.apply(&mut settings);
        assert!(examine(&world, &settings).is_empty());
        (world.devices[1].default_calls, world.devices[2].default_calls) = (false, false);
        world.devices[3].default_calls = true;
        assert_eq!(keys(&world, &settings), ["calls-microphone"], "another device is another question");
    }

    #[test]
    fn effects_and_shortcuts_are_checked() {
        let (mut world, mut settings) = healthy();
        world.no_engine = true;
        world.devices[0].effect = Effect::Broken;
        world.devices[2].effect = Effect::Failed(Failure::NotLoaded);
        world.devices[2].equalizer_apo = true;
        world.devices[3].equalizer_apo = true;
        world.taken = vec!["F5".parse().unwrap()];
        world.waiting_for_key = true;
        settings.hotkeys.push(Hotkey { keys: "Ctrl+F6".parse().unwrap(), action: Action::PushToTalk });
        let found = examine(&world, &settings);
        let keys: Vec<_> = found.iter().map(|f| f.key).collect();
        let effects = ["no-service", "effect-broken", "effect-failed", "equalizer-apo"];
        assert_eq!(keys, [effects.as_slice(), &["keys-taken", "waiting-for-key"]].concat());
        assert!(found[5].words.contains("Ctrl+F6") && found[4].words == "F5");
        assert_eq!(found[2].words, Failure::NotLoaded.message());
    }
}
