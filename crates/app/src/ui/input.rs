//! One-line text field. Based on the text input example of GPUI (Apache-2.0).

use super::icon::Icon;
use super::row;
use crate::theme::{self, theme};
use gpui::{
    App, Bounds, Context, CursorStyle, ElementId, ElementInputHandler, Entity, EntityInputHandler,
    EventEmitter, FocusHandle, Focusable, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, Pixels, Point, Render, Role, ShapedLine, SharedString, Styled, TextRun, UTF16Selection,
    UnderlineStyle, Window, canvas, div, fill, point, prelude::*, px, size,
};
use std::ops::Range;

pub enum InputEvent {
    Changed,
    /// Enter.
    Accepted,
}

pub struct Input {
    label: SharedString,
    placeholder: SharedString,
    icon: Option<Icon>,
    text: String,
    /// Longest text accepted, in characters.
    longest: usize,
    selection: Range<usize>,
    reversed: bool,
    /// Text being composed by an input method.
    marked: Option<Range<usize>>,
    focus: FocusHandle,
    shape: Option<ShapedLine>,
    bounds: Bounds<Pixels>,
    /// Part of the text hidden on the left.
    scroll: Pixels,
    selecting: bool,
}

impl EventEmitter<InputEvent> for Input {}

impl Focusable for Input {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Input {
    pub fn new(
        label: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        text: impl Into<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let text = text.into();
        Self {
            label: label.into(),
            placeholder: placeholder.into(),
            icon: None,
            longest: 60,
            selection: 0..text.len(),
            text,
            reversed: false,
            marked: None,
            focus: cx.focus_handle().tab_stop(true),
            shape: None,
            bounds: Bounds::default(),
            scroll: px(0.),
            selecting: false,
        }
    }

    pub fn icon(self, icon: Icon) -> Self {
        Self { icon: Some(icon), ..self }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
    }

    pub fn text(&self) -> &str {
        self.text.trim()
    }

    fn caret(&self) -> usize {
        if self.reversed { self.selection.start } else { self.selection.end }
    }

    fn before(&self, at: usize) -> usize {
        self.text[..at].char_indices().next_back().map_or(0, |(i, _)| i)
    }

    fn after(&self, at: usize) -> usize {
        self.text[at..].chars().next().map_or(at, |c| at + c.len_utf8())
    }

    fn word_before(&self, at: usize) -> usize {
        let trimmed = self.text[..at].trim_end_matches(|c| !is_word(c));
        trimmed.trim_end_matches(is_word).len()
    }

    fn word_after(&self, at: usize) -> usize {
        let rest = self.text[at..].trim_start_matches(is_word);
        self.text.len() - rest.trim_start_matches(|c| !is_word(c)).len()
    }

    fn go(&mut self, to: usize, select: bool, cx: &mut Context<Self>) {
        if select {
            let anchor = if self.reversed { self.selection.end } else { self.selection.start };
            self.reversed = to < anchor;
            self.selection = anchor.min(to)..anchor.max(to);
        } else {
            (self.selection, self.reversed) = (to..to, false);
        }
        cx.notify();
    }

    fn replace(&mut self, range: Range<usize>, new: &str, cx: &mut Context<Self>) {
        let room =
            self.longest.saturating_sub(self.text.chars().count() - self.text[range.clone()].chars().count());
        let new: String = new.chars().filter(|c| !c.is_control()).take(room).collect();
        self.text.replace_range(range.clone(), &new);
        let end = range.start + new.len();
        (self.selection, self.reversed, self.marked) = (end..end, false, None);
        cx.emit(InputEvent::Changed);
        cx.notify();
    }

    fn at_mouse(&self, mouse: Point<Pixels>) -> usize {
        self.shape.as_ref().map_or(0, |s| s.closest_index_for_x(mouse.x - self.bounds.left() + self.scroll))
    }

    fn pressed(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let at = self.at_mouse(event.position);
        match event.click_count {
            1 => {
                self.selecting = true;
                self.go(at, event.modifiers.shift, cx);
            }
            2 => {
                let start = self.text[..at].trim_end_matches(is_word).len();
                let end = self.text.len() - self.text[at..].trim_start_matches(is_word).len();
                (self.selection, self.reversed) = (start..end, false);
                cx.notify();
            }
            _ => {
                (self.selection, self.reversed) = (0..self.text.len(), false);
                cx.notify();
            }
        }
        cx.stop_propagation();
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let (ctrl, shift) = (key.modifiers.control && !key.modifiers.alt, key.modifiers.shift);
        let (at, selected) = (self.caret(), !self.selection.is_empty());
        match key.key.as_str() {
            "left" if selected && !shift => self.go(self.selection.start, false, cx),
            "right" if selected && !shift => self.go(self.selection.end, false, cx),
            "left" => self.go(if ctrl { self.word_before(at) } else { self.before(at) }, shift, cx),
            "right" => self.go(if ctrl { self.word_after(at) } else { self.after(at) }, shift, cx),
            "home" => self.go(0, shift, cx),
            "end" => self.go(self.text.len(), shift, cx),
            "backspace" | "delete" => {
                let range = match (selected, key.key == "backspace", ctrl) {
                    (true, ..) => self.selection.clone(),
                    (_, true, true) => self.word_before(at)..at,
                    (_, true, _) => self.before(at)..at,
                    (_, _, true) => at..self.word_after(at),
                    _ => at..self.after(at),
                };
                self.replace(range, "", cx);
            }
            "a" if ctrl => {
                (self.selection, self.reversed) = (0..self.text.len(), false);
                cx.notify();
            }
            "c" | "x" if ctrl => {
                if selected {
                    let text = self.text[self.selection.clone()].to_owned();
                    crate::outside::copy(text, cx);
                    if key.key == "x" {
                        self.replace(self.selection.clone(), "", cx);
                    }
                }
            }
            "v" if ctrl => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.replace(self.selection.clone(), &text, cx);
                }
            }
            "enter" => cx.emit(InputEvent::Accepted),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Place in the text of what Windows counts in units of 16 bits.
    fn byte_at(&self, unit: usize) -> usize {
        let mut units = 0;
        for (i, c) in self.text.char_indices() {
            if units >= unit {
                return i;
            }
            units += c.len_utf16();
        }
        self.text.len()
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.byte_at(range.start)..self.byte_at(range.end)
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        let units = |at: usize| self.text[..at].encode_utf16().count();
        units(range.start)..units(range.end)
    }

    /// Shapes the text, and scrolls it so that the caret shows.
    fn prepare(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &App) {
        let c = theme(cx);
        let style = window.text_style();
        let empty = self.text.is_empty();
        let shown: SharedString = if empty { self.placeholder.clone() } else { self.text.clone().into() };
        let run = |len: usize, underlined: bool| TextRun {
            len,
            font: style.font(),
            color: if empty { c.faint } else { c.text },
            background_color: None,
            underline: underlined.then(|| UnderlineStyle {
                color: Some(c.text),
                thickness: px(1.),
                wavy: false,
            }),
            strikethrough: None,
        };
        let marked = self.marked.clone().filter(|_| !empty).unwrap_or(0..0);
        let runs: Vec<TextRun> =
            [run(marked.start, false), run(marked.len(), true), run(shown.len() - marked.end, false)]
                .into_iter()
                .filter(|r| r.len > 0)
                .collect();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let shape = window.text_system().shape_line(shown, font_size, &runs, None);
        let caret = if empty { px(0.) } else { shape.x_for_index(self.caret()) };
        let width = bounds.size.width - px(2.);
        self.scroll = self.scroll.min(caret).max(caret - width).max(px(0.));
        (self.shape, self.bounds) = (Some(shape), bounds);
    }

    fn paint(this: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let c = theme(cx);
        let input = this.read(cx);
        let (bounds, focus, scroll) = (input.bounds, input.focus.clone(), input.scroll);
        let (selection, caret) = (input.selection.clone(), input.caret());
        let Some(shape) = input.shape.clone() else { return };
        window.handle_input(&focus, ElementInputHandler::new(bounds, this.clone()), cx);
        let focused = focus.is_focused(window);
        let x = |at: usize| bounds.left() - scroll + shape.x_for_index(at);
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            if focused && !selection.is_empty() {
                let marked = Bounds::from_corners(
                    point(x(selection.start), bounds.top()),
                    point(x(selection.end), bounds.bottom()),
                );
                window.paint_quad(fill(marked, c.good().opacity(0.35)));
            }
            let origin = point(bounds.left() - scroll, bounds.top());
            let _ = shape.paint(origin, bounds.size.height, gpui::TextAlign::Left, None, window, cx);
            if focused && selection.is_empty() {
                let caret = Bounds::new(
                    point(x(caret), bounds.top() + px(1.)),
                    size(px(1.5), bounds.size.height - px(2.)),
                );
                window.paint_quad(fill(caret, c.text));
            }
        });
    }
}

impl Render for Input {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx);
        let this = cx.entity();
        let focused = self.focus.is_focused(window);
        row()
            .id(ElementId::from(("input", cx.entity_id())))
            .w_full()
            .h(px(34.))
            .px(px(10.))
            .gap(px(8.))
            .rounded(theme::SOFT)
            .bg(c.well)
            .border_1()
            .border_color(if focused { c.muted } else { c.strong_line })
            .text_size(theme::BODY)
            .cursor(CursorStyle::IBeam)
            .role(Role::TextInput)
            .aria_label(self.label.clone())
            .aria_value(self.text.clone())
            .aria_placeholder(self.placeholder.clone())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::pressed))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.selecting = false))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.selecting = false))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.selecting {
                    this.go(this.at_mouse(event.position), true, cx);
                }
            }))
            .children(self.icon.map(|icon| icon.show(px(15.), c.muted)))
            .child(
                div().flex_1().min_w_0().h(px(20.)).child(
                    canvas(
                        {
                            let this = this.clone();
                            move |bounds, window, cx| {
                                this.update(cx, |input, cx| input.prepare(bounds, window, cx))
                            }
                        },
                        move |_, (), window, cx| Self::paint(&this, window, cx),
                    )
                    .size_full(),
                ),
            )
    }
}

impl EntityInputHandler for Input {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range);
        *actual = Some(self.range_to_utf16(&range));
        Some(self.text[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: self.range_to_utf16(&self.selection), reversed: self.reversed })
    }

    fn set_selected_text_range(&mut self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>) {
        (self.selection, self.reversed) = (self.range_from_utf16(&range), false);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.text.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range
            .map(|r| self.range_from_utf16(&r))
            .or(self.marked.clone())
            .unwrap_or(self.selection.clone());
        self.replace(range, new, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range
            .map(|r| self.range_from_utf16(&r))
            .or(self.marked.clone())
            .unwrap_or(self.selection.clone());
        let start = range.start;
        self.replace(range, new, cx);
        let end = self.selection.end;
        self.marked = (end > start).then_some(start..end);
        if let Some(selected) = selected {
            let units = self.text[..start].encode_utf16().count();
            let at = self.byte_at(units + selected.end).min(end);
            self.selection = at..at;
        }
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_from_utf16(&range);
        let shape = self.shape.as_ref()?;
        let x = |at: usize| bounds.left() - self.scroll + shape.x_for_index(at);
        Some(Bounds::from_corners(point(x(range.start), bounds.top()), point(x(range.end), bounds.bottom())))
    }

    fn character_index_for_point(
        &mut self,
        at: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let at = self.at_mouse(at);
        Some(self.text[..at].encode_utf16().count())
    }
}
