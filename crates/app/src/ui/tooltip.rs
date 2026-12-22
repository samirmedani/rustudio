//! Short explanation next to the mouse.

use crate::theme::{self, theme};
use gpui::{
    AnyView, App, AppContext as _, Context, IntoElement, Render, SharedString, Styled, Window, div,
    prelude::*, px,
};

struct Tooltip(SharedString);

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx);
        // Below the mouse, without hiding what it points at.
        div().pt(px(14.)).pl(px(2.)).child(
            div()
                .max_w(px(280.))
                .px(px(10.))
                .py(px(7.))
                .rounded(theme::SOFT)
                .bg(c.raised)
                .border_1()
                .border_color(c.strong_line)
                .shadow(super::menu::float(cx))
                .font_family(theme::FONT)
                .text_size(theme::SMALL)
                .line_height(gpui::relative(1.35))
                .text_color(c.text)
                .child(self.0.clone()),
        )
    }
}

/// Explains the element it covers. When the words change with what this element does, those that were
/// about to appear are forgotten.
pub fn cover(text: impl Into<SharedString>) -> impl IntoElement {
    let text = text.into();
    div().id(text.clone()).absolute().inset_0().tooltip(tip(text))
}

/// For `.tooltip(…)`.
pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| cx.new(|_| Tooltip(text.clone())).into()
}
