//! Guided setup of a voice: a few seconds of silence, a few of speech, then the choice of a style.
//! The page keeps the voice in sight above it. Nothing recorded here leaves the memory of the program.

use super::voice::choose;
use crate::live;
use crate::studio;
use crate::theme::{self, theme};
use crate::ui::{Icon, MEDIUM, STRONG, button, column, hint, row};
use gpui::{
    AnyElement, App, Context, Div, EventEmitter, Hsla, IntoElement, Render, SharedString, Styled, Window,
    div, prelude::*, px,
};
use rustudio_core::guide::{Calibration, Trouble, measure};
use rustudio_core::presets::{self, VOICE_LEVEL};
use rustudio_core::{t, text, tf};
use std::time::{Duration, Instant};

/// How long one keeps quiet, then speaks.
const ROOM: Duration = Duration::from_secs(4);
const SPEECH: Duration = Duration::from_secs(11);

enum Step {
    Start,
    Room(Instant),
    Speech(Instant),
    Done(Calibration),
    Failed(Trouble),
}

pub struct Guide {
    guid: String,
    step: Step,
    room: Vec<f32>,
}

/// The guided setup is finished, or given up.
pub struct Over;

impl EventEmitter<Over> for Guide {}

impl Guide {
    pub fn new(guid: String) -> Self {
        Self { guid, step: Step::Start, room: Vec::new() }
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        live::record(Some(&self.guid), cx);
        self.step = Step::Room(Instant::now());
        cx.notify();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                if !this.update(cx, |guide, cx| guide.go_on(cx)).unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Goes to the next step when it is time. Returns false once nothing is left to follow.
    fn go_on(&mut self, cx: &mut Context<Self>) -> bool {
        cx.notify();
        match &self.step {
            Step::Room(start) if start.elapsed() > ROOM => {
                let tape = live::record(Some(&self.guid), cx).unwrap_or_default();
                // The noise of the click does not belong to the room.
                let skip = (tape.rate as usize / 2).min(tape.before.len());
                self.room = tape.before[skip..].to_vec();
                self.step = Step::Speech(Instant::now());
                true
            }
            Step::Speech(start) if start.elapsed() > SPEECH => {
                let tape = live::record(None, cx).unwrap_or_default();
                let room = std::mem::take(&mut self.room);
                self.step = match measure(&room, &tape.before, tape.rate.max(8_000)) {
                    Ok(calibration) => Step::Done(calibration),
                    Err(trouble) => Step::Failed(trouble),
                };
                false
            }
            Step::Room(_) | Step::Speech(_) => true,
            _ => false,
        }
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        if matches!(self.step, Step::Room(_) | Step::Speech(_)) {
            live::record(None, cx);
        }
        self.step = Step::Start;
        cx.emit(Over);
    }
}

/// Without any meaning, but with every sound a microphone finds difficult.
const READING: &str = text!(
    "This morning I made some coffee, opened the window and listened to the street wake up. Six sparrows were squabbling over a crust of bread. I told myself: this is what a good day sounds like."
);

fn explain(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::Silent => t("Nothing came from the microphone. Is it switched on, and is it the right one?"),
        Trouble::TooShort => t("That was a little short. Read the text to the end, at your usual volume."),
        Trouble::TooNoisy => t(
            "The room is almost as loud as your voice. Come closer to the microphone, or turn off what makes noise.",
        ),
        Trouble::Clipping => t(
            "Your voice saturates before it reaches Windows. Turn down the gain of the microphone or of its box.",
        ),
    }
}

/// What was measured, in plain words.
fn facts(c: &Calibration) -> [(&'static str, String, bool); 3] {
    let gain = VOICE_LEVEL - c.level;
    let level = match gain {
        g if g > 3. => tf("A little low: raised by {}.", &[&text::level(g)]),
        g if g < -3. => tf("A little loud: lowered by {}.", &[&text::level(-g)]),
        _ => t("Just right.").to_owned(),
    };
    let distance = c.level - c.noise;
    let room = match distance {
        d if d > 45. => t("Very quiet: hardly anything to remove."),
        d if d > 30. => t("Quiet enough. What remains will be removed."),
        _ => t("Noisy: the noise reduction will work hard."),
    };
    let strongest = c.tone.iter().fold(0f32, |a, b| a.max(b.abs()));
    let tone = match strongest {
        s if s < 3. => t("Natural: nothing to correct."),
        _ => t("Slightly coloured by the microphone and the room: corrected."),
    };
    [
        (t("Your voice"), level, gain.abs() < 15.),
        (t("Your room"), room.to_owned(), distance > 30.),
        (t("Your tone"), tone.to_owned(), true),
    ]
}

impl Render for Guide {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frame = column().flex_1().min_h(px(420.)).items_center().justify_center().p(px(24.));
        frame.child(match &self.step {
            Step::Start => self.first(cx),
            Step::Room(start) => {
                let part = start.elapsed().as_secs_f32() / ROOM.as_secs_f32();
                doing(
                    t("Keep quiet for a moment…"),
                    t("Rustudio listens to the noise of the room."),
                    None,
                    part,
                    cx,
                )
            }
            Step::Speech(start) => {
                let part = start.elapsed().as_secs_f32() / SPEECH.as_secs_f32();
                let title = t("Now speak as usual");
                doing(title, t("Say whatever you like, or read this text:"), Some(t(READING)), part, cx)
            }
            Step::Done(calibration) => self.done(*calibration, cx),
            Step::Failed(trouble) => self.failed(*trouble, cx),
        })
    }
}

fn title(words: &'static str) -> Div {
    div().text_size(theme::TITLE).font_weight(STRONG).child(words)
}

/// A step under way, with the time that is left.
fn doing(
    name: &'static str,
    words: &'static str,
    reading: Option<&'static str>,
    part: f32,
    cx: &App,
) -> AnyElement {
    let c = theme(cx);
    column()
        .w(px(560.))
        .items_center()
        .gap(px(10.))
        .child(title(name))
        .child(div().text_color(c.muted).child(words))
        .children(reading.map(|text| {
            div()
                .mt(px(8.))
                .text_size(px(20.))
                .line_height(gpui::relative(1.45))
                .text_center()
                .child(SharedString::from(text))
        }))
        .child(
            div()
                .mt(px(18.))
                .w(px(320.))
                .h(px(4.))
                .rounded(px(2.))
                .bg(c.well)
                .child(div().h_full().w(gpui::relative(part.clamp(0., 1.))).rounded(px(2.)).bg(c.text)),
        )
        .into_any_element()
}

impl Guide {
    fn cancel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        button("leave", t("Cancel")).quiet().on_click(cx.listener(|guide, _, _, cx| guide.leave(cx)))
    }

    fn first(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = theme(cx);
        column()
            .w(px(480.))
            .items_center()
            .gap(px(10.))
            .child(title(t("Measure my voice")))
            .child(div().text_center().text_color(c.muted).child(t(
                "Settle in as usual, at your usual distance from the microphone. First a short silence, then a few sentences: fifteen seconds in all. The recording stays on this computer, and disappears right after.",
            )))
            .child(
                row().mt(px(14.)).gap(px(8.)).child(self.cancel(cx)).child(
                    button("start", t("Start"))
                        .action()
                        .on_click(cx.listener(|guide, _, _, cx| guide.start(cx))),
                ),
            )
            .into_any_element()
    }

    fn failed(&self, trouble: Trouble, cx: &mut Context<Self>) -> AnyElement {
        let c = theme(cx);
        column()
            .w(px(480.))
            .items_center()
            .gap(px(10.))
            .child(Icon::WARNING.show(px(28.), c.careful()))
            .child(title(t("Not quite")))
            .child(div().text_center().text_color(c.muted).child(explain(trouble)))
            .child(
                row().mt(px(14.)).gap(px(8.)).child(self.cancel(cx)).child(
                    button("again", t("Start again"))
                        .action()
                        .on_click(cx.listener(|guide, _, _, cx| guide.start(cx))),
                ),
            )
            .into_any_element()
    }

    fn done(&self, calibration: Calibration, cx: &mut Context<Self>) -> AnyElement {
        let c = theme(cx);
        let fact = |(name, words, good): (&'static str, String, bool)| {
            let color: Hsla = if good { c.good() } else { c.careful() };
            row().items_start().flex_1().gap(px(9.)).child(Icon::CHECKED.show(px(18.), color)).child(
                column().flex_1().child(div().font_weight(MEDIUM).child(name)).child(hint(cx).child(words)),
            )
        };
        let styles = presets::VOICES.iter().map(|style| {
            column()
                .id(style.key)
                .flex_1()
                .flex_basis(px(0.))
                .min_w_0()
                .p(px(12.))
                .gap(px(3.))
                .rounded(theme::SOFT)
                .bg(c.raised)
                .border_1()
                .border_color(c.strong_line)
                .cursor_pointer()
                .hover(|s| s.bg(c.hover))
                .focusable()
                .tab_stop(true)
                .focus_visible(|s| s.border_color(c.text))
                .role(gpui::Role::Button)
                .aria_label(t(style.name))
                .child(div().font_weight(STRONG).child(t(style.name)))
                .child(hint(cx).child(t(style.hint)))
                .on_click(cx.listener(move |guide, _, _, cx| {
                    studio::edit_voice(&guide.guid, cx, |voice| voice.calibration = Some(calibration));
                    choose(&guide.guid, style, cx);
                    guide.leave(cx);
                }))
        });
        let styles: Vec<_> = styles.collect();
        column()
            .w_full()
            .max_w(px(960.))
            .gap(px(20.))
            .child(row().items_start().gap(px(20.)).children(facts(&calibration).map(fact)))
            .child(column().items_center().child(title(t("How do you want to sound?"))).child(
                hint(cx).child(t("Each style now fits your voice. You can change your mind at any time.")),
            ))
            .child(row().items_stretch().gap(px(8.)).children(styles))
            .child(row().justify_center().child(self.cancel(cx)))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_measurement_is_told_in_plain_words() {
        let voice = Calibration { level: -32., noise: -70., tone: [0.; 6], hiss: 0. };
        let [level, room, tone] = facts(&voice);
        assert_eq!(level.1, "A little low: raised by 12 dB.");
        assert!(room.1.starts_with("Quiet") && tone.1.starts_with("Natural"));
        let far = Calibration { level: -20., noise: -44., tone: [6.; 6], hiss: 0. };
        assert!(facts(&far)[1].1.starts_with("Noisy") && !facts(&far)[1].2);
    }
}
