//! Menus, and the buttons that open them.

use super::button::Button;
use super::control::focus_ring;
use super::icon::Icon;
use super::{MEDIUM, column, hint, row};
use crate::theme::{self, theme};
use gpui::{
    Anchor, AnyElement, App, Bounds, BoxShadow, ElementId, FocusHandle, Hsla, IntoElement, KeyDownEvent,
    MouseButton, Pixels, Point, RenderImage, RenderOnce, Role, SharedString, StyleRefinement, Styled, Window,
    anchored, canvas, deferred, div, img, point, prelude::*, px,
};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

type Run = Rc<dyn Fn(&mut Window, &mut App)>;

/// Shadow of what floats over the page.
pub fn float(cx: &App) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.), px(6.), theme(cx).shadow).blur_radius(px(18.))]
}

#[derive(Clone)]
pub struct Item {
    label: SharedString,
    detail: Option<SharedString>,
    icon: Option<Icon>,
    /// Colour of the plate drawn instead of an icon.
    color: Option<Hsla>,
    /// Icon of a program.
    picture: Option<Arc<RenderImage>>,
    chosen: bool,
    danger: bool,
    run: Option<Run>,
}

impl Item {
    pub fn new(label: impl Into<SharedString>, run: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self { run: Some(Rc::new(run)), ..Self::note(label) }
    }

    /// A line that only informs.
    pub fn note(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            detail: None,
            icon: None,
            color: None,
            picture: None,
            chosen: false,
            danger: false,
            run: None,
        }
    }

    pub fn detail(self, detail: impl Into<SharedString>) -> Self {
        let detail = detail.into();
        Self { detail: Some(detail).filter(|d| !d.is_empty()), ..self }
    }

    pub fn icon(self, icon: Icon) -> Self {
        Self { icon: Some(icon), ..self }
    }

    pub fn color(self, color: Hsla) -> Self {
        Self { color: Some(color), ..self }
    }

    pub fn picture(self, picture: Arc<RenderImage>) -> Self {
        Self { picture: Some(picture), ..self }
    }

    pub fn chosen(self, chosen: bool) -> Self {
        Self { chosen, ..self }
    }

    pub fn danger(self) -> Self {
        Self { danger: true, ..self }
    }
}

#[derive(Clone)]
enum Line {
    Title(SharedString),
    Rule,
    Item(Item),
}

#[derive(Clone, Default)]
pub struct Menu(Vec<Line>);

impl Menu {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.0.push(Line::Title(title.into()));
        self
    }

    pub fn rule(mut self) -> Self {
        self.0.push(Line::Rule);
        self
    }

    pub fn item(mut self, item: Item) -> Self {
        self.0.push(Line::Item(item));
        self
    }

    pub fn items(self, items: impl IntoIterator<Item = Item>) -> Self {
        items.into_iter().fold(self, Self::item)
    }

    /// The lines of another menu after these.
    pub fn and(mut self, other: Self) -> Self {
        self.0.extend(other.0);
        self
    }

    fn usable(&self) -> Vec<usize> {
        let usable = |line: &Line| matches!(line, Line::Item(Item { run: Some(_), .. }));
        self.0.iter().enumerate().filter(|(_, line)| usable(line)).map(|(i, _)| i).collect()
    }
}

/// State of a button and of its menu.
struct Opened {
    open: bool,
    /// Line the keyboard or the mouse is on.
    at: Option<usize>,
    /// Place of the mouse for a menu opened with the right button.
    mouse: Option<Point<Pixels>>,
    closed: Option<Instant>,
    button: Bounds<Pixels>,
    focus: FocusHandle,
    before: Option<FocusHandle>,
}

type Trigger = Box<dyn FnOnce(bool, &mut Window, &mut App) -> AnyElement>;

/// Something that opens a menu when it is clicked.
#[derive(IntoElement)]
pub struct Dropdown {
    id: ElementId,
    label: SharedString,
    trigger: Trigger,
    menu: Rc<dyn Fn(&mut Window, &mut App) -> Menu>,
    /// Only the right button opens it: the left one already does something else.
    aside: bool,
    /// Shown while the mouse is over this group, while it is open, or under the keyboard.
    shy: Option<SharedString>,
    style: StyleRefinement,
}

impl Dropdown {
    pub fn new<E: IntoElement>(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        trigger: impl FnOnce(bool, &mut Window, &mut App) -> E + 'static,
        menu: impl Fn(&mut Window, &mut App) -> Menu + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            trigger: Box::new(|open, window, cx| trigger(open, window, cx).into_any_element()),
            menu: Rc::new(menu),
            aside: false,
            shy: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn aside(self) -> Self {
        Self { aside: true, ..self }
    }

    pub fn shy(self, group: impl Into<SharedString>) -> Self {
        Self { shy: Some(group.into()), ..self }
    }

    /// Opened by a button of the usual kind.
    pub fn button(
        button: Button,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        menu: impl Fn(&mut Window, &mut App) -> Menu + 'static,
    ) -> Self {
        Self::new(id, label, move |_, _, _| button, menu)
    }
}

impl Styled for Dropdown {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// Usual look of a choice in a list: the current one, and an arrow.
pub fn select(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    shown: impl Into<SharedString>,
    menu: impl Fn(&mut Window, &mut App) -> Menu + 'static,
) -> Dropdown {
    let shown = shown.into();
    Dropdown::new(
        id,
        label,
        move |open, _, cx| {
            let c = theme(cx);
            row()
                .w_full()
                .h(px(32.))
                .pl(px(10.))
                .pr(px(8.))
                .gap(px(6.))
                .rounded(theme::SOFT)
                .bg(if open { c.hover } else { c.raised })
                .border_1()
                .border_color(c.strong_line)
                .hover(|s| s.bg(c.hover))
                .text_size(theme::BODY)
                .child(div().flex_1().min_w_0().truncate().child(shown))
                .child(Icon::DOWN.show(px(12.), c.muted))
        },
        menu,
    )
}

impl RenderOnce for Dropdown {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, cx| Opened {
            open: false,
            at: None,
            mouse: None,
            closed: None,
            button: Bounds::default(),
            focus: cx.focus_handle(),
            before: None,
        });
        let open = state.read(cx).open;
        let ring = focus_ring(cx);
        let trigger = (self.trigger)(open, window, cx);
        let show = {
            let state = state.clone();
            move |mouse: Option<Point<Pixels>>, window: &mut Window, cx: &mut App| {
                let before = window.focused(cx);
                let focus = state.update(cx, |s, cx| {
                    // The click that closes the menu also falls on its button.
                    let just_closed = s.closed.is_some_and(|t| t.elapsed() < Duration::from_millis(250));
                    if s.open || (just_closed && mouse.is_none()) {
                        return None;
                    }
                    (s.open, s.at, s.mouse, s.before) = (true, None, mouse, before);
                    cx.notify();
                    Some(s.focus.clone())
                });
                if let Some(focus) = focus {
                    window.defer(cx, move |window, cx| window.focus(&focus, cx));
                }
            }
        };
        let place = {
            let state = state.clone();
            canvas(move |bounds, _, cx| state.update(cx, |s, _| s.button = bounds), |_, (), _, _| {})
                .absolute()
                .size_full()
        };
        let panel = open.then(|| panel((self.menu)(window, cx), &state, cx));
        let mut element = div()
            .id(self.id)
            .relative()
            .min_w_0()
            .rounded(theme::SOFT)
            .when(!self.aside, |el| el.role(Role::ComboBox).aria_label(self.label).aria_expanded(open))
            .child(place)
            .child(trigger)
            .children(panel)
            .when_some(self.shy.filter(|_| !open), |el, group| {
                el.opacity(0.).group_hover(group, |s| s.opacity(1.))
            });
        let aside = show.clone();
        element = element.on_mouse_down(MouseButton::Right, move |event, window, cx| {
            aside(Some(event.position), window, cx);
            cx.stop_propagation();
        });
        if !self.aside {
            element = element
                .focusable()
                .tab_stop(true)
                .cursor_pointer()
                .focus_visible(|s| s.opacity(1.).shadow(ring))
                .on_click(move |_, window, cx| {
                    show(None, window, cx);
                    cx.stop_propagation();
                });
        }
        element.style().refine(&self.style);
        element
    }
}

fn close(state: &gpui::Entity<Opened>, window: &mut Window, cx: &mut App) {
    let before = state.update(cx, |s, cx| {
        (s.open, s.closed) = (false, Some(Instant::now()));
        cx.notify();
        s.before.take()
    });
    match before {
        Some(before) => window.focus(&before, cx),
        None => window.blur(cx),
    }
}

/// The menu itself, over the page.
fn panel(menu: Menu, state: &gpui::Entity<Opened>, cx: &App) -> impl IntoElement {
    let c = theme(cx);
    let s = state.read(cx);
    let (at, usable) = (s.at, menu.usable());
    let marked = menu.0.iter().any(|line| matches!(line, Line::Item(item) if item.chosen));
    let place = match s.mouse {
        Some(mouse) => anchored().anchor(Anchor::TopLeft).position(mouse),
        None => anchored()
            .anchor(Anchor::TopLeft)
            .attach(s.button, Anchor::BottomLeft)
            .offset(point(px(0.), px(4.))),
    };
    let runs: Vec<Option<Run>> =
        menu.0.iter().map(|line| if let Line::Item(item) = line { item.run.clone() } else { None }).collect();
    let keys = {
        let state = state.clone();
        move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
            let place = at.and_then(|at| usable.iter().position(|i| *i == at));
            let last = usable.len().saturating_sub(1);
            let next = match event.keystroke.key.as_str() {
                "down" => place.map_or(0, |p| if p == last { 0 } else { p + 1 }),
                "up" => place.map_or(last, |p| if p == 0 { last } else { p - 1 }),
                "home" => 0,
                "end" => last,
                "enter" | "space" => {
                    if let Some(run) = at.and_then(|at| runs[at].clone()) {
                        close(&state, window, cx);
                        run(window, cx);
                    }
                    return cx.stop_propagation();
                }
                "escape" | "tab" => {
                    close(&state, window, cx);
                    return cx.stop_propagation();
                }
                _ => return,
            };
            let next = usable.get(next).copied();
            state.update(cx, |s, cx| {
                s.at = next;
                cx.notify();
            });
            cx.stop_propagation();
        }
    };
    let outside = {
        let state = state.clone();
        move |_: &gpui::MouseDownEvent, window: &mut Window, cx: &mut App| close(&state, window, cx)
    };
    let width = s.button.size.width.max(px(200.));
    let lines = menu.0.into_iter().enumerate().map(|(i, line)| match line {
        Line::Title(title) => hint(cx).px(px(10.)).pt(px(8.)).pb(px(4.)).child(title).into_any_element(),
        Line::Rule => div().h(px(1.)).my(px(5.)).mx(px(-5.)).bg(c.line).into_any_element(),
        Line::Item(item) => line_of(i, item, at == Some(i), marked, state, cx).into_any_element(),
    });
    deferred(
        place.snap_to_window_with_margin(px(8.)).child(
            column()
                .id("menu")
                .track_focus(&s.focus)
                .role(Role::Menu)
                .occlude()
                .min_w(width)
                .max_w(px(360.))
                .max_h(px(380.))
                .overflow_y_scroll()
                .p(px(5.))
                .rounded(px(8.))
                .bg(c.raised)
                .border_1()
                .border_color(c.strong_line)
                .shadow(float(cx))
                .text_size(theme::BODY)
                .font_weight(super::REGULAR)
                .text_color(c.text)
                .on_mouse_down_out(outside)
                .on_key_down(keys)
                .children(lines),
        ),
    )
    .priority(2)
}

fn line_of(
    i: usize,
    item: Item,
    on: bool,
    marked: bool,
    state: &gpui::Entity<Opened>,
    cx: &App,
) -> impl IntoElement {
    let c = theme(cx);
    let ink = match (&item.run, item.danger) {
        (None, _) => c.faint,
        (_, true) => c.bad(),
        _ => c.text,
    };
    let (hovering, closing) = (state.clone(), state.clone());
    row()
        .id(i)
        .flex_none()
        .min_h(px(30.))
        .px(px(9.))
        .py(px(5.))
        .gap(px(9.))
        .rounded(theme::TIGHT)
        .text_color(ink)
        .role(Role::MenuItem)
        .aria_label(item.label.clone())
        .when(on, |el| el.bg(c.hover))
        // A column for the marks, as soon as one line has one.
        .when(marked, |el| {
            el.child(
                div().w(px(13.)).flex_none().children(item.chosen.then(|| Icon::CHECK.show(px(13.), c.text))),
            )
        })
        .children(item.icon.map(|icon| icon.show(px(16.), if item.danger { ink } else { c.muted })))
        .children(item.color.map(|color| div().flex_none().size(px(11.)).rounded(px(3.)).bg(color)))
        .children(item.picture.map(|picture| img(picture).flex_none().size(px(18.))))
        .child(
            column()
                .flex_1()
                .min_w_0()
                .child(div().truncate().when(item.chosen, |el| el.font_weight(MEDIUM)).child(item.label))
                .children(item.detail.map(|detail| hint(cx).truncate().child(detail))),
        )
        .when_some(item.run, |el, run| {
            el.cursor_pointer()
                .on_hover(move |hovered, _, cx| {
                    if *hovered {
                        hovering.update(cx, |s, cx| {
                            s.at = Some(i);
                            cx.notify();
                        });
                    }
                })
                .on_click(move |_, window, cx| {
                    close(&closing, window, cx);
                    run(window, cx);
                    cx.stop_propagation();
                })
        })
}
