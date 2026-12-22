//! What asks for all the attention: the page behind waits.

use super::button::icon_button;
use super::icon::Icon;
use super::{STRONG, column, row};
use crate::theme::{self, theme};
use gpui::{
    AnyView, App, FocusHandle, Global, IntoElement, KeyDownEvent, MouseMoveEvent, ParentElement, Pixels,
    PlatformInput, Role, SharedString, Styled, Window, div, prelude::*, px,
};
use rustudio_core::t;

struct Open {
    view: AnyView,
    focus: FocusHandle,
    before: Option<FocusHandle>,
}

#[derive(Default)]
struct Dialogs(Option<Open>);

impl Global for Dialogs {}

/// Shows a dialog. The one that was there gives its place.
pub fn open(view: impl Into<AnyView>, window: &mut Window, cx: &mut App) {
    let focus = cx.focus_handle();
    let before = window.focused(cx);
    window.focus(&focus, cx);
    cx.set_global(Dialogs(Some(Open { view: view.into(), focus, before })));
    window.refresh();
    // The mouse points at something else once the dialog is drawn: the tooltip of the button that
    // was under it has to go.
    window.on_next_frame(|window, _| {
        window.on_next_frame(|window, cx| {
            let event = MouseMoveEvent { position: window.mouse_position(), ..MouseMoveEvent::default() };
            window.dispatch_event(PlatformInput::MouseMove(event), cx);
        });
    });
}

pub fn close(window: &mut Window, cx: &mut App) {
    if let Some(open) = cx.default_global::<Dialogs>().0.take() {
        match open.before {
            Some(before) => window.focus(&before, cx),
            None => window.blur(cx),
        }
        window.refresh();
    }
}

/// The dialog and the veil under it, to be put over everything else.
pub fn layer(cx: &mut App) -> Option<impl IntoElement> {
    let open = cx.default_global::<Dialogs>().0.as_ref()?;
    let (view, focus) = (open.view.clone(), open.focus.clone());
    let c = theme(cx);
    let veil = if c.dark { c.well.opacity(0.72) } else { c.on_plate.opacity(0.38) };
    Some(
        div()
            .id("veil")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(veil)
            .occlude()
            .track_focus(&focus)
            .tab_group()
            .on_key_down(|event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    close(window, cx);
                    cx.stop_propagation();
                }
            })
            .child(view),
    )
}

/// Frame of a dialog: title, content, then the buttons if there are any.
pub fn frame(title: impl Into<SharedString>, width: Pixels, cx: &App) -> gpui::Stateful<gpui::Div> {
    let c = theme(cx);
    let title = title.into();
    column()
        .id("dialog")
        .role(Role::Dialog)
        .aria_label(title.clone())
        .w(width)
        .max_h(gpui::relative(0.92))
        .rounded(theme::ROUND)
        .bg(c.surface)
        .border_1()
        .border_color(c.strong_line)
        .shadow(super::menu::float(cx))
        .child(
            row()
                .flex_none()
                .pl(px(22.))
                .pr(px(12.))
                .pt(px(14.))
                .pb(px(6.))
                .child(div().flex_1().text_size(theme::TITLE).font_weight(STRONG).child(title))
                .child(
                    icon_button("close", Icon::CLOSE, t("Close")).on_click(|_, window, cx| close(window, cx)),
                ),
        )
}

/// Line of buttons at the bottom of a dialog, the main one last.
pub fn buttons() -> gpui::Div {
    row().flex_none().justify_end().gap(px(8.)).px(px(22.)).pt(px(14.)).pb(px(18.))
}
