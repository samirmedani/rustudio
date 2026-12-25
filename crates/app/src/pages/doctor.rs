//! « Why do I hear nothing? » One sentence on how things are, then what one complains about: the
//! likely causes one after the other, and a try. The figures stay closed.

use super::Page;
use super::console::form_icon;
use super::voice::verdict;
use crate::live::{self, Source, live as moving};
use crate::outside;
use crate::playback::Playback;
use crate::studio::{self, studio};
use crate::theme::{self, theme};
use crate::ui::{Icon, MEDIUM, STRONG, button, column, graph, hint, meter, row, toggle};
use crate::window;
use gpui::{
    AnyElement, App, Context, Div, IntoElement, Render, SharedString, Styled, Window, div, prelude::*, px,
};
use rustudio_core::doctor::{Area, Finding, Problem, Remedy, Weight, examine};
use rustudio_core::protocol::{Device, Effect, Order, World};
use rustudio_core::{Settings, t, text, tf};
use rustudio_dsp::Flow;
use rustudio_link::Status;
use std::f32::consts::TAU;
use std::time::Duration;

/// Where one downloads Rustudio.
const DOWNLOAD: &str = "https://github.com/samirmedani/rustudio/releases/latest";

pub struct Doctor {
    /// What the effect of each device says of itself, by short identifier.
    states: Vec<(String, Status)>,
    /// Side of the test sound being played: the left one, or not.
    sound: Option<(bool, Playback)>,
    /// Bluetooth microphone one has agreed to open.
    agreed: bool,
    /// What one complains about, or nothing to see everything.
    problem: Option<Problem>,
    /// Causes already ruled out, by title.
    skipped: Vec<String>,
    /// The figures are shown.
    details: bool,
}

impl Doctor {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.observe(&studio::entity(cx), |page, _, cx| {
            page.listen(cx);
            cx.notify();
        })
        .detach();
        cx.spawn(async move |this, cx| {
            while this.update(cx, |page, cx| page.look(cx)).is_ok() {
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
        })
        .detach();
        let page = Self {
            states: Vec::new(),
            sound: None,
            agreed: false,
            problem: None,
            skipped: Vec::new(),
            details: false,
        };
        page.listen(cx);
        page
    }

    /// Things that change without anyone telling: the effects, and the settings of Windows.
    fn look(&mut self, cx: &mut Context<Self>) {
        studio::order(Order::Examine, cx);
        let studio = studio(cx);
        let managed = studio.world.devices.iter().filter(|d| studio.settings.is_managed(&d.guid));
        let guids: Vec<String> = managed.map(|d| d.guid.clone()).collect();
        self.states = guids.into_iter().filter_map(|g| live::status(&g, cx).map(|s| (g, s))).collect();
        cx.notify();
    }

    /// Microphone that may be opened here: a Bluetooth one changes the sound of its headset.
    fn microphone(&self, cx: &App) -> Option<Device> {
        let world = &studio(cx).world;
        let device = world.default_device(Flow::Input).filter(|_| !world.microphone_denied);
        device.filter(|d| !d.bluetooth || self.agreed).cloned()
    }

    fn listen(&self, cx: &App) {
        live::open(self.microphone(cx).map(|d| d.guid).as_deref(), cx);
    }

    /// Plays the test sound in one ear, or stops it.
    fn play(&mut self, left: bool, cx: &mut Context<Self>) {
        if self.sound.take().is_none_or(|(side, _)| side != left) {
            let output = studio(cx).world.default_device(Flow::Output).map(|d| d.guid.clone());
            let output = output.map(|guid| rustudio_audio::device::id_of(Flow::Output, &guid));
            self.sound = Some((left, Playback::new(chime(left), SECOND as u32, output)));
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_millis(100)).await;
                    let over = this.update(cx, |page, cx| {
                        let over = page.sound.as_ref().is_none_or(|(_, sound)| sound.is_over());
                        if over {
                            page.sound = None;
                            cx.notify();
                        }
                        over
                    });
                    if over.unwrap_or(true) {
                        break;
                    }
                }
            })
            .detach();
        }
        cx.notify();
    }
}

const SECOND: f32 = 48_000.;

/// Two soft notes in one ear.
fn chime(left: bool) -> Vec<[f32; 2]> {
    let note = |t: f32, hz: f32| {
        let body = (t * hz * TAU).sin() + 0.35 * (t * hz * 2. * TAU).sin() * (-t * 9.).exp();
        if t < 0. { 0. } else { (t * 120.).min(1.) * (-t * 5.).exp() * body }
    };
    let sound = |i: usize| {
        let t = i as f32 / SECOND;
        let x = 0.1 * (note(t, 523.25) + note(t - 0.16, 783.99));
        if left { [x, 0.] } else { [0., x] }
    };
    (0..(1.3 * SECOND) as usize).map(sound).collect()
}

fn cure(remedy: Remedy, cx: &mut App) {
    let page = match remedy {
        Remedy::Order(order) => return studio::order(order, cx),
        Remedy::Change(change) => return studio::change(change, cx),
        Remedy::Shortcuts => return window::go(Page::Hotkeys, cx),
        Remedy::Windows(page) => page,
        Remedy::Download => DOWNLOAD,
    };
    outside::open(page, cx);
}

impl Render for Doctor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx);
        let found = examine(&studio(cx).world, &studio(cx).settings);
        let page = column()
            .size_full()
            .rounded(theme::ROUND)
            .bg(c.surface)
            .border_1()
            .border_color(c.line)
            .child(self.top(&found, cx))
            .child(self.problems(cx));
        let body = column().id("areas").flex_1().min_h_0().overflow_y_scroll();
        let body = match self.problem {
            Some(problem) => {
                let causes: Vec<&Finding> = found.iter().filter(|f| problem.may_come_from(f)).collect();
                body.child(self.cause(problem, &causes, cx)).child(self.tries(problem, cx))
            }
            None => {
                // The first serious one is already at the top.
                let rest = &found[usize::from(found.first().is_some_and(is_serious))..];
                body.children(Area::ALL.map(|area| self::area(area, rest, &found, cx)))
                    .child(self.details(cx))
            }
        };
        row().size_full().px(px(20.)).pb(px(20.)).child(page.child(body))
    }
}

fn is_serious(finding: &Finding) -> bool {
    finding.weight == Weight::Serious
}

fn title(words: impl Into<SharedString>) -> Div {
    div().text_size(theme::LARGE).font_weight(STRONG).child(words.into())
}

impl Doctor {
    /// How things are, in one sentence, and the button that puts the worst right.
    fn top(&self, found: &[Finding], cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme(cx);
        let surprises = found.iter().filter(|f| f.weight == Weight::Surprise).count();
        let worst = found.first().filter(|f| is_serious(f));
        let (icon, color, words, more): (_, _, SharedString, SharedString) = match (worst, surprises) {
            (Some(f), _) => (Icon::ALERT, c.bad(), f.title.clone().into(), f.words.clone().into()),
            (None, 0) => (
                Icon::CHECKED,
                c.good(),
                t("All is well").into(),
                t("The sound goes where you want it.").into(),
            ),
            (None, _) => (
                Icon::CHECKED,
                c.good(),
                t("All is well").into(),
                t("Something below may surprise you, but nothing is blocked.").into(),
            ),
        };
        // While one looks into a problem, the button is next to its cause.
        let cure_it = worst.filter(|_| self.problem.is_none()).and_then(|f| f.remedy.clone());
        row()
            .flex_none()
            .px(px(18.))
            .py(px(14.))
            .gap(px(14.))
            .child(icon.show(px(28.), color))
            .child(column().flex_1().min_w_0().gap(px(2.)).child(title(words)).child(hint(cx).child(more)))
            .children(cure_it.map(|(words, remedy)| {
                button("cure", words).action().on_click(move |_, _, cx| cure(remedy.clone(), cx))
            }))
            .child(
                button("repair", t("Check and repair"))
                    .hint(t("Puts back every volume, every output and every effect as you have set them."))
                    .on_click(|_, _, cx| studio::order(Order::Repair, cx)),
            )
    }

    /// What one comes to complain about.
    fn problems(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme(cx);
        let ring = crate::ui::control::focus_ring(cx);
        row()
            .flex_none()
            .items_stretch()
            .px(px(18.))
            .pb(px(16.))
            .gap(px(10.))
            .border_b_1()
            .border_color(c.line)
            .children(Problem::ALL.map(|problem| {
                let (icon, name) = match problem {
                    Problem::HearNothing => (Icon::SPEAKER_OFF, t("I hear nothing")),
                    Problem::NobodyHears => (Icon::MICROPHONE_OFF, t("Nobody hears me")),
                    Problem::BadSound => (Icon::WARNING, t("The sound is bad")),
                };
                let on = self.problem == Some(problem);
                let ink = if on { c.on_chosen } else { c.text };
                let ring = ring.clone();
                row()
                    .id(name)
                    .flex_1()
                    .h(px(54.))
                    .justify_center()
                    .gap(px(10.))
                    .rounded(theme::SOFT)
                    .border_1()
                    .border_color(if on { c.chosen } else { c.strong_line })
                    .bg(if on { c.chosen } else { c.raised })
                    .text_color(ink)
                    .font_weight(STRONG)
                    .cursor_pointer()
                    .when(!on, |el| el.hover(|s| s.bg(c.hover)))
                    .role(gpui::Role::Button)
                    .aria_label(name)
                    .aria_toggled(if on { gpui::Toggled::True } else { gpui::Toggled::False })
                    .focusable()
                    .tab_stop(true)
                    .focus_visible(move |s| s.shadow(ring))
                    .child(icon.show(px(20.), ink))
                    .child(name)
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.problem = (!on).then_some(problem);
                        page.skipped.clear();
                        page.sound = None;
                        cx.notify();
                    }))
            }))
    }

    /// One possible cause at a time, the likeliest first.
    fn cause(&self, problem: Problem, causes: &[&Finding], cx: &mut Context<Self>) -> Div {
        let c = theme(cx);
        let block = column().p(px(18.)).gap(px(12.)).border_b_1().border_color(c.line);
        let left: Vec<_> = causes.iter().filter(|f| !self.skipped.contains(&f.title)).collect();
        let Some(first) = left.first() else {
            let words = if causes.is_empty() {
                t("Rustudio finds nothing wrong on this side. Try it below.")
            } else {
                t("Rustudio sees no other cause. Try it below.")
            };
            return block.child(row().gap(px(10.)).child(Icon::CHECK.show(px(16.), c.good())).child(words));
        };
        let skipped = first.title.clone();
        block
            .child(title(if is_serious(first) && problem != Problem::BadSound {
                t("Here is why")
            } else {
                t("This may be why")
            }))
            .child(finding(0, first, cx))
            .child(
                row()
                    .gap(px(12.))
                    .child(button("other", t("It is not that")).quiet().on_click(cx.listener(
                        move |page, _, _, cx| {
                            page.skipped.push(skipped.clone());
                            cx.notify();
                        },
                    )))
                    .children(match left.len() - 1 {
                        0 => None,
                        1 => Some(hint(cx).child(t("One other possible cause after this one"))),
                        n => Some(hint(cx).child(tf("{} other possible causes after this one", &[&n]))),
                    }),
            )
    }

    /// Figures, and what to send when one asks for help. Closed until somebody wants them.
    fn details(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme(cx);
        let open = self.details;
        let states = self.states.clone();
        column()
            .flex_none()
            .child(
                row()
                    .px(px(10.))
                    .py(px(8.))
                    .child(
                        button("details", t("Technical details"))
                            .quiet()
                            .icon(if open { Icon::DOWN } else { Icon::NEXT })
                            .on_click(cx.listener(|page, _, _, cx| {
                                page.details = !page.details;
                                cx.notify();
                            })),
                    )
                    .child(div().flex_1())
                    .when(open, |el| {
                        el.child(
                            button("report", t("Copy the report"))
                                .quiet()
                                .icon(Icon::COPY)
                                .hint(t(
                                    "A few lines to paste when you ask for help. They name no device and no program.",
                                ))
                                .on_click(move |_, _, cx| {
                                    let report = report(&studio(cx).world, &studio(cx).settings, &states);
                                    outside::copy(report, cx);
                                    window::say(t("The report is in the clipboard."), cx);
                                }),
                        )
                    }),
            )
            .when(open, |el| {
                el.children(self.engine_room(cx).map(|room| div().border_t_1().border_color(c.line).child(room)))
            })
    }

    /// Figures of each effect, for those who like to know.
    fn engine_room(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let c = theme(cx);
        let world = &studio(cx).world;
        let cell = |width: f32| div().w(px(width)).flex_none();
        let lines: Vec<Div> = self
            .states
            .iter()
            .filter_map(|(guid, s)| {
                let device = world.device(guid)?;
                let rate = s.rate.max(1) as f32;
                let ms = |frames: u32| text::duration(frames as f32 * 1_000. / rate);
                let channels = match s.channels {
                    1 => t("mono").to_owned(),
                    2 => t("stereo").to_owned(),
                    n => tf("{} channels", &[&n]),
                };
                let format = format!("{}, {channels}", text::hertz(rate));
                Some(
                    row()
                        .h(px(30.))
                        .border_t_1()
                        .border_color(c.line)
                        .child(div().flex_1().min_w_0().truncate().pr(px(10.)).child(device.name.clone()))
                        .child(cell(136.).child(format))
                        .child(cell(76.).child(ms(s.block)))
                        .child(cell(86.).child(ms(s.latency)))
                        .child(cell(86.).child(tf("{}%", &[&text::number(s.load() * 100., 2)])))
                        .child(
                            cell(48.)
                                .when(s.faults > 0, |el| el.text_color(c.careful()))
                                .child(s.faults.to_string()),
                        ),
                )
            })
            .collect();
        (!lines.is_empty()).then(|| {
            column()
                .px(px(18.))
                .py(px(14.))
                .text_size(px(13.))
                .child(
                    row()
                        .h(px(26.))
                        .text_size(theme::SMALL)
                        .text_color(c.muted)
                        .child(div().flex_1().child(t("Effects at work")))
                        .child(cell(136.).child(t("Format")))
                        .child(cell(76.).child(t("Block")))
                        .child(cell(86.).child(t("Added delay")))
                        .child(cell(86.).child(t("One core")))
                        .child(cell(48.).child(t("Errors"))),
                )
                .children(lines)
        })
    }

    /// Hearing for oneself, then the last resort.
    fn tries(&self, problem: Problem, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme(cx);
        let part =
            |name: &'static str| column().flex_1().min_w_0().p(px(18.)).gap(px(12.)).child(title(name));
        let named = |flow| studio(cx).world.default_device(flow).map(|d| d.name.clone());
        let (output, input) = (named(Flow::Output), named(Flow::Input));
        let (first, second) = match problem {
            Problem::HearNothing => (
                part(t("Do you hear it?")).child(self.ears(cx)).children(output.map(|name| {
                    hint(cx).child(tf(
                        "You hear these sounds, but not a program? Choose “{}” in the settings of that program.",
                        &[&name],
                    ))
                })),
                restart(part(t("Nothing plays any more?")), cx),
            ),
            Problem::NobodyHears => (
                part(t("Do they hear you?")).child(self.voice(cx)),
                part(t("The line moves, but nobody hears you?")).children(input.map(|name| {
                    hint(cx).child(tf(
                        "The program probably uses another microphone. In its sound settings, choose “{}”.",
                        &[&name],
                    ))
                })),
            ),
            Problem::BadSound => (
                part(t("Does it come from Rustudio?")).child(self.compare(cx)),
                restart(part(t("Does the sound crackle or stop?")), cx),
            ),
        };
        row()
            .flex_none()
            .items_stretch()
            .child(first)
            .child(div().w(px(1.)).flex_none().bg(c.line))
            .child(second)
    }

    /// The output without its effects, to know where a bad sound comes from.
    fn compare(&self, cx: &App) -> AnyElement {
        let studio = studio(cx);
        let device = studio.world.default_device(Flow::Output);
        let Some(device) = device.filter(|d| studio.has_effect(&d.guid)) else {
            return hint(cx)
                .child(t("Rustudio changes nothing in the sound of this output: the cause is elsewhere."))
                .into_any_element();
        };
        let guid = device.guid.clone();
        let on = studio.settings.output(&guid).on;
        column()
            .gap(px(12.))
            .child(hint(cx).child(t(
                "Turn the effects off for a moment. If the sound stays bad, the cause is elsewhere: the program, the cable or the headphones.",
            )))
            .child(
                row()
                    .gap(px(10.))
                    .child(
                        toggle("compare", t("Effects of this output"), on)
                            .on_change(move |on, _, cx| studio::switch_output(&guid, on, cx)),
                    )
                    .child(tf("Effects of “{}”", &[&device.name])),
            )
            .into_any_element()
    }

    /// A sound on each side, and the level that leaves the computer.
    fn ears(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = theme(cx);
        let Some(device) = studio(cx).world.default_device(Flow::Output) else {
            return hint(cx).child(t("No sound output is connected.")).into_any_element();
        };
        let ladder = |source| meter::ladder(source).w(px(8.)).h_full();
        let sides = [Source::Left(device.guid.clone()), Source::Right(device.guid.clone())].map(ladder);
        let words = tf("One ear at a time, on “{}”.", &[&device.name]);
        let ring = crate::ui::control::focus_ring(cx);
        let ear = |left: bool| {
            let on = self.sound.as_ref().is_some_and(|(side, _)| *side == left);
            let name = if left { t("Left") } else { t("Right") };
            let ink = if on { c.on_chosen } else { c.text };
            column()
                .id(name)
                .flex_1()
                .h_full()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .rounded(theme::SOFT)
                .border_1()
                .border_color(if on { c.chosen } else { c.strong_line })
                .bg(if on { c.chosen } else { c.raised })
                .text_color(ink)
                .cursor_pointer()
                .when(!on, |el| el.hover(|s| s.bg(c.hover)))
                .role(gpui::Role::Button)
                .aria_label(name)
                .focusable()
                .tab_stop(true)
                .focus_visible({
                    let ring = ring.clone();
                    move |s| s.shadow(ring)
                })
                .child(if on { Icon::STOP } else { Icon::PLAY }.show(px(20.), ink))
                .child(div().font_weight(MEDIUM).child(name))
                .on_click(cx.listener(move |page, _, _, cx| page.play(left, cx)))
        };
        let [left, right] = sides;
        column()
            .gap(px(12.))
            .child(hint(cx).child(words))
            .child(
                row()
                    .h(px(84.))
                    .gap(px(10.))
                    .items_stretch()
                    .child(left)
                    .child(ear(true))
                    .child(ear(false))
                    .child(right),
            )
            .into_any_element()
    }

    /// The voice as it goes by.
    fn voice(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = theme(cx);
        let world = &studio(cx).world;
        let Some(default) = world.default_device(Flow::Input) else {
            return hint(cx).child(t("No microphone is connected.")).into_any_element();
        };
        if world.microphone_denied {
            return hint(cx).child(t("Windows does not let programs use the microphone.")).into_any_element();
        }
        let Some(device) = self.microphone(cx) else {
            let agree = cx.listener(|page: &mut Self, _, _, cx| {
                page.agreed = true;
                page.listen(cx);
                cx.notify();
            });
            return column()
                .gap(px(12.))
                .child(hint(cx).child(t(
                    "While its microphone is open, a Bluetooth headset plays everything in phone quality.",
                )))
                .child(row().child(button("agree", t("Try this microphone")).on_click(agree)))
                .into_any_element();
        };
        let guid = device.guid.clone();
        column()
            .gap(px(12.))
            .child(hint(cx).child(tf("Say a few words into “{}”: the line has to move.", &[&default.name])))
            .child(
                div()
                    .h(px(72.))
                    .rounded(theme::SOFT)
                    .bg(c.well)
                    .child(graph::voice(guid.clone(), None).size_full()),
            )
            .child(
                moving(move |bounds, live, window, cx| verdict(bounds, live, &guid, window, cx))
                    .h(px(18.))
                    .w_full(),
            )
            .into_any_element()
    }
}

/// The last resort.
fn restart(part: Div, cx: &App) -> Div {
    part.child(hint(cx).child(t(
        "When the sound of Windows itself is stuck, it can start again without restarting the computer.",
    )))
    .child(row().child(button("restart", t("Restart the sound…")).icon(Icon::AGAIN).on_click(
        |_, window, cx| {
            super::confirm(
                t("Restart the sound of Windows?"),
                t("Everything goes silent for a second or two. Some programs then have to be opened again."),
                t("Restart"),
                window,
                cx,
                |cx| studio::order(Order::RestartSound, cx),
            );
        },
    )))
}

/// One of the things looked at: how it is, then what was found there. `rest`: what the top of the
/// page has not said yet.
fn area(area: Area, rest: &[Finding], all: &[Finding], cx: &App) -> Div {
    let c = theme(cx);
    let here = |f: &&Finding| f.area == area;
    let (chosen, found): (Vec<&Finding>, Vec<&Finding>) =
        rest.iter().filter(here).partition(|f| f.weight == Weight::Chosen);
    let worst = all.iter().filter(here).map(|f| f.weight).min().filter(|w| *w != Weight::Chosen);
    let world = &studio(cx).world;
    let settings = &studio(cx).settings;
    let device = |flow| world.default_device(flow);
    let volume = |d: &Device| tf("{} at {}", &[&d.name, &text::percent(d.volume * 100.)]);
    let (icon, name, state) = match area {
        Area::Output => {
            let icon = device(Flow::Output).map_or(Icon::SPEAKERS, form_icon);
            (icon, t("Output"), device(Flow::Output).map(volume).unwrap_or_default())
        }
        Area::Microphone => {
            let state = device(Flow::Input).map(volume);
            let nothing = || t("No microphone is connected.").to_owned();
            (Icon::MICROPHONE, t("Microphone"), state.unwrap_or_else(nothing))
        }
        Area::Programs => {
            let state = match world.apps.iter().filter(|a| a.active).count() {
                0 => t("None plays anything for now").to_owned(),
                1 => t("One plays something").to_owned(),
                n => tf("{} play something", &[&n]),
            };
            (Icon::OTHER, t("Programs"), state)
        }
        Area::Effects => {
            let count = world.devices.iter().filter(|d| d.effect == Effect::Ready).count();
            let state = match count {
                0 => t("On no device: only the volumes are in your hands").to_owned(),
                1 => t("On one device").to_owned(),
                n => tf("On {} devices", &[&n]),
            };
            (Icon::EFFECTS, t("Equalizer and voice"), state)
        }
        Area::Shortcuts => {
            let state = match settings.hotkeys.len() {
                0 => t("None yet").to_owned(),
                1 => t("One ready to use").to_owned(),
                n => tf("{} ready to use", &[&n]),
            };
            (Icon::KEYBOARD, t("Shortcuts"), state)
        }
        Area::Windows => (Icon::SCREEN, t("Settings of Windows"), t("They leave the sound alone").to_owned()),
    };
    let state = match all.iter().filter(here).find(|f| f.weight != Weight::Chosen) {
        // Its details are at the top of the page.
        Some(first) if found.is_empty() => first.title.clone(),
        Some(_) => String::new(),
        None => state,
    };
    let mark = match worst {
        None => Icon::CHECK.show(px(15.), c.good()),
        Some(Weight::Serious) => Icon::ALERT.show(px(16.), c.bad()),
        Some(_) => Icon::INFO.show(px(16.), c.careful()),
    };
    column()
        .flex_none()
        .px(px(18.))
        .py(px(5.))
        .border_b_1()
        .border_color(c.line)
        .child(
            row()
                .h(px(38.))
                .gap(px(12.))
                .child(icon.show(px(18.), c.muted))
                .child(div().w(px(168.)).flex_none().font_weight(MEDIUM).child(name))
                .child(div().flex_1().min_w_0().truncate().text_color(c.muted).child(state))
                .child(mark),
        )
        .children(found.into_iter().enumerate().map(|(i, f)| finding(i, f, cx).ml(px(30.)).mb(px(6.))))
        .children(chosen.into_iter().map(|f| hint(cx).ml(px(30.)).mb(px(8.)).child(f.title.clone())))
}

fn finding(index: usize, finding: &Finding, cx: &App) -> Div {
    let c = theme(cx);
    let ink = match finding.weight {
        Weight::Serious => c.bad(),
        Weight::Surprise => c.careful(),
        Weight::Chosen => c.muted,
    };
    let meant = finding.is_meant(&studio(cx).world, &studio(cx).settings);
    let id: SharedString = format!("{} {index}", finding.key).into();
    row()
        .pl(px(14.))
        .pr(px(8.))
        .py(px(8.))
        .gap(px(12.))
        .rounded(theme::SOFT)
        .bg(ink.opacity(0.12))
        .child(
            column()
                .flex_1()
                .min_w_0()
                .gap(px(1.))
                .child(div().font_weight(MEDIUM).child(finding.title.clone()))
                .child(hint(cx).child(finding.words.clone())),
        )
        .children(meant.map(|meant| {
            button(("meant", index), t("I meant it"))
                .quiet()
                .hint(t("Rustudio will not mention it again."))
                .on_click(move |_, _, cx| studio::change(meant.clone(), cx))
        }))
        .children(
            finding
                .remedy
                .clone()
                .map(|(words, remedy)| button(id, words).on_click(move |_, _, cx| cure(remedy.clone(), cx))),
        )
}

/// What to paste when one asks for help. A device often carries the name of its owner: none is
/// named here, and no program either.
fn report(world: &World, settings: &Settings, states: &[(String, Status)]) -> String {
    let mut lines = vec![
        format!("Rustudio {}", env!("CARGO_PKG_VERSION")),
        format!("Windows {}", rustudio_system::windows_version()),
    ];
    for device in &world.devices {
        let marks = [
            (device.default, "default"),
            (device.default_calls, "calls"),
            (device.bluetooth, "bluetooth"),
            (device.virtual_cable, "virtual"),
            (device.muted, "muted"),
            (device.lopsided, "lopsided"),
            (device.equalizer_apo, "equalizer-apo"),
            (settings.is_managed(&device.guid), "managed"),
        ];
        let marks: Vec<&str> = marks.iter().filter(|(on, _)| *on).map(|(_, name)| *name).collect();
        let flow = if device.output { "output" } else { "input" };
        let effect = match &device.effect {
            Effect::Failed(failure) => format!("failed, {}", failure.key()),
            effect => format!("{effect:?}").to_lowercase(),
        };
        let volume = (device.volume * 100.).round();
        lines.push(format!("{flow} {:?}: {volume} %, effect {effect}, {}", device.form, marks.join(" ")));
        if let Some((_, s)) = states.iter().find(|(guid, _)| *guid == device.guid) {
            lines.push(format!(
                "  {} Hz, {} channels, block {}, delay {}, load {:.2} %, worst {:.0} us, errors {}",
                s.rate,
                s.channels,
                s.block,
                s.latency,
                s.load() * 100.,
                s.worst,
                s.faults
            ));
        }
    }
    lines.push(format!("programs: {}", world.apps.len()));
    let found: Vec<&str> = examine(world, settings).iter().map(|f| f.key).collect();
    lines.push(format!("found: {}", if found.is_empty() { "nothing".to_owned() } else { found.join(", ") }));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_test_sound_is_soft_and_on_its_side() {
        for left in [true, false] {
            let sound = chime(left);
            let (mine, other) = if left { (0, 1) } else { (1, 0) };
            let peak = sound.iter().fold(0f32, |a, f| a.max(f[mine].abs()));
            assert!((0.05..0.25).contains(&peak), "{peak}");
            assert!(sound.iter().all(|f| f[other] == 0.));
            assert!(sound[0][mine].abs() < 0.001 && sound[sound.len() - 1][mine].abs() < 0.001);
        }
    }

    #[test]
    fn the_report_names_nobody() {
        let device = |name: &str, output, muted| Device {
            guid: format!("{{{name}}}"),
            name: name.into(),
            detail: format!("Headset of {name}"),
            output,
            muted,
            default: true,
            volume: 0.46,
            ..Device::default()
        };
        let world = World {
            devices: vec![device("Ann", true, true), device("Bob", false, false)],
            ..World::default()
        };
        let state = Status { rate: 48_000, channels: 2, block: 480, latency: 71, ..Status::default() };
        let report = report(&world, &Settings::default(), &[("{Ann}".into(), state)]);
        assert!(!report.contains("Ann") && !report.contains("Bob"), "{report}");
        assert!(report.contains("output Other: 46 %, effect absent, default muted"), "{report}");
        assert!(report.contains("48000 Hz, 2 channels, block 480, delay 71"), "{report}");
        assert!(report.ends_with("found: output-muted"), "{report}");
    }
}
