//! The soundboard: a grid of pads. Each one plays in the headphones, and in the microphone too.

use super::hotkeys::{self, KeyField};
use super::wall;
use crate::live::live;
use crate::outside;
use crate::studio::{self, studio};
use crate::theme::{self, theme};
use crate::ui::input::{Input, InputEvent};
use crate::ui::{
    Dropdown, Icon, Item, MEDIUM, Menu, Range, STRONG, button, column, dial, dialog, hint, icon_button, row,
    slider, toggle,
};
use crate::window;
use gpui::{
    App, AppContext as _, BorrowAppContext, Bounds, Context, Entity, ExternalPaths, Global, Hsla,
    IntoElement, Pixels, Render, SharedString, Styled, Window, div, fill, linear_color_stop, linear_gradient,
    point, prelude::*, px, size,
};
use rustudio_audio::com::Com;
use rustudio_audio::decode::decode;
use rustudio_core::protocol::{Change, Failure, Order};
use rustudio_core::settings::{Action, MAX_PADS, Pad};
use rustudio_core::{look, t, text, tf, wav};
use rustudio_dsp::level::{integrated, peak};
use rustudio_dsp::{Flow, gain_to_db};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Smallest width of a pad, and the space between two of them.
const PAD: Pixels = px(160.);
const GAP: Pixels = px(8.);
/// Lines of the drawing of a sound.
const LINES: usize = 64;

/// Loudness every new sound is brought to, in LUFS: none makes anyone jump.
const LOUDNESS: f32 = -18.;

pub struct Sounds;

impl Sounds {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.observe(&studio::entity(cx), |_, _, cx| cx.notify()).detach();
        cx.observe_global::<Library>(|_, cx| cx.notify()).detach();
        Self
    }
}

/// Drawings of the sounds, by file name, and the number of files being read.
#[derive(Default)]
struct Library {
    outlines: HashMap<String, Rc<[f32]>>,
    adding: usize,
}

impl Global for Library {}

/// Drawing of a sound, once it has been read from its file.
fn outline(file: &str, cx: &mut App) -> Rc<[f32]> {
    if let Some(known) = cx.default_global::<Library>().outlines.get(file) {
        return known.clone();
    }
    let nothing: Rc<[f32]> = Rc::new([]);
    cx.default_global::<Library>().outlines.insert(file.to_owned(), nothing.clone());
    let path = studio(cx).folder.join("sounds").join(file);
    let reading = cx.background_executor().spawn(async move { wav::outline(&path, LINES).ok() });
    let file = file.to_owned();
    cx.spawn(async move |cx| {
        if let Some(outline) = reading.await {
            cx.update(|cx| {
                cx.update_global::<Library, _>(|library, _| library.outlines.insert(file, outline.into()));
            });
        }
    })
    .detach();
    nothing
}

/// Part of a sound without the silences around it: a pad has to answer at once.
fn trimmed(sound: &[[f32; 2]]) -> &[[f32; 2]] {
    const SILENCE: f32 = 0.0015;
    let heard = |frame: &[f32; 2]| peak(std::slice::from_ref(frame)) > SILENCE;
    let (Some(start), Some(last)) = (sound.iter().position(heard), sound.iter().rposition(heard)) else {
        return &[];
    };
    // A little is left at the end, for the last echo.
    &sound[start..(last + 1 + wav::RATE as usize / 20).min(sound.len())]
}

/// Gain that brings a sound to the common loudness, without going over the top.
fn gain_of(sound: &[[f32; 2]]) -> f32 {
    let wanted = LOUDNESS - integrated(sound, wav::RATE);
    let gain = wanted.min(-gain_to_db(peak(sound))).clamp(-24., 12.);
    (gain * 2.).round() / 2.
}

/// Copies a sound into the soundboard. It then no longer depends on the original file.
fn copy(path: &Path, folder: &Path) -> Result<(Pad, bool), Failure> {
    let _com = Com::new();
    let limit = wav::MAX_SECONDS * wav::RATE as usize;
    let whole = decode(path, limit).map_err(|_| Failure::NotASound)?;
    let sound = trimmed(&whole);
    if sound.is_empty() {
        return Err(Failure::NotASound);
    }
    std::fs::create_dir_all(folder)?;
    let time = std::time::UNIX_EPOCH.elapsed().unwrap_or_default().as_millis();
    let file = (0..)
        .map(|i| format!("sound-{time}-{i}.wav"))
        .find(|name| !folder.join(name).exists())
        .unwrap_or_default();
    wav::write(&folder.join(&file), sound)?;
    let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let seconds = sound.len() as f32 / wav::RATE as f32;
    Ok((Pad { name, file, gain: gain_of(sound), seconds, ..Pad::default() }, whole.len() == limit))
}

/// Adds files to the soundboard, one after the other.
fn add(paths: Vec<PathBuf>, cx: &mut App) {
    let folder = studio(cx).folder.join("sounds");
    cx.default_global::<Library>();
    cx.update_global::<Library, _>(|library, _| library.adding += paths.len());
    cx.spawn(async move |cx| {
        for path in paths {
            let folder = folder.clone();
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let copied = cx.background_executor().spawn(async move { copy(&path, &folder) }).await;
            cx.update(|cx| {
                cx.update_global::<Library, _>(|library, _| library.adding -= 1);
                let count = studio(cx).settings.sounds.pads.len();
                match copied {
                    _ if count >= MAX_PADS => window::say(Failure::TooMany.message(), cx),
                    Err(failure) => window::say(tf("{}: {}", &[&name, &failure.message()]), cx),
                    Ok((pad, cut)) => {
                        let color = (count % look::PALETTE.len()) as u8;
                        studio::change(Change::AddPad(Pad { color, ..pad }), cx);
                        if cut {
                            window::say(tf("Only the first five minutes of “{}” are kept.", &[&name]), cx);
                        }
                    }
                }
            });
        }
    })
    .detach();
}

/// A pad being moved.
struct Carried(u32);

struct Ghost(SharedString);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        super::ghost(self.0.clone(), cx)
    }
}

impl Render for Sounds {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx);
        let pads = studio(cx).settings.sounds.pads.clone();
        // As many pads as the width allows, all of the same size.
        let width = window.viewport_size().width - px(40. + 32.) + GAP;
        let columns = ((width / (PAD + GAP)) as usize).max(2);
        let lines: Vec<_> = pads
            .chunks(columns)
            .map(|line| {
                let missing = columns - line.len();
                row()
                    .gap(GAP)
                    .children(line.iter().map(|pad| self::pad(pad, cx).into_any_element()))
                    .children((0..missing).map(|_| div().flex_1().flex_basis(px(0.)).into_any_element()))
            })
            .collect();
        let empty = pads.is_empty();
        div().size_full().px(px(20.)).pb(px(20.)).child(
            column()
                .id("soundboard")
                .size_full()
                .rounded(theme::ROUND)
                .bg(c.surface)
                .border_1()
                .border_color(c.line)
                .drag_over::<ExternalPaths>(|s, _, _, cx| s.border_color(theme(cx).text))
                .on_drop(|paths: &ExternalPaths, _, cx| add(paths.paths().to_vec(), cx))
                .child(top(cx))
                .children(unheard(cx))
                .child(if empty {
                    nothing(cx).into_any_element()
                } else {
                    column()
                        .id("pads")
                        .flex_1()
                        .min_h_0()
                        .p(px(16.))
                        .gap(GAP)
                        .overflow_y_scroll()
                        .children(lines)
                        .into_any_element()
                }),
        )
    }
}

/// Where the sounds go, how loud, and the way to silence them all.
fn top(cx: &App) -> impl IntoElement + use<> {
    let c = theme(cx);
    let sounds = &studio(cx).settings.sounds;
    let (volume, to_voice, voice_volume) = (sounds.volume, sounds.to_voice, sounds.voice_volume);
    let set = |volume, to_voice, voice_volume, cx: &mut App| {
        studio::change(Change::Sounds { volume, to_voice, voice_volume }, cx);
    };
    let playing = !studio(cx).world.playing.is_empty();
    let adding = cx.try_global::<Library>().map_or(0, |l| l.adding);
    row()
        .flex_none()
        .h(px(56.))
        .px(px(16.))
        .gap(px(14.))
        .border_b_1()
        .border_color(c.line)
        .child(
            button("add", if adding > 0 { t("Adding…") } else { t("Add sounds") })
                .icon(Icon::ADD)
                .action()
                .disabled(adding > 0)
                .on_click(|_, window, cx| {
                    outside::choose_files(t("Add"), true, window, cx, |paths, _, cx| add(paths, cx))
                }),
        )
        .child(div().flex_1())
        .child(
            row().gap(px(8.)).child(Icon::HEADPHONES.show(px(17.), c.muted)).child(
                slider("volume", t("Volume in your headphones"), volume, 0., c.text)
                    .w(px(130.))
                    .on_change(move |volume, _, cx| set(volume, to_voice, voice_volume, cx)),
            ),
        )
        .child(wall(px(24.), cx))
        .child(
            row()
                .gap(px(9.))
                .child(div().text_color(c.muted).child(t("Into my microphone")))
                .child(
                    toggle("voice", t("Into my microphone"), to_voice)
                        .hint(t("The people you talk to hear your sounds too."))
                        .on_change(move |to_voice, _, cx| set(volume, to_voice, voice_volume, cx)),
                )
                .child(
                    slider(
                        "voice volume",
                        t("Volume in the microphone"),
                        voice_volume,
                        0.,
                        if to_voice { c.text } else { c.faint },
                    )
                    .w(px(110.))
                    .on_change(move |voice_volume, _, cx| set(volume, to_voice, voice_volume, cx)),
                ),
        )
        .child(wall(px(24.), cx))
        .child(
            button("stop", t("Stop all"))
                .icon(Icon::STOP)
                .disabled(!playing)
                .on_click(|_, _, cx| studio::order(Order::StopSounds, cx)),
        )
}

/// Sounds reach the microphone through the effect: says when it is not there.
fn unheard(cx: &App) -> Option<impl IntoElement + use<>> {
    let c = theme(cx);
    let studio = studio(cx);
    let device = studio.world.default_device(Flow::Input)?;
    if !studio.settings.sounds.to_voice || studio.has_effect(&device.guid) {
        return None;
    }
    let guid = device.guid.clone();
    Some(
        row()
            .flex_none()
            .px(px(16.))
            .py(px(8.))
            .gap(px(10.))
            .border_b_1()
            .border_color(c.line)
            .child(Icon::INFO.show(px(16.), c.muted))
            .child(div().flex_1().text_color(c.muted).child(tf(
                "Nobody else hears your sounds yet: Rustudio is not installed on “{}”.",
                &[&device.name],
            )))
            .child(button("install", t("Install it")).on_click(move |_, _, cx| {
                studio::order(Order::Manage { guid: guid.clone(), on: true }, cx);
            })),
    )
}

/// First visit.
fn nothing(cx: &App) -> impl IntoElement + use<> {
    let c = theme(cx);
    column()
        .flex_1()
        .m(px(16.))
        .rounded(theme::SOFT)
        .border_1()
        .border_dashed()
        .border_color(c.strong_line)
        .items_center()
        .justify_center()
        .gap(px(10.))
        .child(Icon::MEDIA.show(px(34.), c.faint))
        .child(div().text_size(theme::TITLE).font_weight(STRONG).child(t("Drop your sounds here")))
        .child(div().max_w(px(430.)).text_center().text_color(c.muted).child(t(
            "MP3, WAV, FLAC, AAC, or the sound of a video. One press plays them in your headphones and in your microphone.",
        )))
}

/// Since when a sound plays, if it does.
fn since(pad: &Pad, cx: &App) -> Option<Instant> {
    let studio = studio(cx);
    let playing = studio.world.playing.iter().find(|p| p.pad == pad.id)?;
    studio.seen.checked_sub(Duration::from_secs_f32(playing.at.max(0.)))
}

fn pad(pad: &Pad, cx: &mut App) -> impl IntoElement + use<> {
    let c = theme(cx);
    let outline = outline(&pad.file, cx);
    let since = since(pad, cx);
    let ring = crate::ui::control::focus_ring(cx);
    let ground = theme::plate(look::color(pad.color));
    let light = ground.blend(gpui::white().opacity(0.14));
    let face = |top: Hsla| linear_gradient(180., linear_color_stop(top, 0.), linear_color_stop(ground, 0.7));
    let keys = studio(cx).settings.hotkeys.iter().find(|h| h.action == Action::PlayPad(pad.id));
    let keys = keys.map(|h| hotkeys::words(h.keys).join(" + "));
    let group: SharedString = format!("pad {}", pad.id).into();
    let (id, name): (u32, SharedString) = (pad.id, pad.name.clone().into());
    let (seconds, repeat) = (pad.seconds.max(0.1), pad.repeat);
    let drawing = live(move |bounds, live, window, cx| {
        let part = since.map(|start| start.elapsed().as_secs_f32() / seconds);
        let part = part.map(|p| if repeat { p.fract() } else { p.min(1.) });
        if part.is_some() {
            live.go_on();
        }
        paint_sound(bounds, &outline, part, window, cx);
    });
    let own = pad.clone();
    let menu = move |_: &mut Window, _: &mut App| pad_menu(&own);
    let more = Dropdown::new(
        "more",
        t("More choices"),
        |_, _, cx| {
            let ink = theme(cx).on_plate;
            row()
                .w(px(28.))
                .h(px(22.))
                .justify_center()
                .rounded(theme::TIGHT)
                .hover(|s| s.bg(ink.opacity(0.14)))
                .child(Icon::MORE.show(px(16.), ink))
        },
        menu.clone(),
    );
    let plate = column()
        .id("plate")
        .h(px(92.))
        .px(px(11.))
        .pt(px(9.))
        .pb(px(8.))
        .justify_between()
        .rounded(theme::SOFT)
        .bg(face(light))
        .text_color(c.on_plate)
        .cursor_pointer()
        .hover(move |s| s.bg(face(light.blend(gpui::white().opacity(0.14)))))
        .active(move |s| s.bg(ground.blend(c.on_plate.opacity(0.12))))
        .role(gpui::Role::Button)
        .aria_label(name.clone())
        .focusable()
        .tab_stop(true)
        .focus_visible(|s| s.shadow(ring))
        .child(
            row()
                .items_start()
                .gap(px(6.))
                .child(div().flex_1().min_w_0().truncate().font_weight(STRONG).child(name.clone()))
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .h(px(22.))
                        .min_w(px(28.))
                        .child(
                            row()
                                .h(px(18.))
                                .justify_end()
                                .text_size(theme::SMALL)
                                .font_weight(MEDIUM)
                                .text_color(c.on_plate.opacity(0.7))
                                .group_hover(group.clone(), |s| s.opacity(0.))
                                .children(keys),
                        )
                        .child(div().absolute().right_0().top_0().occlude().child(more.shy(group.clone()))),
                ),
        )
        .child(
            row().items_end().gap(px(10.)).child(drawing.flex_1().h(px(30.))).child(
                row()
                    .gap(px(4.))
                    .text_size(theme::SMALL)
                    .font_weight(MEDIUM)
                    .text_color(c.on_plate.opacity(0.7))
                    .when(pad.repeat, |el| el.child(Icon::REPEAT.show(px(12.), c.on_plate.opacity(0.7))))
                    .child(length(pad.seconds)),
            ),
        )
        .on_drag(Carried(id), {
            let name = name.clone();
            move |_, _, _, cx| cx.new(|_| Ghost(name.clone()))
        })
        .drag_over::<Carried>(|s, _, _, cx| s.shadow(crate::ui::control::focus_ring(cx)))
        .on_drop(move |carried: &Carried, _, cx| {
            let place = studio(cx).settings.sounds.pads.iter().position(|p| p.id == id);
            if let Some(to) = place.filter(|_| carried.0 != id) {
                studio::change(Change::MovePad { id: carried.0, to }, cx);
            }
        })
        .on_click(move |_, _, cx| studio::order(Order::Play(id), cx));
    div()
        .flex_1()
        .flex_basis(px(0.))
        .min_w_0()
        .group(group.clone())
        .child(Dropdown::new(group, name, move |_, _, _| plate, menu).aside())
}

/// Length of a sound: « 4 s », « 1:12 ».
fn length(seconds: f32) -> String {
    match seconds.round() as u32 {
        0 => tf("{} s", &[&text::number(seconds.max(0.1), 1)]),
        s if s < 60 => tf("{} s", &[&s]),
        s => format!("{}:{:02}", s / 60, s % 60),
    }
}

/// The sound as lines around a middle, those already played in full ink.
fn paint_sound(bounds: Bounds<Pixels>, outline: &[f32], part: Option<f32>, window: &mut Window, cx: &App) {
    const PITCH: Pixels = px(3.);
    let ink = theme(cx).on_plate;
    let count = (bounds.size.width / PITCH) as usize;
    if outline.is_empty() || count == 0 {
        return;
    }
    let loudest = outline.iter().fold(0.05f32, |a, b| a.max(*b));
    for i in 0..count {
        let level = outline[i * outline.len() / count] / loudest;
        let height = (bounds.size.height * level.sqrt()).max(px(2.));
        let at = point(bounds.left() + PITCH * i as f32, bounds.center().y - height / 2.);
        let played = part.is_some_and(|p| (i as f32) < p * count as f32);
        let strength = if played { 1. } else { 0.36 };
        window.paint_quad(fill(Bounds::new(at, size(px(2.), height)), ink.opacity(strength)));
    }
}

fn pad_menu(pad: &Pad) -> Menu {
    let looped = Pad { repeat: !pad.repeat, ..pad.clone() };
    let (editing, id) = (pad.clone(), pad.id);
    Menu::new()
        .item(Item::new(t("Edit…"), move |window, cx| edit(&editing, window, cx)).icon(Icon::EDIT))
        .item(
            Item::new(t("Play in a loop"), move |_, cx| studio::change(Change::Pad(looped.clone()), cx))
                .icon(Icon::REPEAT)
                .chosen(pad.repeat),
        )
        .rule()
        .item(
            Item::new(t("Delete"), move |_, cx| studio::change(Change::RemovePad(id), cx))
                .icon(Icon::DELETE)
                .danger(),
        )
}

/// Names of the palette, for those who cannot see it.
pub fn color_name(index: usize) -> &'static str {
    use rustudio_core::text;
    const NAMES: [&str; look::PALETTE.len()] = [
        text!("Rust"),
        text!("Brass"),
        text!("Olive"),
        text!("Verdigris"),
        text!("Sky"),
        text!("Lavender"),
        text!("Rose"),
        text!("Steel"),
    ];
    NAMES[index % NAMES.len()]
}

/// Squares of colour, one of which is chosen.
pub fn palette(now: u8, cx: &App, choose: impl Fn(u8, &mut Window, &mut App) + 'static) -> impl IntoElement {
    let c = theme(cx);
    let choose = Rc::new(choose);
    let squares = look::PALETTE.iter().enumerate().map(move |(i, color)| {
        let (choose, ring) = (choose.clone(), crate::ui::control::focus_ring(cx));
        let on = usize::from(now) % look::PALETTE.len() == i;
        row()
            .id(("color", i))
            .size(px(28.))
            .justify_center()
            .rounded(theme::SOFT)
            .bg(theme::plate(*color))
            .cursor_pointer()
            .hover(|s| s.opacity(0.85))
            .role(gpui::Role::RadioButton)
            .aria_label(t(color_name(i)))
            .aria_selected(on)
            .focusable()
            .tab_stop(true)
            .focus_visible(|s| s.shadow(ring))
            .when(on, |el| el.child(Icon::CHECK.show(px(15.), c.on_plate)))
            .on_click(move |_, window, cx| choose(i as u8, window, cx))
    });
    row().gap(px(6.)).children(squares)
}

/// Everything about a sound.
struct Sheet {
    id: u32,
    name: Entity<Input>,
    keys: Entity<KeyField>,
}

fn edit(pad: &Pad, window: &mut Window, cx: &mut App) {
    let (id, now) = (pad.id, pad.name.clone());
    let dialog = cx.new(|cx| {
        cx.observe(&studio::entity(cx), |_, _, cx| cx.notify()).detach();
        let name = cx.new(|cx| Input::new(t("Name of the sound"), t("Name of the sound"), &now, cx));
        cx.subscribe_in(&name, window, |sheet: &mut Sheet, name, event, window, cx| match event {
            InputEvent::Changed => {
                let name = name.read(cx).text().to_owned();
                sheet.change(cx, |pad| pad.name = name);
            }
            InputEvent::Accepted => dialog::close(window, cx),
        })
        .detach();
        let keys = cx.new(|cx| KeyField::new(Action::PlayPad(id), cx));
        Sheet { id, name, keys }
    });
    dialog::open(dialog, window, cx);
}

impl Sheet {
    fn pad(&self, cx: &App) -> Option<Pad> {
        studio(cx).settings.sounds.pads.iter().find(|p| p.id == self.id).cloned()
    }

    fn change(&self, cx: &mut App, edit: impl FnOnce(&mut Pad)) {
        if let Some(mut pad) = self.pad(cx) {
            edit(&mut pad);
            studio::change(Change::Pad(pad), cx);
        }
    }
}

const GAIN: Range = Range::new(-40., 12., 0.5);

impl Render for Sheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx);
        let pad = self.pad(cx).unwrap_or_default();
        let this = cx.weak_entity();
        let set = move |edit: fn(&mut Pad, f32)| {
            let this = this.clone();
            move |value: f32, cx: &mut App| {
                let _ = this.update(cx, |sheet, cx| sheet.change(cx, |pad| edit(pad, value)));
            }
        };
        let (looped, again, colored) =
            (set(|p, x| p.repeat = x > 0.5), set(|p, x| p.toggle = x > 0.5), set(|p, x| p.color = x as u8));
        let line = |name: &'static str| {
            row().min_h(px(40.)).gap(px(14.)).child(div().flex_1().text_color(c.muted).child(name))
        };
        let playing = since(&pad, cx).is_some();
        let id = self.id;
        dialog::frame(t("Sound"), px(460.), cx)
            .child(
                column()
                    .px(px(22.))
                    .pt(px(4.))
                    .gap(px(8.))
                    .child(self.name.clone())
                    .child(line(t("Colour")).child(palette(pad.color, cx, move |color, _, cx| {
                        colored(f32::from(color), cx);
                    })))
                    .child(line(t("Shortcut")).child(self.keys.clone()))
                    .child(
                        line(t("Play in a loop")).child(
                            toggle("loop", t("Play in a loop"), pad.repeat)
                                .on_change(move |on, _, cx| looped(f32::from(u8::from(on)), cx)),
                        ),
                    )
                    .child(
                        line(t("A second press stops it")).child(
                            toggle("again", t("A second press stops it"), pad.toggle)
                                .hint(t("Off, each press starts the sound again."))
                                .on_change(move |on, _, cx| again(f32::from(u8::from(on)), cx)),
                        ),
                    )
                    .child(
                        row()
                            .gap(px(14.))
                            .child(
                                column().flex_1().child(div().text_color(c.muted).child(t("Volume"))).child(
                                    hint(cx).child(t("Already set so that all your sounds are as loud.")),
                                ),
                            )
                            .child(
                                dial::bare("gain", t("Volume"), GAIN, pad.gain, text::gain)
                                    .usual(0.)
                                    .color(Some(c.text))
                                    .on_change(set(|p, x| p.gain = x)),
                            ),
                    ),
            )
            .child(
                dialog::buttons()
                    .child(icon_button("delete", Icon::DELETE, t("Delete")).on_click(move |_, window, cx| {
                        dialog::close(window, cx);
                        studio::change(Change::RemovePad(id), cx);
                    }))
                    .child(div().flex_1())
                    .child(
                        button("listen", if playing { t("Stop") } else { t("Listen") })
                            .icon(if playing { Icon::STOP } else { Icon::PLAY })
                            .on_click(move |_, _, cx| studio::order(Order::Play(id), cx)),
                    )
                    .child(
                        button("done", t("Done"))
                            .action()
                            .on_click(|_, window, cx| dialog::close(window, cx)),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(seconds: f32, level: f32) -> Vec<[f32; 2]> {
        let count = (seconds * wav::RATE as f32) as usize;
        (0..count).map(|i| [level * (i as f32 * 0.13).sin(); 2]).collect()
    }

    #[test]
    fn silences_around_a_sound_are_removed() {
        let rate = wav::RATE as usize;
        let sound = [vec![[0.; 2]; rate], tone(0.5, 0.3), vec![[0.; 2]; rate]].concat();
        let kept = trimmed(&sound).len();
        assert!(kept.abs_diff(rate / 2 + rate / 20) < 100, "{kept}");
        assert!(trimmed(&[[0.; 2]; 100]).is_empty() && trimmed(&[]).is_empty());
        assert_eq!(trimmed(&sound[rate..rate + rate / 2]).len(), rate / 2 - 1, "only the zero of the start");
    }

    #[test]
    fn every_sound_comes_to_the_same_loudness() {
        for level in [0.05, 0.2, 0.9] {
            let sound = tone(1., level);
            let gain = gain_of(&sound);
            let after = integrated(&sound, wav::RATE) + gain;
            assert!((after - LOUDNESS).abs() < 0.3, "{level}: {after}");
        }
        // A short click among silence: loud enough already at its top.
        let mut click = vec![[0.; 2]; wav::RATE as usize];
        click[100] = [1.; 2];
        assert_eq!(gain_of(&click), 0.);
    }

    #[test]
    fn a_length_reads_at_a_glance() {
        assert_eq!([0.34, 1.4, 42., 72.].map(length), ["0.3 s", "1 s", "42 s", "1:12"]);
    }

    #[test]
    fn a_file_becomes_a_pad_of_its_own() {
        let folder = std::env::temp_dir().join(format!("rustudio-pads-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("Door bell.wav");
        wav::write(&file, &tone(0.5, 0.2)).unwrap();
        let (pad, cut) = copy(&file, &folder.join("sounds")).unwrap();
        assert_eq!((pad.name.as_str(), cut), ("Door bell", false));
        assert!((pad.seconds - 0.5).abs() < 0.01 && rustudio_core::archive::is_plain(&pad.file));
        assert!(wav::read(&folder.join("sounds").join(&pad.file)).unwrap().len() > 20_000);
        std::fs::write(&file, "not a sound").unwrap();
        assert_eq!(copy(&file, &folder.join("sounds")).unwrap_err(), Failure::NotASound);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
