//! The pages of the window.

pub mod console;
mod doctor;
mod guide;
mod hotkeys;
pub mod outputs;
mod profiles;
mod settings;
mod sounds;
pub mod voice;

use crate::theme::{self, theme};
use crate::ui::input::{Input, InputEvent};
use crate::ui::{Icon, button, dialog, row};
use crate::{live, studio, ui};
use gpui::{
    AnyView, App, AppContext as _, Context, Div, Entity, IntoElement, Pixels, Render, SharedString, Styled,
    Window, div, prelude::*, px,
};
use rustudio_core::protocol::{Device, Effect, Order};
use rustudio_core::{t, text};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Console,
    Voice,
    Outputs,
    Sounds,
    Profiles,
    Hotkeys,
    Doctor,
    Settings,
}

impl Page {
    /// Those with a name in the title bar.
    pub const TABS: [Self; 6] =
        [Self::Console, Self::Voice, Self::Outputs, Self::Sounds, Self::Profiles, Self::Hotkeys];

    pub fn name(self) -> &'static str {
        match self {
            Self::Console => text!("Mixer"),
            Self::Voice => text!("Microphone"),
            Self::Outputs => text!("Outputs"),
            Self::Sounds => text!("Sounds"),
            Self::Profiles => text!("Profiles"),
            Self::Hotkeys => text!("Shortcuts"),
            Self::Doctor => text!("Diagnosis"),
            Self::Settings => text!("Settings"),
        }
    }

    pub fn open(self, cx: &mut App) -> AnyView {
        match self {
            Self::Console => sheet(console::Console::new, cx),
            Self::Voice => sheet(voice::VoicePage::new, cx),
            Self::Outputs => sheet(outputs::Outputs::new, cx),
            Self::Sounds => sheet(sounds::Sounds::new, cx),
            Self::Profiles => sheet(profiles::Profiles::new, cx),
            Self::Hotkeys => sheet(hotkeys::Hotkeys::new, cx),
            Self::Doctor => sheet(doctor::Doctor::new, cx),
            Self::Settings => sheet(settings::SettingsPage::new, cx),
        }
    }
}

/// What holds a page. When a part of it changes, all of it is laid out again: what moved in it is
/// forgotten here, once and for all of them.
struct Sheet<P>(Entity<P>);

fn sheet<P: Render>(page: impl FnOnce(&mut Context<P>) -> P, cx: &mut App) -> AnyView {
    let page = cx.new(page);
    cx.new(|_| Sheet(page)).into()
}

impl<P: Render> Render for Sheet<P> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        live::begin(cx);
        self.0.clone()
    }
}

/// Thin line between two groups of a band.
fn wall(height: Pixels, cx: &App) -> Div {
    div().w(px(1.)).h(height).flex_none().bg(theme(cx).line)
}

/// What follows the mouse when something is carried.
fn ghost(name: SharedString, cx: &App) -> impl IntoElement + use<> {
    let c = theme(cx);
    div()
        .px(px(12.))
        .py(px(7.))
        .rounded(theme::TIGHT)
        .bg(c.raised)
        .border_1()
        .border_color(c.strong_line)
        .shadow(ui::menu::float(cx))
        .font_family(theme::FONT)
        .text_size(theme::BODY)
        .text_color(c.text)
        .child(name)
}

/// Where the effect of a device stands, next to its switch.
fn state(device: &Device, on: bool) -> &'static str {
    match device.effect {
        Effect::Busy => t("Getting ready…"),
        _ if on => t("On"),
        _ => t("Off"),
    }
}

/// What keeps the effect of a device from working, and the way out.
fn trouble(device: &Device, cx: &App) -> Option<impl IntoElement + use<>> {
    let c = theme(cx);
    let words = match &device.effect {
        Effect::Failed(failure) => failure.message(),
        Effect::Broken => t("Windows does not run the effect of this device any more.").to_owned(),
        _ if device.equalizer_apo => {
            t("Equalizer APO also works on this device: both settings add up.").to_owned()
        }
        _ => return None,
    };
    let repair = matches!(device.effect, Effect::Broken | Effect::Failed(_));
    Some(
        row()
            .flex_none()
            .px(px(18.))
            .py(px(8.))
            .gap(px(10.))
            .bg(c.careful().opacity(0.14))
            .child(Icon::WARNING.show(px(16.), c.careful()))
            .child(div().flex_1().child(words))
            .when(repair, |el| {
                el.child(button("repair", t("Repair")).on_click(|_, _, cx| studio::order(Order::Repair, cx)))
            }),
    )
}

/// Small dialog before something that cannot be undone.
struct Doubt {
    title: SharedString,
    words: SharedString,
    accept: SharedString,
    run: Box<dyn Fn(&mut App)>,
}

fn confirm(
    title: impl Into<SharedString>,
    words: impl Into<SharedString>,
    accept: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
    run: impl Fn(&mut App) + 'static,
) {
    let doubt = Doubt { title: title.into(), words: words.into(), accept: accept.into(), run: Box::new(run) };
    let dialog = cx.new(|_| doubt);
    dialog::open(dialog, window, cx);
}

impl Render for Doubt {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx);
        dialog::frame(self.title.clone(), px(420.), cx)
            .child(div().px(px(22.)).text_color(c.muted).child(self.words.clone()))
            .child(
                dialog::buttons()
                    .child(button("cancel", t("Cancel")).on_click(|_, window, cx| dialog::close(window, cx)))
                    .child(button("accept", self.accept.clone()).action().on_click(cx.listener(
                        |doubt, _, window, cx| {
                            dialog::close(window, cx);
                            (doubt.run)(cx);
                        },
                    ))),
            )
    }
}

type OnName = Box<dyn Fn(String, &mut App)>;

/// Small dialog that asks for a name.
struct Naming {
    title: &'static str,
    name: Entity<Input>,
    accept: OnName,
}

fn ask_name(
    title: &'static str,
    label: &'static str,
    now: &str,
    window: &mut Window,
    cx: &mut App,
    accept: impl Fn(String, &mut App) + 'static,
) {
    let name = cx.new(|cx| Input::new(label, label, now, cx));
    let dialog = cx.new(|cx| {
        cx.subscribe_in(&name, window, |naming: &mut Naming, _, event, window, cx| match event {
            InputEvent::Changed => cx.notify(),
            InputEvent::Accepted => naming.accept(window, cx),
        })
        .detach();
        Naming { title, name: name.clone(), accept: Box::new(accept) }
    });
    dialog::open(dialog, window, cx);
    name.update(cx, |name, cx| name.focus(window, cx));
}

impl Naming {
    fn accept(&self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name.read(cx).text().trim().to_owned();
        if !name.is_empty() {
            (self.accept)(name, cx);
            dialog::close(window, cx);
        }
    }
}

impl Render for Naming {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = self.name.read(cx).text().trim().is_empty();
        dialog::frame(self.title, px(400.), cx)
            .child(div().px(px(22.)).pt(px(6.)).child(self.name.clone()))
            .child(
                dialog::buttons()
                    .child(button("cancel", t("Cancel")).on_click(|_, window, cx| dialog::close(window, cx)))
                    .child(
                        button("accept", t("Save"))
                            .action()
                            .disabled(empty)
                            .on_click(cx.listener(|naming, _, window, cx| naming.accept(window, cx))),
                    ),
            )
    }
}
