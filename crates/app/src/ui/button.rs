//! Buttons.

use super::control::focus_ring;
use super::icon::Icon;
use super::tooltip::cover;
use super::{MEDIUM, row};
use crate::theme::{self, theme};
use gpui::{
    App, ClickEvent, ElementId, Hsla, IntoElement, RenderOnce, Role, SharedString, StyleRefinement, Styled,
    Window, div, prelude::*, px,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// What the page is for. One at most.
    Action,
    Plain,
    /// Nothing around it until the mouse comes.
    Quiet,
}

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    /// The label is only read aloud, and shown by the tooltip.
    bare: bool,
    icon: Option<Icon>,
    kind: Kind,
    /// Colour of an active button.
    lit: Option<Hsla>,
    hint: Option<SharedString>,
    disabled: bool,
    click: Option<OnClick>,
    style: StyleRefinement,
}

pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button {
        id: id.into(),
        label: label.into(),
        bare: false,
        icon: None,
        kind: Kind::Plain,
        lit: None,
        hint: None,
        disabled: false,
        click: None,
        style: StyleRefinement::default(),
    }
}

/// Button without a word: its label is in the tooltip.
pub fn icon_button(id: impl Into<ElementId>, icon: Icon, label: impl Into<SharedString>) -> Button {
    Button { bare: true, icon: Some(icon), kind: Kind::Quiet, ..button(id, label) }
}

impl Button {
    pub fn action(self) -> Self {
        Self { kind: Kind::Action, ..self }
    }

    pub fn quiet(self) -> Self {
        Self { kind: Kind::Quiet, ..self }
    }

    pub fn icon(self, icon: Icon) -> Self {
        Self { icon: Some(icon), ..self }
    }

    /// Drawn in this colour: what the button does is in progress.
    pub fn lit(self, color: Option<Hsla>) -> Self {
        Self { lit: color, ..self }
    }

    pub fn hint(self, hint: impl Into<SharedString>) -> Self {
        Self { hint: Some(hint.into()), ..self }
    }

    pub fn disabled(self, disabled: bool) -> Self {
        Self { disabled, ..self }
    }

    pub fn on_click(self, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        Self { click: Some(Box::new(click)), ..self }
    }
}

impl Styled for Button {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Button {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx);
        let ring = focus_ring(cx);
        let (ground, hover, held, ink) = match (self.kind, self.lit) {
            (Kind::Action, _) => (
                c.action,
                c.action.blend(c.on_action.opacity(0.12)),
                c.action.blend(c.on_plate.opacity(0.2)),
                c.on_action,
            ),
            (_, Some(lit)) => (lit.opacity(0.18), lit.opacity(0.28), lit.opacity(0.12), lit),
            (Kind::Plain, None) => (c.raised, c.hover, c.well, c.text),
            (Kind::Quiet, None) => (c.raised.opacity(0.), c.hover, c.well, c.muted),
        };
        let ink = if self.disabled { c.faint } else { ink };
        let edge = match (self.kind, self.lit) {
            (Kind::Plain, None) => c.strong_line,
            (Kind::Plain, Some(lit)) => lit.opacity(0.5),
            _ => ground.opacity(0.),
        };
        let mut element = row()
            .id(self.id)
            .flex_none()
            .justify_center()
            .gap(px(7.))
            .h(px(32.))
            .when(self.bare, |el| el.w(px(32.)))
            .when(!self.bare, |el| el.px(px(12.)))
            .rounded(theme::SOFT)
            .border_1()
            .border_color(edge)
            .bg(if self.disabled && self.kind == Kind::Action { c.raised } else { ground })
            .text_color(ink)
            .text_size(theme::BODY)
            .font_weight(MEDIUM)
            .whitespace_nowrap()
            .role(Role::Button)
            .aria_label(self.label.clone())
            .when(!self.disabled, |el| {
                el.focusable()
                    .tab_stop(true)
                    .cursor_pointer()
                    .hover(|s| s.bg(hover).text_color(if ink == c.muted { c.text } else { ink }))
                    .active(|s| s.bg(held))
                    .focus_visible(|s| s.shadow(ring))
            })
            .children(self.icon.map(|icon| icon.show(px(16.), ink)))
            .when(!self.bare, |el| el.child(div().min_w_0().truncate().child(self.label.clone())));
        let hint = self.hint.or_else(|| self.bare.then_some(self.label));
        if let Some(hint) = hint {
            element = element.child(cover(hint));
        }
        if let Some(click) = self.click.filter(|_| !self.disabled) {
            element = element.on_click(move |event, window, cx| {
                click(event, window, cx);
                cx.stop_propagation();
            });
        }
        element.style().refine(&self.style);
        element
    }
}
