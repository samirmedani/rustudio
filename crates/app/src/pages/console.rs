//! The mixing desk: one strip for the microphone, one for each family of programs, one for the
//! output. A strip reads from top to bottom, as the sound goes: what plays, the fader, the name.

use super::Page;
use crate::live::{self, Source};
use crate::studio::{self, studio};
use crate::theme::{self, theme};
use crate::ui::control::{Control, Travel};
use crate::ui::{
    Dropdown, Icon, Item, MEDIUM, Menu, STRONG, column, fader, graph, hint, icon_button, meter, picture, row,
    slider, toggle,
};
use crate::window;
use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Div, Hsla, IntoElement, Pixels, Render, SharedString,
    Styled, Window, div, fill, img, point, prelude::*, px, size,
};
use rustudio_core::protocol::{self, Change, Device, Effect, Form, Order};
use rustudio_core::settings::Fader;
use rustudio_core::{Group, look, presets, t, tf};
use rustudio_dsp::Flow;
use std::rc::Rc;

/// Plate of the strips that are not a family of programs.
pub const PLAIN: u32 = 0xe4ddd0;

/// Line of a program, and the space before the next one.
const LINE: Pixels = px(36.);
const GAP: Pixels = px(4.);

/// Line under the faders, then plate at the foot of a strip.
const FOOT: Pixels = px(46.);
const PLATE: Pixels = px(34.);

pub struct Console;

impl Console {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.observe(&studio::entity(cx), |_, _, cx| {
            listen(cx);
            cx.notify();
        })
        .detach();
        listen(cx);
        Self
    }
}

/// Opens the microphone, so that its level shows even when no program uses it. Not a Bluetooth
/// one: it would put the whole headset in call quality. Nor before the first words are read: Windows
/// tells that a microphone is in use, and one wants to know why.
fn listen(cx: &App) {
    let (world, settings) = (&studio(cx).world, &studio(cx).settings);
    let may_open = settings.general.welcomed && !world.microphone_denied;
    let device = world.default_device(Flow::Input).filter(|d| may_open && !d.bluetooth);
    live::open(device.map(|d| d.guid.as_str()), cx);
}

impl Render for Console {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx);
        let narrow = window::is_narrow(window);
        let list = list_height(&studio(cx).world.apps);
        let wall = || div().w(px(1.)).h_full().flex_none().bg(c.line);
        let group = |group, cx: &mut App| program_strip(group, list, cx).into_any_element();
        row().size_full().px(px(20.)).pb(px(20.)).child(
            row()
                .size_full()
                .items_stretch()
                .rounded(theme::ROUND)
                .bg(c.surface)
                .border_1()
                .border_color(c.line)
                .child(device_strip(Flow::Input, list, narrow, cx))
                .child(wall())
                .child(
                    // The balance is common to the first two.
                    row()
                        .relative()
                        .flex_grow(2.)
                        .flex_basis(px(0.))
                        .min_w_0()
                        .items_stretch()
                        .child(group(Group::Games, cx))
                        .child(wall())
                        .child(group(Group::Chat, cx))
                        .child(balance(cx)),
                )
                .child(wall())
                .child(group(Group::Media, cx))
                .child(wall())
                .child(group(Group::Other, cx))
                .child(wall())
                .child(device_strip(Flow::Output, list, narrow, cx)),
        )
    }
}

/// Height of the lists of programs: the same in every strip, so that the faders are side by side.
/// It only grows when a family has more than three programs.
fn list_height(apps: &[protocol::App]) -> Pixels {
    let most = Group::ALL.map(|g| apps.iter().filter(|a| a.group == g).count()).into_iter().max();
    (LINE + GAP) * most.unwrap_or(0).clamp(3, 7) as f32
}

/// Space above the fader.
fn upper(list: Pixels) -> Div {
    // In a low window, the list gives way before the faders.
    column().h(list).min_h((LINE + GAP) * 2.5).flex_shrink(1.)
}

fn head() -> Div {
    row().flex_none().h(px(46.)).px(px(8.))
}

fn foot() -> Div {
    row().flex_none().h(FOOT).px(px(16.)).justify_between()
}

/// Name of a strip, on a plate of its colour.
fn plate(name: SharedString, color: u32, dim: bool, cx: &App) -> Div {
    let c = theme(cx);
    row()
        .flex_none()
        .h(PLATE)
        .justify_center()
        .bg(theme::plate(color).opacity(if dim { 0.4 } else { 1. }))
        .text_color(if dim && c.dark { c.text } else { c.on_plate })
        .font_weight(STRONG)
        .child(name)
}

/// What a fader moves.
struct Level {
    id: &'static str,
    name: SharedString,
    volume: f32,
    muted: bool,
    /// Volume a double click returns to. None for a device: 100 % would hurt the ears.
    usual: Option<f32>,
    ink: Hsla,
    sources: Vec<Source>,
}

/// Fader, its scale and the level meters, then the volume in figures and the mute button.
fn level(
    level: Level,
    change: impl Fn(f32, &mut App) + 'static,
    mute: impl Fn(bool, &mut App) + 'static,
    cx: &App,
) -> Div {
    let c = theme(cx);
    let Level { id, name, volume, muted, usual, ink, sources } = level;
    let fader = fader(id, tf("Volume: {}", &[&name]), volume, if muted { c.faint } else { ink }).usual(usual);
    let meters = sources.into_iter().map(|source| meter::ladder(source).w(px(7.)).h_full());
    let speaker = if muted { Icon::SPEAKER_OFF } else { Icon::SPEAKER };
    column()
        .flex_1()
        .min_h(px(200.))
        .child(
            row()
                .flex_1()
                .min_h_0()
                .items_stretch()
                .justify_center()
                .gap(px(14.))
                .pt(px(8.))
                .child(fader.w(px(74.)).h_full().on_change(move |value, _, cx| change(value, cx)))
                // As tall as the way of the cap.
                .child(row().items_stretch().gap(px(3.)).py(px(27.)).children(meters)),
        )
        .child(
            row()
                .flex_none()
                .h(px(40.))
                .justify_center()
                .gap(px(4.))
                .child(
                    icon_button(
                        (id, 1usize),
                        speaker,
                        if muted { t("Turn the sound back on") } else { t("Mute") },
                    )
                    .lit(muted.then(|| c.bad()))
                    .on_click(move |_, _, cx| mute(!muted, cx)),
                )
                .child(
                    row()
                        .w(px(62.))
                        .items_baseline()
                        .gap(px(2.))
                        .text_color(if muted { c.faint } else { c.text })
                        .child(
                            div()
                                .text_size(theme::TITLE)
                                .font_weight(MEDIUM)
                                .child(format!("{:.0}", volume * 100.)),
                        )
                        .child(div().text_size(theme::SMALL).text_color(c.muted).child("%")),
                ),
        )
}

/// Small choice at the top of a strip. `usual`: nothing particular has been chosen.
fn choice(
    id: &'static str,
    label: &'static str,
    icon: Icon,
    shown: SharedString,
    usual: bool,
    menu: impl Fn(&mut Window, &mut App) -> Menu + 'static,
) -> Dropdown {
    Dropdown::new(
        id,
        label,
        move |open, _, cx| {
            let c = theme(cx);
            let ink = if usual { c.faint } else { c.muted };
            row()
                .w_full()
                .h(px(32.))
                .px(px(8.))
                .gap(px(7.))
                .rounded(theme::SOFT)
                .text_color(if usual { ink } else { c.text })
                .when(open, |el| el.bg(c.hover))
                .hover(|s| s.bg(c.hover).text_color(c.text))
                .child(icon.show(px(15.), ink))
                .child(div().flex_1().min_w_0().truncate().child(shown))
                .child(Icon::DOWN.show(px(10.), ink))
        },
        menu,
    )
    .flex_1()
}

pub fn form_icon(device: &Device) -> Icon {
    match device.form {
        Form::Headphones => Icon::HEADPHONES,
        Form::Headset => Icon::HEADSET,
        Form::Digital | Form::Line => Icon::DIGITAL,
        Form::Screen => Icon::SCREEN,
        _ if device.output => Icon::SPEAKERS,
        _ => Icon::MICROPHONE,
    }
}

/// Every device of a kind, to choose the one Windows uses.
pub fn device_menu(flow: Flow, cx: &App) -> Menu {
    let now = studio(cx).world.default_device(flow).map(|d| d.guid.clone());
    device_menu_of(flow, now.as_deref(), cx, |guid, cx| {
        studio::order(Order::UseDevice { guid, calls_only: false }, cx);
    })
}

/// Every device of a kind. `now` is the one already chosen.
pub fn device_menu_of(
    flow: Flow,
    now: Option<&str>,
    cx: &App,
    choose: impl Fn(String, &mut App) + 'static,
) -> Menu {
    let choose = Rc::new(choose);
    Menu::new().items(studio(cx).world.of(flow).map(|d| {
        let (choose, guid) = (choose.clone(), d.guid.clone());
        Item::new(d.name.clone(), move |_, cx| choose(guid.clone(), cx))
            .detail(d.detail.clone())
            .icon(form_icon(d))
            .chosen(now == Some(d.guid.as_str()))
    }))
}

/// The microphone, or the output, that Windows uses.
fn device_strip(flow: Flow, list: Pixels, narrow: bool, cx: &mut App) -> impl IntoElement + use<> {
    let c = theme(cx);
    let output = flow == Flow::Output;
    let (id, name) = if output { ("output", t("Output")) } else { ("voice", t("Microphone")) };
    let round = |plate: Div| {
        let corner = theme::ROUND - px(1.);
        if output { plate.rounded_br(corner) } else { plate.rounded_bl(corner) }
    };
    let strip = column().w(px(if narrow { 180. } else { 196. })).flex_none();
    let Some(device) = studio(cx).world.default_device(flow).cloned() else {
        let words =
            if output { t("No sound output is connected.") } else { t("No microphone is connected.") };
        return strip.child(div().flex_1().p(px(18.)).text_color(c.muted).child(words)).child(round(plate(
            name.into(),
            PLAIN,
            true,
            cx,
        )));
    };
    let (turned, silenced) = (device.guid.clone(), device.guid.clone());
    let sources = if output {
        vec![Source::Left(device.guid.clone()), Source::Right(device.guid.clone())]
    } else {
        vec![Source::Voice(device.guid.clone())]
    };
    strip
        .child(head().child(choice(
            if output { "output device" } else { "voice device" },
            if output { t("Sound output") } else { t("Microphone in use") },
            form_icon(&device),
            device.name.clone().into(),
            false,
            move |_, cx| device_menu(flow, cx),
        )))
        .child(upper(list).px(px(8.)).child(if output {
            output_door(&device, cx)
        } else {
            voice_door(&device, cx)
        }))
        .child(level(
            Level {
                id,
                name: name.into(),
                volume: device.volume,
                muted: device.muted,
                usual: None,
                ink: c.text,
                sources,
            },
            move |volume, cx| studio::order(Order::DeviceVolume { guid: turned.clone(), volume }, cx),
            move |muted, cx| studio::order(Order::DeviceMuted { guid: silenced.clone(), muted }, cx),
            cx,
        ))
        .child(if output { output_foot(&device, cx) } else { voice_foot(&device.guid, cx) })
        .child(round(plate(name.into(), PLAIN, device.muted, cx)))
}

/// What the sound of a device goes through: a picture, two lines, and a page behind.
fn door(
    id: &'static str,
    picture: impl IntoElement,
    title: SharedString,
    detail: SharedString,
    page: Page,
    cx: &App,
) -> AnyElement {
    let c = theme(cx);
    column()
        .id(id)
        .px(px(8.))
        .pt(px(4.))
        .pb(px(6.))
        .gap(px(6.))
        .rounded(theme::SOFT)
        .cursor_pointer()
        .hover(|s| s.bg(c.hover))
        .role(gpui::Role::Link)
        .aria_label(title.clone())
        .focusable()
        .tab_stop(true)
        .focus_visible(|s| s.bg(c.hover))
        .child(div().h(px(50.)).w_full().child(picture))
        .child(
            column()
                .child(
                    row()
                        .gap(px(4.))
                        .child(div().flex_1().min_w_0().truncate().font_weight(MEDIUM).child(title))
                        .child(Icon::NEXT.show(px(11.), c.faint)),
                )
                .child(hint(cx).truncate().child(detail)),
        )
        .on_click(move |_, _, cx| window::go(page, cx))
        .into_any_element()
}

/// Name of the style of a microphone, or of the curve of an output.
fn preset_name(key: Option<&str>, name: impl Fn(&str) -> Option<&'static str>) -> SharedString {
    match key {
        None => t("Custom settings").into(),
        Some(key) => name(key).map_or_else(|| key.to_owned().into(), |n| t(n).into()),
    }
}

pub fn voice_name(key: Option<&str>) -> SharedString {
    preset_name(key, |k| presets::voice_style(k).map(|v| v.name))
}

pub fn curve_name(key: Option<&str>) -> SharedString {
    preset_name(key, |k| presets::curve(k).map(|c| c.name))
}

fn voice_door(device: &Device, cx: &App) -> AnyElement {
    let voice = studio(cx).settings.voice(&device.guid);
    let (title, detail) = if voice.params.on && studio(cx).has_effect(&device.guid) {
        (voice_name(voice.preset.as_deref()), t("Style of your voice"))
    } else {
        (t("Untouched voice").into(), t("Choose a style"))
    };
    let picture = graph::voice(device.guid.clone(), None).size_full();
    door("voice style", picture, title, detail.into(), Page::Voice, cx)
}

fn output_door(device: &Device, cx: &App) -> AnyElement {
    let c = theme(cx);
    let output = studio(cx).settings.output(&device.guid);
    let on = output.on && studio(cx).has_effect(&device.guid);
    let (title, detail) = if on {
        let headphones = output.headphones.as_ref().map(|h| h.name.clone().into());
        (curve_name(output.preset.as_deref()), headphones.unwrap_or_else(|| t("Equalizer").into()))
    } else {
        (t("Untouched sound").into(), t("Choose a curve").into())
    };
    let picture =
        graph::small_curve(if on { output.bands } else { Vec::new() }, if on { c.text } else { c.faint })
            .size_full();
    door("curve", picture, title, detail, Page::Outputs, cx)
}

/// Listening to oneself.
fn voice_foot(guid: &str, cx: &App) -> Div {
    let monitor = studio(cx).world.monitor.as_ref();
    let on = monitor.is_some_and(|m| m.guid == guid);
    let hint = match monitor.filter(|_| on) {
        Some(m) => tf("You hear yourself {} ms later.", &[&format!("{:.0}", m.delay)]),
        None => t("Hear your own microphone in your headphones.").to_owned(),
    };
    let guid = guid.to_owned();
    foot().child(div().text_color(theme(cx).muted).child(t("Hear myself"))).child(
        toggle("monitor", t("Hear myself"), on).hint(hint).on_change(move |on, _, cx| {
            studio::order(Order::Monitor(on.then(|| guid.clone())), cx);
        }),
    )
}

fn output_foot(device: &Device, cx: &App) -> Div {
    let on = studio(cx).settings.output(&device.guid).on && studio(cx).has_effect(&device.guid);
    let guid = device.guid.clone();
    let busy = device.effect == Effect::Busy;
    let label = if busy { t("Getting ready…") } else { t("Equalizer") };
    foot().child(div().text_color(theme(cx).muted).child(label)).child(
        toggle("equalizer", t("Equalizer"), on)
            .disabled(busy)
            .on_change(move |on, _, cx| studio::switch_output(&guid, on, cx)),
    )
}

/// Games against chat, under both of their faders.
fn balance(cx: &App) -> impl IntoElement {
    let c = theme(cx);
    let balance = studio(cx).settings.profile().mixer.balance;
    let ink = |group| c.ink(look::group(group));
    let side = if balance < 0. { Group::Games } else { Group::Chat };
    let slider = slider("balance", t("Balance between games and chat"), (balance + 1.) / 2., 0.5, ink(side));
    row()
        .absolute()
        .bottom(PLATE)
        .h(FOOT)
        .w_full()
        .px(px(18.))
        .gap(px(12.))
        .child(Icon::GAMES.show(px(18.), ink(Group::Games)))
        .child(slider.usual(Some(0.5)).step(0.05).flex_1().on_change(|value, _, cx| {
            // The middle holds a little, so that one finds it again.
            let balance = value * 2. - 1.;
            studio::change(Change::Balance(if balance.abs() < 0.04 { 0. } else { balance }), cx);
        }))
        .child(Icon::CHAT.show(px(18.), ink(Group::Chat)))
}

pub fn group_icon(group: Group) -> Icon {
    match group {
        Group::Games => Icon::GAMES,
        Group::Chat => Icon::CHAT,
        Group::Media => Icon::MEDIA,
        Group::Other => Icon::OTHER,
    }
}

fn program_strip(group: Group, list: Pixels, cx: &mut App) -> impl IntoElement + use<> {
    let c = theme(cx);
    let id = match group {
        Group::Games => "games",
        Group::Chat => "chat",
        Group::Media => "media",
        Group::Other => "other",
    };
    let world = &studio(cx).world;
    let own = studio(cx).settings.profile().mixer.group(group);
    let output: SharedString = match own.output.as_deref() {
        None => t("Default").into(),
        Some(guid) => {
            world.device(guid).map_or_else(|| t("Unplugged output").into(), |d| d.name.clone().into())
        }
    };
    let apps: Vec<protocol::App> = world.apps.iter().filter(|a| a.group == group).cloned().collect();
    let keys: Vec<String> = apps.iter().map(|a| a.key.clone()).collect();
    let programs = if apps.is_empty() {
        hint(cx).px(px(8.)).pt(px(8.)).text_color(c.faint).child(t("Nothing is playing.")).into_any_element()
    } else {
        column().gap(GAP).children(apps.into_iter().map(|app| program(app, cx))).into_any_element()
    };
    let (routed, turned, silenced) = (own.clone(), own.clone(), own.clone());
    column()
        .id(id)
        .flex_1()
        .flex_basis(px(0.))
        .min_w_0()
        .drag_over::<Carried>(|s, _, _, cx| s.bg(theme(cx).hover))
        .on_drop(move |carried: &Carried, _, cx| {
            studio::change(Change::AppGroup { app: carried.key.clone(), group: Some(group) }, cx);
        })
        .child(head().child(choice(
            id,
            t("Output of this family"),
            Icon::SPEAKERS,
            output,
            own.output.is_none(),
            move |_, cx| {
                let own = routed.clone();
                output_menu(own.output.clone(), cx, move |output, cx| {
                    studio::change(Change::Group { group, fader: Fader { output, ..own.clone() } }, cx);
                })
            },
        )))
        .child(upper(list).id((id, 2usize)).px(px(8.)).overflow_y_scroll().child(programs))
        .child(level(
            Level {
                id,
                name: t(group.name()).into(),
                volume: own.volume,
                muted: own.muted,
                usual: Some(1.),
                ink: c.ink(look::group(group)),
                sources: vec![Source::Programs(keys)],
            },
            move |volume, cx| {
                studio::change(Change::Group { group, fader: Fader { volume, ..turned.clone() } }, cx);
            },
            move |muted, cx| {
                studio::change(Change::Group { group, fader: Fader { muted, ..silenced.clone() } }, cx);
            },
            cx,
        ))
        .child(foot())
        .child(plate(t(group.name()).into(), look::group(group), own.muted, cx))
}

/// Where a program or a family can play.
fn output_menu(now: Option<String>, cx: &App, choose: impl Fn(Option<String>, &mut App) + 'static) -> Menu {
    let choose = Rc::new(choose);
    let usual = Item::new(t("Default output"), {
        let choose = choose.clone();
        move |_, cx| choose(None, cx)
    });
    let outputs = device_menu_of(Flow::Output, now.as_deref(), cx, move |guid, cx| choose(Some(guid), cx));
    Menu::new().item(usual.detail(t("The one chosen in Windows")).chosen(now.is_none())).rule().and(outputs)
}

/// A program being carried to another strip.
struct Carried {
    key: String,
    name: SharedString,
}

struct Ghost(SharedString);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        super::ghost(self.0.clone(), cx)
    }
}

/// A program: the line is its own volume.
fn program(app: protocol::App, cx: &mut App) -> impl IntoElement + use<> {
    let c = theme(cx);
    let own = studio(cx).settings.profile().mixer.app(&app.key);
    let ink = c.ink(look::group(app.group));
    let icon = picture::program(&app.path, cx);
    let dim = own.muted || !app.active;
    let color = if own.muted { c.strong_line } else { ink };
    let group: SharedString = format!("line {}", app.key).into();
    let line = Control::new(
        SharedString::from(app.key.clone()),
        tf("Volume: {}", &[&app.name]),
        own.volume,
        // The line has no handle: it moves from where it is.
        Travel::Turn(px(150.)),
        move |bounds, look, window, cx| {
            let c = theme(cx);
            let ground = if look.hovered || look.held { c.hover } else { c.raised };
            window.paint_quad(fill(bounds, ground).corner_radii(theme::TIGHT));
            let part = Bounds::new(bounds.origin, size(bounds.size.width * look.value, bounds.size.height));
            let strength = if c.dark { 0.24 } else { 0.2 };
            window.paint_quad(fill(part, color.opacity(strength)).corner_radii(theme::TIGHT));
            if look.held {
                let at = point(part.right() - px(2.), bounds.top());
                let edge = Bounds::new(at, size(px(2.), bounds.size.height));
                window.paint_quad(fill(edge, color));
            }
        },
    )
    .usual(Some(1.))
    .without_wheel()
    .h(LINE)
    .w_full()
    .on_change({
        let (key, own) = (app.key.clone(), own.clone());
        move |volume, _, cx| {
            studio::change(Change::App { app: key.clone(), fader: Fader { volume, ..own.clone() } }, cx);
        }
    })
    .child(
        row()
            .size_full()
            .pl(px(8.))
            .pr(px(3.))
            .gap(px(6.))
            .child(
                div()
                    .id("grip")
                    .occlude()
                    .cursor_grab()
                    .flex_none()
                    .size(px(20.))
                    .opacity(if dim { 0.5 } else { 1. })
                    .child(match icon {
                        Some(icon) => img(icon).size(px(20.)).into_any_element(),
                        None => group_icon(app.group).show(px(20.), ink).into_any_element(),
                    })
                    .on_drag(
                        Carried { key: app.key.clone(), name: app.name.clone().into() },
                        |carried, _, _, cx| cx.new(|_| Ghost(carried.name.clone())),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(if dim { c.muted } else { c.text })
                    .child(app.name.clone()),
            )
            .child(program_end(&app, &own, &group, cx)),
    )
    .child(
        meter::thread(Source::Programs(vec![app.key.clone()]))
            .absolute()
            .bottom_0()
            .left(px(2.))
            .right(px(2.))
            .h(px(2.)),
    );
    let name = app.name.clone();
    div()
        .flex_none()
        .group(group.clone())
        .child(Dropdown::new(group, name, move |_, _, _| line, move |_, cx| program_menu(&app, cx)).aside())
}

/// Volume at the end of a line, or the button of its menu when the mouse comes.
fn program_end(app: &protocol::App, own: &Fader, group: &SharedString, cx: &App) -> impl IntoElement {
    let c = theme(cx);
    let volume = if own.muted {
        Icon::SPEAKER_OFF.show(px(14.), c.bad()).into_any_element()
    } else {
        hint(cx).child(format!("{:.0}", own.volume * 100.)).into_any_element()
    };
    let app = app.clone();
    let more = Dropdown::new(
        "more",
        t("More choices"),
        |_, _, cx| {
            let c = theme(cx);
            row()
                .size(px(24.))
                .justify_center()
                .rounded(theme::TIGHT)
                .hover(|s| s.bg(c.raised))
                .child(Icon::MORE.show(px(16.), c.text))
        },
        move |_, cx| program_menu(&app, cx),
    );
    div()
        .relative()
        .flex_none()
        .size(px(24.))
        .child(row().size_full().justify_center().group_hover(group.clone(), |s| s.opacity(0.)).child(volume))
        .child(div().absolute().inset_0().occlude().child(more.shy(group.clone())))
}

fn program_menu(app: &protocol::App, cx: &App) -> Menu {
    let settings = &studio(cx).settings;
    let own = settings.profile().mixer.app(&app.key);
    let chosen = settings.groups.get(&app.key).copied();
    let set = |fader: Fader| {
        let key = app.key.clone();
        move |_: &mut Window, cx: &mut App| {
            studio::change(Change::App { app: key.clone(), fader: fader.clone() }, cx);
        }
    };
    let family = |group: Option<Group>| {
        let key = app.key.clone();
        move |_: &mut Window, cx: &mut App| {
            studio::change(Change::AppGroup { app: key.clone(), group }, cx);
        }
    };
    let (mute, speaker) =
        if own.muted { (t("Turn the sound back on"), Icon::SPEAKER) } else { (t("Mute"), Icon::SPEAKER_OFF) };
    let families = Group::ALL.map(|g| {
        Item::new(t(g.name()), family(Some(g))).color(theme::plate(look::group(g))).chosen(chosen == Some(g))
    });
    let outputs = {
        let (key, own) = (app.key.clone(), own.clone());
        output_menu(own.output.clone(), cx, move |output, cx| {
            studio::change(Change::App { app: key.clone(), fader: Fader { output, ..own.clone() } }, cx);
        })
    };
    Menu::new()
        .item(Item::new(mute, set(Fader { muted: !own.muted, ..own.clone() })).icon(speaker))
        .item(Item::new(t("Back to 100%"), set(Fader { volume: 1., ..own })).icon(Icon::RESET))
        .rule()
        .title(t("Family"))
        .items(families)
        .item(Item::new(t("Automatic"), family(None)).chosen(chosen.is_none()))
        .rule()
        .title(t("Plays on"))
        .and(outputs)
}
