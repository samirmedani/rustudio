//! Profiles: the whole desk under one name, called by hand, by keys, or by a program.

use super::console::{curve_name, device_menu_of, group_icon, voice_name};
use super::hotkeys::{self, KeyField};
use super::sounds::palette;
use crate::outside;
use crate::studio::{self, studio};
use crate::theme::{self, theme};
use crate::ui::input::{Input, InputEvent};
use crate::ui::{
    Dropdown, Icon, Item, MEDIUM, Menu, STRONG, button, column, graph, hint, icon_button, picture, row,
    select,
};
use crate::window::{self, profile_name};
use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Div, Entity, IntoElement, Render, SharedString,
    Styled, Window, canvas, div, fill, img, point, prelude::*, px, size,
};
use rustudio_core::protocol::Change;
use rustudio_core::settings::{Action, Fader, MAX_PROFILES, Profile};
use rustudio_core::{Group, apps, look, t, tf};
use rustudio_dsp::Flow;
use rustudio_system::desktop;

pub struct Profiles {
    /// Profile shown. The one in use, until another is chosen.
    chosen: Option<u32>,
    fields: Option<Fields>,
}

/// What one types in the profile shown.
struct Fields {
    id: u32,
    name: Entity<Input>,
    keys: Entity<KeyField>,
}

/// Folder of the person, left out of what is stored.
fn home() -> String {
    std::env::var("USERPROFILE").unwrap_or_default()
}

fn edit(id: u32, cx: &mut App, edit: impl FnOnce(&mut Profile)) {
    let Some(mut profile) = studio(cx).settings.profiles.iter().find(|p| p.id == id).cloned() else { return };
    edit(&mut profile);
    let Profile { name, color, apps, output, input, .. } = profile;
    studio::change(Change::EditProfile { id, name, color, apps, output, input }, cx);
}

impl Profiles {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.observe(&studio::entity(cx), |_, _, cx| cx.notify()).detach();
        Self { chosen: None, fields: None }
    }

    fn profile(&self, cx: &App) -> Profile {
        let settings = &studio(cx).settings;
        let chosen = self.chosen.and_then(|id| settings.profiles.iter().find(|p| p.id == id));
        chosen.unwrap_or_else(|| settings.profile()).clone()
    }

    fn fields(&mut self, profile: &Profile, cx: &mut Context<Self>) -> (Entity<Input>, Entity<KeyField>) {
        let id = profile.id;
        let known = self.fields.as_ref().filter(|f| f.id == id).map(|f| (f.name.clone(), f.keys.clone()));
        known.unwrap_or_else(|| {
            let placeholder = if profile.name.is_empty() { t("Everyday") } else { t("Name of the profile") };
            let name = cx.new(|cx| Input::new(t("Name of the profile"), placeholder, &profile.name, cx));
            cx.subscribe(&name, move |_, name, event, cx| {
                if matches!(event, InputEvent::Changed) {
                    let name = name.read(cx).text().trim().to_owned();
                    edit(id, cx, |profile| profile.name = name);
                }
            })
            .detach();
            let keys = cx.new(|cx| KeyField::new(Action::Profile(id), cx));
            self.fields = Some(Fields { id, name: name.clone(), keys: keys.clone() });
            (name, keys)
        })
    }

    /// The new one becomes the current one: it has to be the one shown.
    fn create(&self, window: &mut Window, cx: &mut Context<Self>) {
        let page = cx.weak_entity();
        super::ask_name(t("New profile"), t("Name of the profile"), "", window, cx, move |name, cx| {
            let profiles = &studio(cx).settings.profiles;
            let free = |color: &u8| profiles.iter().all(|p| p.color != *color);
            let color = (0..look::PALETTE.len() as u8).find(free).unwrap_or_default();
            studio::change(Change::AddProfile { name, color }, cx);
            let _ = page.update(cx, |page, cx| {
                page.chosen = None;
                cx.notify();
            });
        });
    }
}

impl Render for Profiles {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx);
        let profile = self.profile(cx);
        let (name, keys) = self.fields(&profile, cx);
        let about = column()
            .flex_1()
            .min_w_0()
            .px(px(18.))
            .py(px(16.))
            .gap(px(22.))
            .child(
                column()
                    .gap(px(6.))
                    .child(line(t("Name"), cx).child(div().w(px(300.)).child(name)))
                    .child(line(t("Colour"), cx).child(palette(profile.color, cx, {
                        let id = profile.id;
                        move |color, _, cx| edit(id, cx, |profile| profile.color = color)
                    })))
                    .child(line(t("Shortcut"), cx).child(keys)),
            )
            .child(callers(&profile, cx))
            .child(devices(&profile, cx));
        row().size_full().px(px(20.)).pb(px(20.)).child(
            row()
                .size_full()
                .items_stretch()
                .rounded(theme::ROUND)
                .bg(c.surface)
                .border_1()
                .border_color(c.line)
                .child(self.list(profile.id, cx))
                .child(div().w(px(1.)).h_full().flex_none().bg(c.line))
                .child(
                    column().flex_1().min_w_0().child(top(&profile, cx)).child(
                        div().id("profile").flex_1().min_h_0().overflow_y_scroll().child(
                            row()
                                .min_h_full()
                                .items_stretch()
                                .child(about)
                                .child(div().w(px(1.)).flex_none().bg(c.line))
                                .child(content(&profile, cx)),
                        ),
                    ),
                ),
        )
    }
}

/// Second line of a profile in the list: how it comes to be used.
fn way(profile: &Profile, active: bool, cx: &mut App) -> SharedString {
    if active {
        return t("In use").into();
    }
    let home = home();
    let names: Vec<_> =
        profile.apps.iter().map(|a| picture::name(&apps::unfolded(a, &home), cx).to_string()).collect();
    if !names.is_empty() {
        return names.join(", ").into();
    }
    let keys = studio(cx).settings.hotkeys.iter().find(|h| h.action == Action::Profile(profile.id));
    keys.map_or_else(|| t("Chosen by hand").into(), |h| hotkeys::words(h.keys).join(" + ").into())
}

impl Profiles {
    fn list(&self, shown: u32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme(cx);
        let settings = &studio(cx).settings;
        let (active, profiles) = (settings.active, settings.profiles.clone());
        let full = profiles.len() >= MAX_PROFILES;
        let lines: Vec<_> = profiles
            .into_iter()
            .map(|profile| {
                let (id, on) = (profile.id, profile.id == shown);
                let group: SharedString = format!("profile {id}").into();
                let way = way(&profile, id == active, cx);
                row()
                    .id(("profile", id))
                    .group(group.clone())
                    .relative()
                    .flex_none()
                    .h(px(54.))
                    .pl(px(16.))
                    .pr(px(8.))
                    .gap(px(12.))
                    .cursor_pointer()
                    .when(on, |el| el.bg(c.hover))
                    .hover(|s| s.bg(c.hover))
                    .role(gpui::Role::RadioButton)
                    .aria_label(profile_name(&profile))
                    .aria_selected(on)
                    .focusable()
                    .tab_stop(true)
                    .focus_visible(|s| s.bg(c.hover).border_color(c.text))
                    .when(on, |el| {
                        el.child(div().absolute().left_0().top(px(8.)).bottom(px(8.)).w(px(3.)).bg(c.bad()))
                    })
                    .child(square(profile.color, px(16.)))
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(MEDIUM)
                                    .text_color(if on || id == active { c.text } else { c.muted })
                                    .child(profile_name(&profile)),
                            )
                            .child(hint(cx).truncate().child(way)),
                    )
                    .when(id != active, |el| {
                        el.child(
                            div().opacity(0.).group_hover(group, |s| s.opacity(1.)).child(
                                icon_button("use", Icon::CHECK, t("Use this profile"))
                                    .on_click(move |_, _, cx| studio::change(Change::UseProfile(id), cx)),
                            ),
                        )
                    })
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.chosen = Some(id);
                        cx.notify();
                    }))
            })
            .collect();
        column()
            .w(px(236.))
            .flex_none()
            .child(column().id("profiles").flex_1().min_h_0().pt(px(10.)).overflow_y_scroll().children(lines))
            .child(
                column()
                    .flex_none()
                    .p(px(14.))
                    .gap(px(8.))
                    .border_t_1()
                    .border_color(c.line)
                    .child(
                        button("new", t("New profile"))
                            .icon(Icon::ADD)
                            .disabled(full)
                            .on_click(cx.listener(|page, _, window, cx| page.create(window, cx))),
                    )
                    .child(hint(cx).child(t("It starts as a copy of the one in use."))),
            )
    }
}

fn square(color: u8, side: gpui::Pixels) -> Div {
    div().flex_none().size(side).rounded(theme::TIGHT).bg(theme::plate(look::color(color)))
}

/// The profile itself, and what one does with it.
fn top(profile: &Profile, cx: &App) -> impl IntoElement + use<> {
    let c = theme(cx);
    let settings = &studio(cx).settings;
    let (id, name) = (profile.id, profile_name(profile));
    let used = id == settings.active;
    let deleted = name.clone();
    row()
        .flex_none()
        .h(px(56.))
        .px(px(18.))
        .gap(px(10.))
        .border_b_1()
        .border_color(c.line)
        .child(square(profile.color, px(18.)))
        .child(div().flex_1().min_w_0().truncate().text_size(theme::LARGE).font_weight(STRONG).child(name))
        .child(if used {
            row()
                .gap(px(7.))
                .font_weight(MEDIUM)
                .child(Icon::CHECKED.show(px(17.), c.good()))
                .child(t("In use"))
                .into_any_element()
        } else {
            button("use", t("Use this profile"))
                .action()
                .on_click(move |_, _, cx| studio::change(Change::UseProfile(id), cx))
                .into_any_element()
        })
        .when(settings.profiles.len() > 1, |el| {
            el.child(icon_button("delete", Icon::DELETE, t("Delete this profile")).on_click(
                move |_, window, cx| {
                    super::confirm(
                        tf("Delete “{}”?", &[&deleted]),
                        t("Its volumes, its voice and its curves go with it."),
                        t("Delete"),
                        window,
                        cx,
                        move |cx| studio::change(Change::RemoveProfile(id), cx),
                    );
                },
            ))
        })
}

fn line(name: &'static str, cx: &App) -> Div {
    row()
        .min_h(px(38.))
        .gap(px(14.))
        .child(div().w(px(96.)).flex_none().text_color(theme(cx).muted).child(name))
}

fn part(name: &'static str, words: &'static str, cx: &App) -> Div {
    column().gap(px(10.)).child(
        column()
            .gap(px(2.))
            .child(div().text_size(theme::LARGE).font_weight(STRONG).child(name))
            .child(hint(cx).child(words)),
    )
}

/// Programs that call this profile.
fn callers(profile: &Profile, cx: &mut App) -> impl IntoElement + use<> {
    let (id, home) = (profile.id, home());
    let chips: Vec<AnyElement> =
        profile.apps.iter().map(|stored| caller(id, stored.clone(), &home, cx).into_any_element()).collect();
    let adding = Dropdown::button(
        button("add", t("Add a program…")).icon(Icon::ADD),
        "programs",
        t("Add a program…"),
        move |_, cx| programs(id, cx),
    );
    part(
        t("Starts by itself"),
        t("When one of these programs comes to the front. Once it is closed, the profile before it comes back."),
        cx,
    )
    .child(row().flex_wrap().gap(px(6.)).children(chips).child(adding))
}

fn caller(id: u32, stored: String, home: &str, cx: &mut App) -> impl IntoElement + use<> {
    let c = theme(cx);
    let path = apps::unfolded(&stored, home);
    let (icon, name) = (picture::program(&path, cx), picture::name(&path, cx));
    row()
        .h(px(32.))
        .max_w(px(260.))
        .pl(px(8.))
        .gap(px(8.))
        .rounded(theme::SOFT)
        .bg(c.raised)
        .border_1()
        .border_color(c.line)
        .child(match icon {
            Some(icon) => img(icon).flex_none().size(px(18.)).into_any_element(),
            None => group_icon(apps::guess(&path)).show(px(17.), c.muted).into_any_element(),
        })
        .child(div().min_w_0().truncate().child(name.clone()))
        .child(
            icon_button(SharedString::from(stored.clone()), Icon::CLOSE, tf("Remove “{}”", &[&name]))
                .size(px(28.))
                .on_click(move |_, _, cx| edit(id, cx, |profile| profile.apps.retain(|a| *a != stored))),
        )
}

/// Gives a program to a profile. It leaves the one it used to call.
fn give(id: u32, path: &str, cx: &mut App) {
    let stored = apps::folded(path, &home());
    let key = apps::key(path);
    edit(id, cx, |profile| {
        profile.apps.retain(|a| apps::key(a) != key);
        profile.apps.push(stored);
    });
}

/// The programs open now, or any other one.
fn programs(id: u32, cx: &mut App) -> Menu {
    let known = studio(cx).settings.profiles.iter().find(|p| p.id == id).cloned().unwrap_or_default();
    let open: Vec<String> = desktop::open_programs()
        .iter()
        .map(|p| p.display().to_string())
        .filter(|p| !known.is_called_by(&apps::key(p)))
        .take(12)
        .collect();
    let mut menu =
        Menu::new().title(if open.is_empty() { t("No other program is open.") } else { t("Open now") });
    for path in open {
        let item = Item::new(picture::name(&path, cx), {
            let path = path.clone();
            move |_, cx| give(id, &path, cx)
        });
        menu = menu.item(match picture::program(&path, cx) {
            Some(icon) => item.picture(icon),
            None => item.icon(group_icon(apps::guess(&path))),
        });
    }
    menu.rule()
        .item(Item::new(t("Choose a file…"), move |window, cx| choose(id, window, cx)).icon(Icon::FOLDER))
}

fn choose(id: u32, window: &mut Window, cx: &mut App) {
    outside::choose_files(t("Add"), true, window, cx, move |paths, _, cx| {
        for path in paths {
            if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
                give(id, &path.display().to_string(), cx);
            } else {
                window::say(t("This file is not a program."), cx);
            }
        }
    });
}

/// Devices Windows changes to with this profile.
fn devices(profile: &Profile, cx: &App) -> impl IntoElement + use<> {
    let id = profile.id;
    let choice = |flow: Flow, now: &Option<String>| {
        let studio = studio(cx);
        let shown: SharedString = match now.as_deref() {
            None => t("Leave as it is").into(),
            Some(guid) => match (studio.world.device(guid), studio.settings.devices.get(guid)) {
                (Some(device), _) => device.name.clone().into(),
                (None, Some(known)) => tf("{} (unplugged)", &[&known.name]).into(),
                _ => t("Unplugged").into(),
            },
        };
        let (key, label) = match flow {
            Flow::Output => ("output", t("Output")),
            Flow::Input => ("input", t("Microphone")),
        };
        let now = now.clone();
        let menu = move |_: &mut Window, cx: &mut App| {
            let usual = Item::new(t("Leave as it is"), move |_, cx| {
                edit(id, cx, |profile| *wanted(profile, flow) = None);
            });
            let others = device_menu_of(flow, now.as_deref(), cx, move |guid, cx| {
                edit(id, cx, |profile| *wanted(profile, flow) = Some(guid));
            });
            Menu::new().item(usual.chosen(now.is_none())).rule().and(others)
        };
        line(label, cx).child(select(key, label, shown, menu).w(px(300.)))
    };
    let (output, input) = (choice(Flow::Output, &profile.output), choice(Flow::Input, &profile.input));
    part(t("Changes devices"), t("Windows uses these as soon as the profile starts."), cx)
        .child(column().gap(px(6.)).child(output).child(input))
}

fn wanted(profile: &mut Profile, flow: Flow) -> &mut Option<String> {
    match flow {
        Flow::Output => &mut profile.output,
        Flow::Input => &mut profile.input,
    }
}

/// What the profile holds, at a glance.
fn content(profile: &Profile, cx: &App) -> impl IntoElement + use<> {
    let c = theme(cx);
    let studio = studio(cx);
    let faders = Group::ALL.map(|group| small_fader(group, profile.mixer.group(group), cx));
    let device = |wanted: &Option<String>, flow| {
        let wanted = wanted.as_deref().and_then(|guid| studio.world.device(guid));
        wanted.or_else(|| studio.world.default_device(flow))
    };
    let voice = device(&profile.input, Flow::Input).map(|d| {
        let voice =
            profile.voices.get(&d.guid).filter(|v| v.params.on && studio.settings.is_managed(&d.guid));
        let style = voice.map_or_else(|| t("Untouched voice").into(), |v| voice_name(v.preset.as_deref()));
        (Icon::MICROPHONE, d.name.clone(), style)
    });
    let output = device(&profile.output, Flow::Output);
    let curve = output.and_then(|d| profile.outputs.get(&d.guid));
    let curve = curve.filter(|o| o.on && output.is_some_and(|d| studio.settings.is_managed(&d.guid)));
    let sound = output.map(|d| {
        let name = curve.map_or_else(|| t("Untouched sound").into(), |o| curve_name(o.preset.as_deref()));
        (super::console::form_icon(d), d.name.clone(), name)
    });
    let lines = [voice, sound].into_iter().flatten().map(|(icon, device, words)| {
        row().gap(px(12.)).child(icon.show(px(18.), c.muted)).child(
            column()
                .flex_1()
                .min_w_0()
                .child(div().truncate().font_weight(MEDIUM).child(words))
                .child(hint(cx).truncate().child(device)),
        )
    });
    column()
        .w(px(272.))
        .flex_none()
        .px(px(20.))
        .py(px(16.))
        .gap(px(18.))
        .child(div().text_size(theme::LARGE).font_weight(STRONG).child(t("What it holds")))
        .child(row().justify_between().children(faders))
        .child(div().h(px(1.)).bg(c.line))
        .children(lines)
        .children(curve.map(|o| graph::small_curve(o.bands.clone(), c.text).w_full().h(px(44.))))
        .child(div().flex_1())
        .child(hint(cx).child(t(
            "Whatever you change in the other pages belongs to the profile in use, and comes back with it.",
        )))
}

/// Picture of a fader of the desk.
fn small_fader(group: Group, fader: Fader, cx: &App) -> impl IntoElement + use<> {
    let c = theme(cx);
    let (volume, muted) = (fader.volume, fader.muted);
    let plate = theme::plate(look::group(group));
    let drawing = canvas(
        |_, _, _| {},
        move |bounds, (), window, cx| {
            let c = theme(cx);
            let cap = size(px(26.), px(12.));
            let x = bounds.center().x;
            let track = Bounds::new(point(x - px(2.), bounds.top()), size(px(4.), bounds.size.height));
            window.paint_quad(fill(track, c.well).corner_radii(px(2.)));
            let way = bounds.size.height - cap.height;
            let y = bounds.top() + way * (1. - volume);
            let ink = c.ink(look::group(group)).opacity(if muted { 0.3 } else { 1. });
            let lit = Bounds::new(point(x - px(2.), y), size(px(4.), bounds.bottom() - y));
            window.paint_quad(fill(lit, ink).corner_radii(px(2.)));
            let place = Bounds::new(point(x - cap.width / 2., y), cap);
            window.paint_quad(fill(place, c.surface).corner_radii(px(3.)));
            window.paint_quad(fill(place, plate.opacity(if muted { 0.35 } else { 1. })).corner_radii(px(3.)));
            let slot = Bounds::new(place.center() - point(px(8.), px(1.)), size(px(16.), px(2.)));
            window.paint_quad(fill(slot, c.on_plate.opacity(0.55)));
        },
    );
    column()
        .w(px(48.))
        .items_center()
        .gap(px(7.))
        .child(drawing.w_full().h(px(104.)))
        .child(
            div()
                .font_weight(MEDIUM)
                .text_color(if muted { c.faint } else { c.text })
                .child(format!("{:.0}", volume * 100.)),
        )
        .child(if muted {
            Icon::SPEAKER_OFF.show(px(15.), c.bad())
        } else {
            group_icon(group).show(px(15.), c.muted)
        })
}
