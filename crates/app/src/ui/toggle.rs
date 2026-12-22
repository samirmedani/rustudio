//! Switches, and choices between a few words.

use super::control::focus_ring;
use super::tooltip::tip;
use super::{MEDIUM, row};
use crate::theme::{self, theme};
use gpui::{
    AnimationExt, App, ElementId, IntoElement, RenderOnce, Role, SharedString, SpringAnimation, SpringConfig,
    Toggled, Window, div, prelude::*, px,
};
use std::rc::Rc;

/// Quick, without a bounce.
pub const SNAP: SpringConfig = SpringConfig::new(700., 48., 1.);

type OnSwitch = Rc<dyn Fn(bool, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Toggle {
    id: ElementId,
    label: SharedString,
    on: bool,
    disabled: bool,
    hint: Option<SharedString>,
    change: Option<OnSwitch>,
}

/// Slide switch. The label is read aloud: the page writes its own next to it.
pub fn toggle(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Toggle {
    Toggle { id: id.into(), label: label.into(), on, disabled: false, hint: None, change: None }
}

impl Toggle {
    pub fn disabled(self, disabled: bool) -> Self {
        Self { disabled, ..self }
    }

    pub fn hint(self, hint: impl Into<SharedString>) -> Self {
        Self { hint: Some(hint.into()), ..self }
    }

    pub fn on_change(self, change: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        Self { change: Some(Rc::new(change)), ..self }
    }
}

impl RenderOnce for Toggle {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx);
        let ring = focus_ring(cx);
        let color = c.good();
        let on = self.on;
        let ground = if self.disabled { color.opacity(0.35) } else { color };
        let cap = if on && !c.dark {
            c.raised
        } else if on {
            c.text
        } else {
            c.muted
        };
        div()
            .id(self.id.clone())
            .relative()
            .flex_none()
            .w(px(36.))
            .h(px(20.))
            .rounded(px(10.))
            .bg(if on { ground } else { c.well })
            .border_1()
            .border_color(if on { ground } else { c.strong_line })
            .role(Role::Switch)
            .aria_label(self.label)
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .when(!self.disabled, |el| {
                el.focusable().tab_stop(true).cursor_pointer().focus_visible(|s| s.shadow(ring))
            })
            .child(div().absolute().top(px(2.)).size(px(14.)).rounded(px(7.)).bg(cap).with_spring(
                "cap",
                SpringAnimation::new(SNAP).to(if on { 18f32 } else { 2. }),
                |el, x| el.left(px(x)),
            ))
            .when_some(self.hint, |el, hint| el.tooltip(tip(hint)))
            .when_some(self.change.filter(|_| !self.disabled), |el, change| {
                el.on_click(move |_, window, cx| {
                    change(!on, window, cx);
                    cx.stop_propagation();
                })
            })
    }
}

type OnChoice = Rc<dyn Fn(usize, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Segments {
    id: ElementId,
    label: SharedString,
    names: Vec<SharedString>,
    chosen: Option<usize>,
    disabled: bool,
    change: Option<OnChoice>,
}

/// A choice between a few words.
pub fn segments(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    names: impl IntoIterator<Item = impl Into<SharedString>>,
    chosen: Option<usize>,
) -> Segments {
    Segments {
        id: id.into(),
        label: label.into(),
        names: names.into_iter().map(Into::into).collect(),
        chosen,
        disabled: false,
        change: None,
    }
}

impl Segments {
    pub fn disabled(self, disabled: bool) -> Self {
        Self { disabled, ..self }
    }

    pub fn on_change(self, change: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        Self { change: Some(Rc::new(change)), ..self }
    }
}

impl RenderOnce for Segments {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx);
        let ring = focus_ring(cx);
        let Self { chosen, disabled, change, .. } = self;
        row()
            .id(self.id)
            .flex_none()
            .p(px(2.))
            .gap(px(2.))
            .rounded(theme::SOFT)
            .bg(c.well)
            .border_1()
            .border_color(c.line)
            .role(Role::RadioGroup)
            .aria_label(self.label)
            .children(self.names.into_iter().enumerate().map(move |(i, name)| {
                let on = chosen == Some(i);
                row()
                    .id(i)
                    .h(px(26.))
                    .px(px(11.))
                    .rounded(theme::TIGHT)
                    .text_size(theme::BODY)
                    .font_weight(MEDIUM)
                    .whitespace_nowrap()
                    .text_color(if disabled {
                        c.faint
                    } else if on {
                        c.text
                    } else {
                        c.muted
                    })
                    .role(Role::RadioButton)
                    .aria_label(name.clone())
                    .aria_toggled(if on { Toggled::True } else { Toggled::False })
                    .when(on, |el| {
                        el.bg(c.raised).shadow(vec![
                            gpui::BoxShadow::new(px(0.), px(1.), c.shadow.opacity(0.6)).blur_radius(px(2.)),
                        ])
                    })
                    .when(!on && !disabled, |el| el.cursor_pointer().hover(|s| s.text_color(c.text)))
                    .when(!disabled, |el| {
                        el.focusable().tab_stop(true).focus_visible(|s| s.shadow(ring.clone()))
                    })
                    .child(name)
                    .when_some(change.clone().filter(|_| !disabled && !on), |el, change| {
                        el.on_click(move |_, window, cx| {
                            change(i, window, cx);
                            cx.stop_propagation();
                        })
                    })
            }))
    }
}
