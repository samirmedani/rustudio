//! The outputs, and the sound of each one: curve, correction of the headphones, balance.

use super::console::form_icon;
use crate::outside;
use crate::studio::{self, studio};
use crate::theme::{self, theme};
use crate::ui::equalizer::Shown;
use crate::ui::input::{Input, InputEvent};
use crate::ui::{
    Dropdown, Equalizer, Icon, Item, MEDIUM, Menu, Range, STRONG, button, column, dial, dialog, graph, hint,
    icon_button, row, slider, toggle, tooltip,
};
use crate::window;
use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, Pixels, Render, SharedString, Styled, Window, div,
    prelude::*, px,
};
use rustudio_core::protocol::{Change, Device, Effect, Order};
use rustudio_core::{headphones, presets, t, text, tf};
use rustudio_dsp::params::OUTPUT_BANDS;
use rustudio_dsp::{Band, Flow};

/// Width of the list of outputs.
const LIST: Pixels = px(236.);
/// Between two curves.
const GAP: Pixels = px(4.);

pub struct Outputs {
    /// Output whose sound is shown. The current one, until another is chosen.
    chosen: Option<String>,
    equalizer: Option<(String, Entity<Equalizer>)>,
}

impl Outputs {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.observe(&studio::entity(cx), |_, _, cx| cx.notify()).detach();
        Self { chosen: None, equalizer: None }
    }

    fn device(&self, cx: &App) -> Option<Device> {
        let world = &studio(cx).world;
        let chosen = self.chosen.as_deref().and_then(|guid| world.device(guid));
        chosen.or_else(|| world.default_device(Flow::Output)).cloned()
    }

    fn equalizer(&mut self, guid: &str, cx: &mut Context<Self>) -> Entity<Equalizer> {
        if let Some((known, equalizer)) = &self.equalizer
            && known == guid
        {
            return equalizer.clone();
        }
        let equalizer = cx.new(|cx| {
            cx.observe(&studio::entity(cx), |_, _, cx| cx.notify()).detach();
            let (reading, writing) = (guid.to_owned(), guid.to_owned());
            let read = move |cx: &App| {
                let output = studio(cx).settings.output(&reading);
                Shown {
                    on: output.on && studio(cx).has_effect(&reading),
                    bands: output.bands,
                    correction: output.headphones.map(|h| h.bands).unwrap_or_default(),
                }
            };
            let write = move |bands: Vec<Band>, cx: &mut App| {
                studio::edit_output(&writing, cx, |output| (output.bands, output.preset) = (bands, None));
            };
            Equalizer::new(Flow::Output, guid, Some(OUTPUT_BANDS), read, write)
        });
        self.equalizer = Some((guid.to_owned(), equalizer.clone()));
        equalizer
    }
}

/// Gives an output a curve, and turns its sound on.
fn choose(guid: &str, preset: Option<String>, bands: Vec<Band>, leveling: Option<f32>, cx: &mut App) {
    studio::edit_output(guid, cx, |output| {
        (output.bands, output.preset) = (bands, preset);
        output.leveling = leveling.unwrap_or(output.leveling);
    });
    studio::switch_output(guid, true, cx);
}

impl Render for Outputs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx);
        let device = self.device(cx);
        let guid = device.as_ref().map(|d| d.guid.clone());
        row().size_full().px(px(20.)).pb(px(20.)).child(
            row()
                .size_full()
                .items_stretch()
                .rounded(theme::ROUND)
                .bg(c.surface)
                .border_1()
                .border_color(c.line)
                .child(self.list(guid.as_deref(), cx))
                .child(div().w(px(1.)).h_full().flex_none().bg(c.line))
                .child(match device {
                    Some(device) => self.sound(&device, window, cx).into_any_element(),
                    None => div()
                        .flex_1()
                        .p(px(22.))
                        .text_color(c.muted)
                        .child(t("No sound output is connected."))
                        .into_any_element(),
                }),
        )
    }
}

/// An output being moved in the list.
struct Carried(String);

struct Ghost(SharedString);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        super::ghost(self.0.clone(), cx)
    }
}

/// Outputs in the order of preference, those that have none at the end.
fn ordered(cx: &App) -> Vec<Device> {
    let ranking = &studio(cx).settings.ranking;
    let mut devices: Vec<Device> = studio(cx).world.of(Flow::Output).cloned().collect();
    devices.sort_by_key(|d| ranking.iter().position(|g| *g == d.guid).unwrap_or(usize::MAX));
    devices
}

/// Puts an output before another one, in the order of preference.
fn rank(moved: &str, before: &str, cx: &mut App) {
    let mut order: Vec<String> = ordered(cx).into_iter().map(|d| d.guid).collect();
    let (Some(from), Some(to)) =
        (order.iter().position(|g| g == moved), order.iter().position(|g| g == before))
    else {
        return;
    };
    let guid = order.remove(from);
    order.insert(to, guid);
    // Those that are not connected keep their place after the others.
    let rest = studio(cx).settings.ranking.iter().filter(|g| !order.contains(g)).cloned().collect::<Vec<_>>();
    order.extend(rest);
    studio::change(Change::Ranking(order), cx);
}

impl Outputs {
    fn list(&self, chosen: Option<&str>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme(cx);
        let follow = studio(cx).settings.general.follow_devices;
        let devices = ordered(cx);
        let lines = devices.into_iter().enumerate().map(|(i, device)| {
            let on = chosen == Some(device.guid.as_str());
            let group: SharedString = format!("output {i}").into();
            let (guid, moving, using) = (device.guid.clone(), device.guid.clone(), device.guid.clone());
            row()
                .id(("output", i))
                .group(group.clone())
                .relative()
                .flex_none()
                .h(px(54.))
                .pl(px(14.))
                .pr(px(8.))
                .gap(px(10.))
                .cursor_pointer()
                .when(on, |el| el.bg(c.hover))
                .hover(|s| s.bg(c.hover))
                .role(gpui::Role::RadioButton)
                .aria_label(device.name.clone())
                .aria_selected(on)
                .focusable()
                .tab_stop(true)
                .focus_visible(|s| s.bg(c.hover).border_color(c.text))
                .when(on, |el| {
                    el.child(div().absolute().left_0().top(px(8.)).bottom(px(8.)).w(px(3.)).bg(c.bad()))
                })
                .child(form_icon(&device).show(px(20.), if device.default { c.text } else { c.muted }))
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .font_weight(MEDIUM)
                                .text_color(if device.default || on { c.text } else { c.muted })
                                .child(device.name.clone()),
                        )
                        .child(hint(cx).truncate().child(if device.default {
                            t("In use").into()
                        } else {
                            SharedString::from(device.detail.clone())
                        })),
                )
                .when(!device.default, |el| {
                    el.child(
                        div().opacity(0.).group_hover(group, |s| s.opacity(1.)).child(
                            icon_button("use", Icon::CHECK, t("Use this output"))
                                .on_click(move |_, _, cx| use_output(&using, cx)),
                        ),
                    )
                })
                .on_drag(Carried(device.guid.clone()), {
                    let name: SharedString = device.name.clone().into();
                    move |_, _, _, cx| cx.new(|_| Ghost(name.clone()))
                })
                .drag_over::<Carried>(|s, _, _, cx| s.border_t_2().border_color(theme(cx).bad()))
                .on_drop(move |carried: &Carried, _, cx| rank(&carried.0, &moving, cx))
                .on_click(cx.listener(move |page, _, _, cx| {
                    page.chosen = Some(guid.clone());
                    cx.notify();
                }))
        });
        let lines: Vec<_> = lines.collect();
        column()
            .w(LIST)
            .flex_none()
            .child(column().id("outputs").flex_1().min_h_0().pt(px(10.)).overflow_y_scroll().children(lines))
            .child(
                column()
                    .flex_none()
                    .p(px(14.))
                    .gap(px(6.))
                    .border_t_1()
                    .border_color(c.line)
                    .child(
                        row()
                            .gap(px(10.))
                            .child(div().flex_1().font_weight(MEDIUM).child(t("Go back to the best one")))
                            .child(toggle("follow", t("Go back to the best one"), follow).on_change(
                                |on, _, cx| {
                                    let general = studio(cx).settings.general.clone();
                                    let general =
                                        rustudio_core::settings::General { follow_devices: on, ..general };
                                    if on && studio(cx).settings.ranking.is_empty() {
                                        let order = ordered(cx).into_iter().map(|d| d.guid).collect();
                                        studio::change(Change::Ranking(order), cx);
                                    }
                                    studio::change(Change::General(general), cx);
                                },
                            )),
                    )
                    .child(hint(cx).child(t(
                        "When an output is plugged in again, Rustudio goes back to the highest one of this list. Drag them to change the order.",
                    ))),
            )
    }

    fn sound(
        &mut self,
        device: &Device,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = theme(cx);
        let equalizer = self.equalizer(&device.guid, cx);
        column()
            .flex_1()
            .min_w_0()
            .child(top(device, cx))
            .children(super::trouble(device, cx))
            .child(curves(device, window, cx))
            .child(div().flex_1().min_h(px(250.)).border_t_1().border_color(c.line).child(equalizer))
            .child(rest(device, window::is_narrow(window), cx))
    }
}

fn use_output(guid: &str, cx: &mut App) {
    studio::order(Order::UseDevice { guid: guid.to_owned(), calls_only: false }, cx);
}

/// The output itself, and its switch.
fn top(device: &Device, cx: &App) -> impl IntoElement + use<> {
    let c = theme(cx);
    let settings = &studio(cx).settings;
    let on = settings.output(&device.guid).on && studio(cx).has_effect(&device.guid);
    let (guid, turned) = (device.guid.clone(), device.guid.clone());
    let using = device.guid.clone();
    row()
        .flex_none()
        .h(px(56.))
        .px(px(18.))
        .gap(px(14.))
        .child(
            row()
                .flex_1()
                .min_w_0()
                .items_baseline()
                .gap(px(9.))
                .child(
                    div().text_size(theme::LARGE).font_weight(STRONG).truncate().child(device.name.clone()),
                )
                .child(hint(cx).truncate().child(device.detail.clone())),
        )
        .when(!device.default, |el| {
            el.child(
                button("use output", t("Use this output")).on_click(move |_, _, cx| use_output(&using, cx)),
            )
        })
        .child(
            row()
                .gap(px(9.))
                .child(if device.muted { Icon::SPEAKER_OFF } else { Icon::SPEAKER }.show(px(16.), c.muted))
                .child(
                    slider("volume", t("Volume of this output"), device.volume, 0., c.text)
                        .w(px(130.))
                        .on_change(move |volume, _, cx| {
                            studio::order(Order::DeviceVolume { guid: turned.clone(), volume }, cx);
                        }),
                )
                .child(
                    div()
                        .w(px(42.))
                        .whitespace_nowrap()
                        .text_color(c.muted)
                        .child(text::percent(device.volume * 100.)),
                ),
        )
        .child(super::wall(px(24.), cx))
        .child(
            row().gap(px(10.)).child(div().font_weight(MEDIUM).child(super::state(device, on))).child(
                toggle("sound", t("Sound of this output"), on)
                    .disabled(device.effect == Effect::Busy)
                    .hint(t("Turns the equalizer and all that follows on or off, to compare."))
                    .on_change(move |on, _, cx| studio::switch_output(&guid, on, cx)),
            ),
        )
}

/// Ready-made curves, then those of the person.
fn curves(device: &Device, window: &Window, cx: &App) -> impl IntoElement + use<> {
    // Those that are ready hold in one line.
    let count = presets::CURVES.len() as f32;
    let line = window.viewport_size().width - LIST - px(43. + 28. + 32.);
    let width = ((line - GAP * (count - 1.)) / count).clamp(px(60.), px(82.)).floor();
    let settings = &studio(cx).settings;
    let output = settings.output(&device.guid);
    let on = output.on && studio(cx).has_effect(&device.guid);
    let now = output.preset.clone().filter(|_| on);
    let tile =
        |key: String, name: SharedString, note: SharedString, bands: Vec<Band>, leveling: Option<f32>| {
            let guid = device.guid.clone();
            let chosen = now.as_deref() == Some(key.as_str());
            curve_tile(key.clone(), name, note, &bands, chosen, cx).w(width).on_click(move |_, _, cx| {
                choose(&guid, Some(key.clone()), bands.clone(), leveling, cx);
            })
        };
    let ready = presets::CURVES.iter().map(|curve| {
        let (name, note) = (t(curve.name).into(), t(curve.hint).into());
        tile(curve.key.to_owned(), name, note, curve.bands.to_vec(), Some(curve.leveling))
    });
    let own = settings.curves.iter().map(|(name, bands)| {
        tile(name.clone(), name.clone().into(), t("One of your curves").into(), bands.clone(), None)
    });
    let ready: Vec<_> = ready.collect();
    let own: Vec<_> = own.collect();
    row()
        .flex_none()
        .items_start()
        .px(px(14.))
        .pb(px(12.))
        .child(row().flex_1().flex_wrap().gap(GAP).children(ready).children(own))
        .child(more(device, cx))
}

fn curve_tile(
    key: String,
    name: SharedString,
    note: SharedString,
    bands: &[Band],
    chosen: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let c = theme(cx);
    let ink = if chosen { c.on_chosen } else { c.muted };
    let ring = crate::ui::control::focus_ring(cx);
    column()
        .id(SharedString::from(key))
        .flex_none()
        .px(px(7.))
        .pt(px(6.))
        .pb(px(5.))
        .gap(px(3.))
        .rounded(theme::SOFT)
        .cursor_pointer()
        .when(chosen, |el| el.bg(c.chosen))
        .when(!chosen, |el| el.hover(|s| s.bg(c.hover)))
        .role(gpui::Role::RadioButton)
        .aria_label(name.clone())
        .aria_selected(chosen)
        .focusable()
        .tab_stop(true)
        .focus_visible(|s| s.shadow(ring))
        .tooltip(tooltip::tip(note))
        .child(graph::small_curve(bands.to_vec(), ink).h(px(26.)).w_full())
        .child(
            div()
                .truncate()
                .text_size(px(13.))
                .font_weight(MEDIUM)
                .text_color(if chosen { c.on_chosen } else { c.text })
                .child(name),
        )
}

/// What one does with a curve once it is made.
fn more(device: &Device, cx: &App) -> impl IntoElement + use<> {
    let guid = device.guid.clone();
    let c = theme(cx);
    let trigger = move |open: bool, _: &mut Window, _: &mut App| {
        row()
            .size(px(32.))
            .justify_center()
            .rounded(theme::SOFT)
            .when(open, |el| el.bg(c.hover))
            .hover(|s| s.bg(c.hover))
            .child(Icon::MORE.show(px(18.), c.muted))
    };
    Dropdown::new("curves", t("More choices"), trigger, move |_, cx| {
        let settings = &studio(cx).settings;
        let output = settings.output(&guid);
        let own = output.preset.clone().filter(|p| settings.curves.contains_key(p));
        let (saving, importing) = (guid.clone(), guid.clone());
        let mut menu = Menu::new()
            .item(
                Item::new(t("Save this curve…"), move |window, cx| save(&saving, window, cx))
                    .icon(Icon::SAVE),
            )
            .item(
                Item::new(t("Import a curve…"), move |window, cx| import(&importing, window, cx))
                    .icon(Icon::DOWNLOAD)
                    .detail(t("Equalizer APO, Peace, AutoEq")),
            );
        if let Some(name) = own {
            menu = menu.rule().item(
                Item::new(tf("Delete “{}”", &[&name]), move |_, cx| {
                    studio::change(Change::SaveCurve { name: name.clone(), bands: None }, cx);
                })
                .icon(Icon::DELETE)
                .danger(),
            );
        }
        menu
    })
}

fn save(guid: &str, window: &mut Window, cx: &mut App) {
    let guid = guid.to_owned();
    super::ask_name(t("Save this curve"), t("Name of the curve"), "", window, cx, move |name, cx| {
        let bands = studio(cx).settings.output(&guid).bands;
        studio::change(Change::SaveCurve { name: name.clone(), bands: Some(bands) }, cx);
        studio::edit_output(&guid, cx, |output| output.preset = Some(name));
    });
}

fn import(guid: &str, window: &mut Window, cx: &mut App) {
    let guid = guid.to_owned();
    outside::choose_files(t("Import"), false, window, cx, move |paths, _, cx| {
        let Some(path) = paths.first() else { return };
        // An equalizer is a few lines: anything longer is something else.
        let small = std::fs::metadata(path).is_ok_and(|m| m.len() < 100_000);
        let text = small.then(|| std::fs::read(path).ok()).flatten().unwrap_or_default();
        match presets::import(&String::from_utf8_lossy(&text)) {
            Some((_, mut bands)) => {
                bands.truncate(OUTPUT_BANDS);
                choose(&guid, None, bands, None, cx);
            }
            None => window::say(t("No equalizer was found in this file."), cx),
        }
    });
}

const PART: Range = Range::new(0., 100., 1.);

/// What goes on after the equalizer.
fn rest(device: &Device, narrow: bool, cx: &App) -> impl IntoElement + use<> {
    let c = theme(cx);
    let settings = &studio(cx).settings;
    let output = settings.output(&device.guid);
    let on = output.on && studio(cx).has_effect(&device.guid);
    let color = on.then_some(c.text);
    let (searching, removing) = (device.guid.clone(), device.guid.clone());
    let (leveling, balancing, mixing) = (device.guid.clone(), device.guid.clone(), device.guid.clone());
    let model: SharedString = match &output.headphones {
        Some(headphones) => headphones.name.clone().into(),
        None => t("Choose your model…").into(),
    };
    let quiet = t("Quiet passages come up, loud ones calm down.");
    let wall = || super::wall(px(52.), cx);
    let part = |name: &'static str| column().gap(px(7.)).child(hint(cx).child(name));
    row()
        .flex_none()
        .h(px(104.))
        .px(px(18.))
        .gap(px(18.))
        .border_t_1()
        .border_color(c.line)
        .child(
            part(t("Headphone correction")).flex_1().min_w_0().child(
                row()
                    .gap(px(4.))
                    .child(
                        button("headphones", model)
                            .flex_shrink(1.)
                            .min_w_0()
                            .icon(Icon::HEADPHONES)
                            .on_click(move |_, window, cx| search(&searching, window, cx)),
                    )
                    .when(output.headphones.is_some(), |el| {
                        el.child(
                            icon_button("no correction", Icon::CLOSE, t("Remove the correction")).on_click(
                                move |_, _, cx| {
                                    studio::edit_output(&removing, cx, |output| output.headphones = None);
                                },
                            ),
                        )
                    }),
            ),
        )
        .child(wall())
        .child(
            row()
                .gap(px(12.))
                .child(
                    dial("leveling", t("Even volume"), PART, output.leveling, text::percent)
                        .size(px(42.))
                        .usual(0.)
                        .color(color)
                        .hint(quiet)
                        .on_change(move |value, cx| {
                            studio::edit_output(&leveling, cx, |output| output.leveling = value);
                        }),
                )
                .when(!narrow, |el| el.child(hint(cx).w(px(118.)).child(quiet))),
        )
        .child(wall())
        .child(
            part(t("Left and right")).w(px(150.)).child(
                slider("sides", t("Balance between left and right"), (output.balance + 1.) / 2., 0.5, c.text)
                    .usual(Some(0.5))
                    .step(0.05)
                    .w_full()
                    .on_change(move |value, _, cx| {
                        let balance = value * 2. - 1.;
                        let balance = if balance.abs() < 0.05 { 0. } else { balance };
                        studio::edit_output(&balancing, cx, |output| output.balance = balance);
                    }),
            ),
        )
        .child(wall())
        .child(
            part(t("Mono")).child(
                toggle("mono", t("Mono"), output.mono)
                    .hint(t("Both ears hear everything: for one earbud, or a single speaker."))
                    .on_change(move |on, _, cx| {
                        studio::edit_output(&mixing, cx, |output| output.mono = on);
                    }),
            ),
        )
}

/// Looks for a model of headphones.
struct Search {
    guid: String,
    query: Entity<Input>,
}

/// Lets the person find their headphones among the models that have a correction.
pub fn search(guid: &str, window: &mut Window, cx: &mut App) {
    let guid = guid.to_owned();
    let now = studio(cx).settings.output(&guid).headphones.map(|h| h.name).unwrap_or_default();
    let dialog = cx.new(|cx| {
        let query = cx.new(|cx| {
            Input::new(t("Model of your headphones"), "Sennheiser HD 560S", &now, cx).icon(Icon::SEARCH)
        });
        cx.subscribe(&query, |_, _, _: &InputEvent, cx| cx.notify()).detach();
        Search { guid, query }
    });
    let query = dialog.read(cx).query.clone();
    dialog::open(dialog, window, cx);
    query.update(cx, |query, cx| query.focus(window, cx));
}

impl Render for Search {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx);
        let query = self.query.read(cx).text().to_owned();
        let found = headphones::search(&query, 60);
        let empty = found.is_empty();
        let lines: Vec<_> = found
            .into_iter()
            .enumerate()
            .map(|(i, model)| {
                let guid = self.guid.clone();
                row()
                    .id(i)
                    .flex_none()
                    .h(px(36.))
                    .px(px(12.))
                    .gap(px(10.))
                    .rounded(theme::TIGHT)
                    .cursor_pointer()
                    .hover(|s| s.bg(c.hover))
                    .focusable()
                    .tab_stop(true)
                    .focus_visible(|s| s.bg(c.hover))
                    .role(gpui::Role::Button)
                    .aria_label(model.name)
                    .child(div().flex_1().min_w_0().truncate().child(model.name))
                    .child(hint(cx).child(tf("measured by {}", &[&model.source])))
                    .on_click(move |_, window, cx| {
                        studio::edit_output(&guid, cx, |output| output.headphones = Some(model.correction()));
                        studio::switch_output(&guid, true, cx);
                        dialog::close(window, cx);
                    })
            })
            .collect();
        dialog::frame(t("Headphone correction"), px(520.), cx)
            .child(
                hint(cx).px(px(22.)).pb(px(12.)).child(t(
                    "Every model colours the sound in its own way. Measurements made by the community give yours back its balance.",
                )),
            )
            .child(div().px(px(22.)).child(self.query.clone()))
            .child(
                column()
                    .id("models")
                    .h(px(320.))
                    .px(px(10.))
                    .py(px(10.))
                    .overflow_y_scroll()
                    .children(lines)
                    .when(empty, |el| {
                        el.child(hint(cx).px(px(12.)).pt(px(6.)).child(if query.trim().is_empty() {
                            t("Type a few letters of the name.")
                        } else {
                            t("No measurement of this model. Try a shorter name.")
                        }))
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::super::console::curve_name;

    #[test]
    fn a_curve_without_a_key_has_a_name_too() {
        assert_eq!(curve_name(None).as_ref(), "Custom settings");
        assert_eq!(curve_name(Some("music")).as_ref(), "Music");
        assert_eq!(curve_name(Some("My curve")).as_ref(), "My curve");
    }
}
