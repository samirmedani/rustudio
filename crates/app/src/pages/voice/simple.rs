//! The microphone for those who do not know what a compressor is: is the level right, which voice,
//! and three sliders. They move the same settings as the pieces of the chain.

use super::{MEASURE, VoicePage, loudest};
use crate::live::{Live, live, position};
use crate::studio::{self, studio};
use crate::theme::{self, theme};
use crate::ui::{Icon, STRONG, button, column, graph, hint, row, slider};
use gpui::{
    AnyElement, App, Bounds, Context, IntoElement, Pixels, Styled, Window, div, fill, point, prelude::*, px,
    size,
};
use rustudio_core::presets::{self, Simple};
use rustudio_core::protocol::Device;
use rustudio_core::settings::Voice;
use rustudio_core::{t, text};

/// Levels between which a voice is easy to hear, in dBFS.
const GOOD: [f32; 2] = [-30., -0.9];

impl VoicePage {
    pub(super) fn simple(
        &self,
        device: &Device,
        voice: &Voice,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = theme(cx);
        let part =
            || column().flex_none().px(px(22.)).py(px(18.)).gap(px(12.)).border_b_1().border_color(c.line);
        let title = |words: &'static str| div().text_size(theme::LARGE).font_weight(STRONG).child(words);
        let on = voice.params.on && studio(cx).has_effect(&device.guid);
        let count = presets::VOICES.len() as f32;
        let line = window.viewport_size().width - px(42. + 44.);
        let width = ((line - px(6.) * (count - 1.)) / count).floor();
        let question = if on { t("How do you want to sound?") } else { t("Choose a voice to begin") };
        column()
            .flex_none()
            .child(if self.may_listen(device) {
                part().child(self.level(device, voice, cx)).into_any_element()
            } else {
                self.ribbon(device, voice, cx).into_any_element()
            })
            .child(
                part().child(title(question)).child(
                    row()
                        .flex_wrap()
                        .items_stretch()
                        .gap(px(6.))
                        .children(self.tiles(device, voice, width, false, cx)),
                ),
            )
            .child(
                part().child(
                    row().items_start().gap(px(40.)).children(
                        [Simple::Loudness, Simple::Noise, Simple::Colour]
                            .map(|which| turn(which, device, voice, on, cx)),
                    ),
                ),
            )
            .when(self.may_listen(device), |el| {
                el.child(
                    row()
                        .px(px(22.))
                        .py(px(18.))
                        .gap(px(16.))
                        .child(self.trial(device, cx).w(px(250.)).flex_none())
                        .child(hint(cx).child(t(
                            "Say a few words, then listen to them before and after the processing.",
                        ))),
                )
            })
            .into_any_element()
    }

    /// Whether the voice comes at the right level, what to do about it, and the button that does all.
    fn level(&self, device: &Device, voice: &Voice, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let guid = device.guid.clone();
        let measured = voice.calibration.is_some();
        let label = if measured { t("Measure again") } else { t("Set my microphone up for me") };
        let measure = button("measure", label)
            .icon(Icon::GUIDE)
            .hint(t("Fifteen seconds to adapt every style to your voice, your microphone and your room."))
            .on_click(cx.listener(|page, _, _, cx| page.measure(cx)));
        row()
            .gap(px(28.))
            .child(
                live(move |bounds, live, window, cx| advice(bounds, live, &guid, window, cx))
                    .h(px(62.))
                    .flex_1()
                    .min_w_0(),
            )
            .child(row().flex_none().min_w(MEASURE).justify_end().child(if measured {
                measure
            } else {
                measure.action()
            }))
    }
}

fn advice(bounds: Bounds<Pixels>, live: &mut Live, guid: &str, window: &mut Window, cx: &mut App) {
    let db = loudest(live, guid);
    let c = theme(cx);
    let (words, more, color) = match db {
        db if db < -48. => (t("Nobody speaks"), t("Say a few words: the bar has to move."), c.muted),
        db if db < GOOD[0] => {
            (t("Too quiet"), t("Come closer to the microphone, or raise “My voice”."), c.careful())
        }
        db if db > GOOD[1] => (t("Too loud"), t("Move back a little, or lower “My voice”."), c.bad()),
        _ => (t("Good level"), t("People hear you well: change nothing."), c.good()),
    };
    let at = bounds.origin;
    graph::words(words, at, theme::LARGE, color, window, cx);
    graph::words(more, point(at.x, at.y + px(22.)), px(13.), c.muted, window, cx);
    let groove = Bounds::new(point(at.x, bounds.bottom() - px(12.)), size(bounds.size.width, px(10.)));
    window.paint_quad(fill(groove, c.well).corner_radii(px(5.)));
    let part = |db: f32| groove.size.width * position(db);
    let level = Bounds::new(groove.origin, size(part(db), groove.size.height));
    window.paint_quad(fill(level, color).corner_radii(px(5.)));
    // Where the voice should reach.
    for edge in GOOD {
        let x = window.pixel_snap(groove.left() + part(edge));
        let mark = Bounds::new(point(x, groove.top() - px(3.)), size(px(2.), px(16.)));
        window.paint_quad(fill(mark, c.text));
    }
}

/// One slider, with what each end does.
fn turn(which: Simple, device: &Device, voice: &Voice, on: bool, cx: &App) -> impl IntoElement + use<> {
    let c = theme(cx);
    let (name, low, high) = match which {
        Simple::Loudness => (text!("My voice"), text!("Quieter"), text!("Louder")),
        Simple::Noise => (text!("Noise around me"), text!("Keep everything"), text!("Remove everything")),
        Simple::Colour => (text!("Colour of my voice"), text!("Deeper"), text!("Clearer")),
    };
    let style = voice.preset.as_deref().and_then(presets::voice_style);
    let middle = if which == Simple::Noise { 0. } else { 0.5 };
    // A double click returns to what the style asks for.
    let usual = style.map(|s| which.value(&presets::voice(s, voice.calibration.as_ref(), &voice.params)));
    let guid = device.guid.clone();
    column()
        .flex_1()
        .min_w_0()
        .gap(px(6.))
        .child(div().font_weight(STRONG).child(t(name)))
        .child(
            slider(name, t(name), which.value(&voice.params), middle, if on { c.text } else { c.faint })
                .usual(usual.or(Some(0.5)))
                .without_wheel()
                .on_change(move |value, _, cx| {
                    studio::edit_voice(&guid, cx, |voice| which.turn(&mut voice.params, value, style));
                }),
        )
        .child(row().justify_between().child(hint(cx).child(t(low))).child(hint(cx).child(t(high))))
}
