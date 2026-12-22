//! The first minute: everything already works, and three doors lead further.

use crate::pages::{Page, outputs, voice};
use crate::studio::{self, studio};
use crate::theme::{self, theme};
use crate::ui::{HEAVY, Icon, MEDIUM, STRONG, button, column, dialog, hint, picture, row};
use crate::window;
use gpui::{
    AnimationExt, App, AppContext as _, Context, Entity, IntoElement, Render, Role, SharedString,
    SpringAnimation, SpringConfig, Styled, Window, div, prelude::*, px,
};
use rustudio_core::legacy::{self, Legacy};
use rustudio_core::look::{BRASS, RUST, VERDIGRIS};
use rustudio_core::protocol::Change;
use rustudio_core::settings::General;
use rustudio_core::t;
use rustudio_dsp::Flow;
use rustudio_system::shell::{self, Place};

/// The pointer of the mark swings into place, like a knob that has just been let go.
const SWING: SpringConfig = SpringConfig::new(70., 9., 1.);

pub struct Welcome {
    /// What Rustudio 6 left on this computer.
    before: Option<Legacy>,
    returned: bool,
}

/// Settings of Rustudio 6, when it was on this computer.
fn legacy() -> Option<Legacy> {
    let base = shell::place(Place::ProgramData).join("Rustudio");
    let read = |name: &str| std::fs::read_to_string(base.join(name)).ok();
    legacy::read(read("state.json").as_deref(), read("micro.json").as_deref())
}

/// Shown once, over the mixer. The mixer does not open the microphone before it has been closed.
pub fn open(window: &mut Window, cx: &mut App) {
    let welcome = show(legacy(), window, cx);
    cx.observe_release(&welcome, |_, cx| {
        let general = General { welcomed: true, ..studio(cx).settings.general.clone() };
        studio::change(Change::General(general), cx);
    })
    .detach();
}

pub fn show(before: Option<Legacy>, window: &mut Window, cx: &mut App) -> Entity<Welcome> {
    let welcome = cx.new(|_| Welcome { before, returned: false });
    dialog::open(welcome.clone(), window, cx);
    welcome
}

/// Puts back the equalizer of the headphones and the voice of the microphones.
fn restore(legacy: Legacy, cx: &mut App) {
    for (name, bands) in legacy.curves {
        studio::change(Change::SaveCurve { name, bands: Some(bands) }, cx);
    }
    let output = studio(cx).world.default_device(Flow::Output).map(|d| d.guid.clone());
    if let Some(guid) = output.filter(|_| !legacy.bands.is_empty() || legacy.headphones.is_some()) {
        studio::edit_output(&guid, cx, |output| {
            (output.preset, output.bands, output.headphones) = (None, legacy.bands, legacy.headphones);
        });
        if legacy.on {
            studio::switch_output(&guid, true, cx);
        }
    }
    for (guid, params) in legacy.voices {
        if studio(cx).world.device(&guid).is_some() {
            studio::edit_voice(&guid, cx, |voice| voice.params = params);
            studio::switch_voice(&guid, true, cx);
        }
    }
}

impl Render for Welcome {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx);
        let world = &studio(cx).world;
        let output = world.default_device(Flow::Output).map(|d| d.guid.clone());
        let microphone = world.default_device(Flow::Input).is_some() && !world.microphone_denied;
        let (ink, ground) = (c.text, c.surface);
        column()
            .id("welcome")
            .role(Role::Dialog)
            .aria_label(t("Welcome to Rustudio"))
            .w(px(680.))
            .max_h(gpui::relative(0.96))
            .overflow_y_scroll()
            .rounded(theme::ROUND)
            .bg(c.surface)
            .border_1()
            .border_color(c.strong_line)
            .shadow(crate::ui::menu::float(cx))
            .child(
                row()
                    .flex_none()
                    .px(px(30.))
                    .pt(px(30.))
                    .pb(px(24.))
                    .gap(px(24.))
                    .child(div().w(px(64.)).h(px(70.)).flex_none().with_spring(
                        "mark",
                        SpringAnimation::new(SWING).to(0f32).from(-2.4),
                        move |el, angle| el.child(picture::turned(ink, ground, angle).size_full()),
                    ))
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(theme::HUGE)
                                    .line_height(gpui::relative(1.15))
                                    .font_weight(HEAVY)
                                    .child(t("Welcome to Rustudio")),
                            )
                            .child(div().text_size(theme::LARGE).text_color(c.muted).child(t(
                                "What plays on this computer is already on the mixer. Where do you start?",
                            ))),
                    ),
            )
            .child(
                row()
                    .flex_none()
                    .items_stretch()
                    .px(px(30.))
                    .gap(px(12.))
                    .child(
                        door(
                            Icon::MICROPHONE,
                            VERDIGRIS,
                            t("My voice"),
                            t("Speak for a few seconds: Rustudio sets your microphone for you."),
                            cx,
                        )
                        .when(!microphone, |el| el.opacity(0.4))
                        .when(microphone, |el| {
                            el.on_click(|_, window, cx| {
                                dialog::close(window, cx);
                                voice::open_guide(cx);
                            })
                        }),
                    )
                    .child(
                        door(
                            Icon::HEADPHONES,
                            RUST,
                            t("My headphones"),
                            t("Thousands of models have a correction that gives them back their balance."),
                            cx,
                        )
                        .when(output.is_none(), |el| el.opacity(0.4))
                        .when_some(output, |el, guid| {
                            el.on_click(move |_, window, cx| {
                                window::go(Page::Outputs, cx);
                                outputs::search(&guid, window, cx);
                            })
                        }),
                    )
                    .child(
                        door(
                            Icon::FADERS,
                            BRASS,
                            t("The mixer"),
                            t("Games, chat and music, each with its own volume."),
                            cx,
                        )
                        .on_click(|_, window, cx| dialog::close(window, cx)),
                    ),
            )
            .children(self.before.is_some().then(|| self.six(cx)))
            .child(
                row()
                    .flex_none()
                    .px(px(30.))
                    .pt(px(20.))
                    .pb(px(24.))
                    .gap(px(9.))
                    .child(Icon::PRIVATE.show(px(17.), c.good()))
                    .child(
                        div()
                            .text_color(c.muted)
                            .child(t("No account, no telemetry: everything stays on this computer.")),
                    ),
            )
    }
}

impl Welcome {
    /// Rustudio 6 was here.
    fn six(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme(cx);
        row()
            .flex_none()
            .mx(px(30.))
            .mt(px(14.))
            .px(px(16.))
            .py(px(11.))
            .gap(px(14.))
            .rounded(theme::SOFT)
            .bg(c.raised)
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(MEDIUM).child(t("You come from Rustudio 6")))
                    .child(
                        hint(cx).child(t(
                            "Your headphone equalizer and your microphone settings can come along.",
                        )),
                    ),
            )
            .child(if self.returned {
                row()
                    .gap(px(8.))
                    .child(Icon::CHECK.show(px(16.), c.good()))
                    .child(t("They are here"))
                    .into_any_element()
            } else {
                button("before", t("Take them along"))
                    .on_click(cx.listener(|welcome, _, _, cx| {
                        if let Some(legacy) = welcome.before.clone() {
                            restore(legacy, cx);
                        }
                        welcome.returned = true;
                        cx.notify();
                    }))
                    .into_any_element()
            })
    }
}

fn door(
    icon: Icon,
    metal: u32,
    name: &'static str,
    words: &'static str,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let c = theme(cx);
    let ring = crate::ui::control::focus_ring(cx);
    column()
        .id(SharedString::from(name))
        .flex_1()
        .min_w_0()
        .p(px(16.))
        .gap(px(6.))
        .rounded(theme::ROUND)
        .bg(c.raised)
        .border_1()
        .border_color(c.strong_line)
        .cursor_pointer()
        .hover(|s| s.bg(c.hover))
        .role(Role::Button)
        .aria_label(name)
        .focusable()
        .tab_stop(true)
        .focus_visible(|s| s.shadow(ring))
        .child(
            row()
                .size(px(40.))
                .mb(px(6.))
                .justify_center()
                .rounded(theme::SOFT)
                .bg(theme::plate(metal))
                .child(icon.show(px(22.), c.on_plate)),
        )
        .child(div().text_size(theme::LARGE).font_weight(STRONG).child(name))
        .child(hint(cx).child(words))
}
