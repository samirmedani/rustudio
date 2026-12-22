//! What shortcuts do, and the short message that says so.

use crate::desk::Command;
use crate::overlay::Notice;
use crate::studio::{Studio, profile_name};
use rustudio_audio::Flow;
use rustudio_core::protocol::{Change, is_dark};
use rustudio_core::settings::Action;
use rustudio_core::{devices, look, t, text};
use rustudio_system::user;

fn percent(value: f32) -> String {
    let space = if text::is_french() { "\u{202f}" } else { "" };
    format!("{}{space}%", (value * 100.).round())
}

impl Studio {
    pub fn act(&mut self, action: Action) {
        match action {
            Action::MuteVoice => self.mute_voice(),
            Action::GroupVolume(group, step) => {
                let mut fader = self.settings.profile().mixer.group(group);
                fader.volume = (fader.volume + f32::from(step) / 100.).clamp(0., 1.);
                // Turning the volume up means wanting to hear.
                fader.muted &= step < 0;
                let (volume, muted) = (fader.volume, fader.muted);
                self.change(Change::Group { group, fader });
                let detail = if muted { t("Muted").to_owned() } else { percent(volume) };
                self.show(t(group.name()), &detail, Some(volume), look::group(group));
            }
            Action::MuteGroup(group) => {
                let mut fader = self.settings.profile().mixer.group(group);
                fader.muted = !fader.muted;
                let (volume, muted) = (fader.volume, fader.muted);
                self.change(Change::Group { group, fader });
                let detail = if muted { t("Muted").to_owned() } else { percent(volume) };
                self.show(
                    t(group.name()),
                    &detail,
                    Some(if muted { 0. } else { volume }),
                    look::group(group),
                );
            }
            Action::Balance(step) => {
                let balance = self.settings.profile().mixer.balance + f32::from(step) / 100.;
                // Easy to find the middle again.
                let balance = if balance.abs() < 0.005 { 0. } else { balance.clamp(-1., 1.) };
                self.change(Change::Balance(balance));
                let (title, color) = match balance {
                    b if b < 0. => (t("More game"), look::RUST),
                    b if b > 0. => (t("More chat"), look::VERDIGRIS),
                    _ => (t("Balanced"), look::STEEL),
                };
                self.show(title, &percent(balance.abs()), Some((balance + 1.) / 2.), color);
            }
            Action::PlayPad(id) => self.play(id),
            Action::StopSounds => self.board.stop(),
            Action::Profile(id) => self.change_profile(id),
            Action::NextOutput => self.next_output(),
            Action::Equalizer => self.toggle_equalizer(),
            Action::Monitor => {
                let guid = match self.monitored() {
                    Some(_) => None,
                    None => self.devices.default(Flow::Input).map(|d| d.guid.clone()),
                };
                let on = guid.is_some();
                self.listen_to(guid);
                self.show_switch(t("Monitoring"), on);
            }
            Action::Open => self.open_window(),
            Action::PushToTalk | Action::PushToMute => {}
        }
    }

    fn mute_voice(&mut self) {
        let microphones = self.devices.microphones();
        if microphones.is_empty() {
            return;
        }
        let muted = !self.is_muted();
        for guid in microphones {
            self.devices.set_muted(&guid, muted);
        }
        self.apply();
        let (detail, color) = if muted { (t("Muted"), look::RUST) } else { (t("On"), look::VERDIGRIS) };
        self.show(t("Microphone"), detail, None, color);
    }

    fn change_profile(&mut self, id: u32) {
        if self.settings.active != id {
            self.change(Change::UseProfile(id));
        }
        self.show_profile();
    }

    pub fn show_profile(&self) {
        let profile = self.settings.profile();
        self.show(&profile_name(&profile.name), t("Profile"), None, look::color(profile.color));
    }

    fn next_output(&mut self) {
        let outputs: Vec<&str> = self.devices.of(Flow::Output).map(|d| d.guid.as_str()).collect();
        let Some(next) = devices::next(&self.settings.ranking, &outputs) else { return };
        let name = self.devices.find(&next).map(|d| devices::title(&d.name, &d.adapter).0);
        match self.devices.choose(&next, false) {
            Ok(()) => self.show(&name.unwrap_or_default(), t("Output"), None, look::BRASS),
            Err(failure) => self.fail(failure),
        }
    }

    fn toggle_equalizer(&mut self) {
        let Some(guid) = self.devices.default(Flow::Output).map(|d| d.guid.clone()) else { return };
        if !self.settings.is_managed(&guid) {
            return self.show(t("Equalizer"), t("Not installed on this output"), None, look::STEEL);
        }
        let mut output = self.settings.output(&guid);
        output.on = !output.on;
        let on = output.on;
        self.change(Change::Output { guid, output: Box::new(output) });
        self.show_switch(t("Equalizer"), on);
    }

    fn show_switch(&self, title: &str, on: bool) {
        let (detail, color) = if on { (t("On"), look::VERDIGRIS) } else { (t("Off"), look::STEEL) };
        self.show(title, detail, None, color);
    }

    fn show(&self, title: &str, detail: &str, level: Option<f32>, color: u32) {
        let general = &self.settings.general;
        if general.overlay {
            self.desk.tell(Command::Notice(Notice {
                title: title.to_owned(),
                detail: detail.to_owned(),
                level,
                color,
                dark: is_dark(general.theme, user::is_dark()),
            }));
        }
    }
}
