//! What is turned or slid: fader, knob, slider, line of a program. The gestures are the same
//! everywhere: drag, wheel, arrows, Shift for small steps, double click for the usual value.

use crate::outside;
use crate::theme::{self, theme};
use gpui::{
    AccessibleAction, AnyElement, App, Bounds, BoxShadow, CursorStyle, ElementId, Entity, HitboxBehavior,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Orientation,
    Pixels, Point, RenderOnce, Role, ScrollDelta, ScrollEvent, SharedString, StyleRefinement, Styled, Window,
    canvas, div, point, prelude::*, px,
};
use rustudio_core::text;
use std::rc::Rc;

/// How a movement of the mouse changes the value.
#[derive(Clone, Copy, PartialEq)]
pub enum Travel {
    /// A handle follows the mouse on the height or on the width of the control. The length is the
    /// part the handle takes.
    Up(Pixels),
    Right(Pixels),
    /// Up or right turns the button. The whole range takes this length.
    Turn(Pixels),
}

/// What there is to paint.
#[derive(Clone, Copy)]
pub struct Look {
    /// From 0 to 1.
    pub value: f32,
    pub hovered: bool,
    pub held: bool,
}

type Paint = Box<dyn FnOnce(Bounds<Pixels>, Look, &mut Window, &mut App)>;
type OnChange = Rc<dyn Fn(f32, &mut Window, &mut App)>;

/// A gesture in progress.
#[derive(Default)]
struct Grip {
    hovered: bool,
    /// Where the mouse was, and the value it had reached, even beyond the ends.
    held: Option<(Point<Pixels>, f32)>,
    /// Value to announce at the next picture: a mouse can move a thousand times per second.
    wanted: Option<f32>,
}

#[derive(IntoElement)]
pub struct Control {
    id: ElementId,
    label: SharedString,
    text: SharedString,
    value: f32,
    usual: Option<f32>,
    step: f32,
    travel: Travel,
    wheel: bool,
    style: StyleRefinement,
    paint: Paint,
    /// What lies over the painting.
    children: Vec<AnyElement>,
    change: Option<OnChange>,
}

impl Control {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        value: f32,
        travel: Travel,
        paint: impl FnOnce(Bounds<Pixels>, Look, &mut Window, &mut App) + 'static,
    ) -> Self {
        let value = value.clamp(0., 1.);
        Self {
            id: id.into(),
            label: label.into(),
            text: text::percent(value * 100.).into(),
            value,
            usual: None,
            step: 0.02,
            travel,
            wheel: true,
            style: StyleRefinement::default(),
            paint: Box::new(paint),
            children: Vec::new(),
            change: None,
        }
    }

    /// Value as it is read aloud: « −20 dB ».
    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = text.into();
        self
    }

    /// Value a double click returns to.
    pub fn usual(mut self, value: Option<f32>) -> Self {
        self.usual = value.map(|v| v.clamp(0., 1.));
        self
    }

    pub fn step(mut self, step: f32) -> Self {
        self.step = step;
        self
    }

    /// In a page that scrolls, the wheel belongs to the page.
    pub fn without_wheel(mut self) -> Self {
        self.wheel = false;
        self
    }

    pub fn on_change(mut self, change: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl Styled for Control {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for Control {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

/// Announces a value at the next picture, or replaces the one that was about to be.
fn want(grip: &Entity<Grip>, value: f32, change: &OnChange, window: &Window, cx: &mut App) {
    let waiting = grip.update(cx, |g, _| g.wanted.replace(value.clamp(0., 1.)).is_some());
    if !waiting {
        let (grip, change) = (grip.clone(), change.clone());
        let announce = move |window: &mut Window, cx: &mut App| {
            if let Some(value) = grip.update(cx, |g, _| g.wanted.take()) {
                change(value, window, cx);
            }
        };
        if outside::is_out_of_reach() {
            // Windows never asks a hidden window for its next picture.
            window.defer(cx, announce);
        } else {
            window.on_next_frame(announce);
        }
    }
}

/// Ring around the element the keyboard acts on.
pub fn focus_ring(cx: &App) -> Vec<BoxShadow> {
    let c = theme(cx);
    vec![
        BoxShadow::new(px(0.), px(0.), c.window).spread_radius(px(1.5)),
        BoxShadow::new(px(0.), px(0.), c.text).spread_radius(px(3.)),
    ]
}

impl RenderOnce for Control {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let grip = window.use_keyed_state(self.id.clone(), cx, |_, _| Grip::default());
        let Self { value, usual, step, travel, .. } = self;
        let change = self.change.unwrap_or_else(|| Rc::new(|_, _, _| {}));
        let look = {
            let g = grip.read(cx);
            Look { value, hovered: g.hovered, held: g.held.is_some() }
        };
        let paint = self.paint;
        let surface = {
            let (grip, change) = (grip.clone(), change.clone());
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |bounds, hitbox, window, cx| {
                    paint(bounds, look, window, cx);
                    window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
                    window.on_mouse_event({
                        let (grip, change) = (grip.clone(), change.clone());
                        let hitbox = hitbox.clone();
                        move |event: &MouseDownEvent, phase, window, cx| {
                            if !phase.bubble()
                                || event.button != MouseButton::Left
                                || !hitbox.is_hovered(window)
                            {
                                return;
                            }
                            if event.click_count == 2 {
                                if let Some(usual) = usual {
                                    want(&grip, usual, &change, window, cx);
                                }
                                return;
                            }
                            let start = under(event.position, bounds, travel, value);
                            if start != value {
                                want(&grip, start, &change, window, cx);
                            }
                            window.capture_pointer(hitbox.id);
                            grip.update(cx, |g, cx| {
                                g.held = Some((event.position, start));
                                cx.notify();
                            });
                        }
                    });
                    window.on_mouse_event({
                        let (grip, change) = (grip.clone(), change.clone());
                        move |event: &MouseMoveEvent, phase, window, cx| {
                            let Some((last, value)) = grip.read(cx).held.filter(|_| phase.capture()) else {
                                return;
                            };
                            let moved = event.position - last;
                            let (moved, length) = match travel {
                                Travel::Up(handle) => (-moved.y, bounds.size.height - handle),
                                Travel::Right(handle) => (moved.x, bounds.size.width - handle),
                                Travel::Turn(length) => (moved.x - moved.y, length),
                            };
                            let slow = if event.modifiers.shift { 0.2 } else { 1. };
                            let value = value + moved / length.max(px(1.)) * slow;
                            grip.update(cx, |g, _| g.held = Some((event.position, value)));
                            want(&grip, value, &change, window, cx);
                        }
                    });
                    window.on_mouse_event({
                        let grip = grip.clone();
                        move |event: &MouseUpEvent, phase, _, cx| {
                            if phase.capture()
                                && event.button == MouseButton::Left
                                && grip.read(cx).held.is_some()
                            {
                                grip.update(cx, |g, cx| {
                                    g.held = None;
                                    cx.notify();
                                });
                            }
                        }
                    });
                    if self.wheel {
                        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                            if phase.bubble() && hitbox.should_handle_scroll(window) {
                                let lines = match event.delta {
                                    ScrollDelta::Lines(delta) => delta.y + delta.x,
                                    ScrollDelta::Pixels(delta) => (delta.y + delta.x) / px(40.),
                                };
                                let slow = if event.modifiers.shift { 0.2 } else { 1. };
                                let from = grip.read(cx).wanted.unwrap_or(value);
                                want(&grip, from + lines.clamp(-3., 3.) * step * slow, &change, window, cx);
                                cx.stop_propagation();
                            }
                        });
                    }
                },
            )
            .absolute()
            .size_full()
        };
        let by_steps = {
            let (grip, change) = (grip.clone(), change);
            Rc::new(move |steps: f32, window: &mut Window, cx: &mut App| {
                let from = grip.read(cx).wanted.unwrap_or(value);
                want(&grip, from + steps * step, &change, window, cx);
            })
        };
        let orientation = match travel {
            Travel::Right(_) => Orientation::Horizontal,
            _ => Orientation::Vertical,
        };
        let mut element = div()
            .id(self.id)
            .relative()
            .rounded(theme::TIGHT)
            .focusable()
            .tab_stop(true)
            .role(Role::Slider)
            .aria_label(self.label)
            .aria_value(self.text)
            .aria_numeric_value(f64::from(value * 100.))
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(100.)
            .aria_orientation(orientation)
            .focus_visible(|s| s.shadow(focus_ring(cx)))
            .on_hover(move |hovered, _, cx| {
                grip.update(cx, |g, cx| {
                    g.hovered = *hovered;
                    cx.notify();
                });
            })
            .on_a11y_action(AccessibleAction::Increment, {
                let by = by_steps.clone();
                move |_, window, cx| by(1., window, cx)
            })
            .on_a11y_action(AccessibleAction::Decrement, {
                let by = by_steps.clone();
                move |_, window, cx| by(-1., window, cx)
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let slow = if event.keystroke.modifiers.shift { 0.2 } else { 1. };
                let steps = match event.keystroke.key.as_str() {
                    "up" | "right" => slow,
                    "down" | "left" => -slow,
                    "pageup" => 5.,
                    "pagedown" => -5.,
                    "home" => -1. / step,
                    "end" => 1. / step,
                    "backspace" | "delete" => match usual {
                        Some(usual) => (usual - value) / step,
                        None => return,
                    },
                    _ => return,
                };
                by_steps(steps, window, cx);
                cx.stop_propagation();
            })
            .child(surface)
            .children(self.children);
        element.style().refine(&self.style);
        element
    }
}

/// Value to start from when the mouse goes down: the current one on the handle, the one under the
/// mouse elsewhere on the groove.
fn under(at: Point<Pixels>, bounds: Bounds<Pixels>, travel: Travel, value: f32) -> f32 {
    let (at, handle, length) = match travel {
        Travel::Up(handle) => (bounds.bottom() - at.y, handle, bounds.size.height),
        Travel::Right(handle) => (at.x - bounds.left(), handle, bounds.size.width),
        Travel::Turn(_) => return value,
    };
    let free = (length - handle).max(px(1.));
    if (at - handle / 2. - free * value).abs() <= handle / 2. {
        value
    } else {
        ((at - handle / 2.) / free).clamp(0., 1.)
    }
}

/// Middle of the handle for a value.
pub fn handle_at(bounds: Bounds<Pixels>, travel: Travel, value: f32) -> Point<Pixels> {
    let center = bounds.center();
    match travel {
        Travel::Up(handle) => {
            point(center.x, bounds.bottom() - handle / 2. - (bounds.size.height - handle) * value)
        }
        Travel::Right(handle) => {
            point(bounds.left() + handle / 2. + (bounds.size.width - handle) * value, center.y)
        }
        Travel::Turn(_) => center,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    #[test]
    fn a_click_beside_the_handle_brings_it_there() {
        let bounds = Bounds::new(point(px(10.), px(10.)), size(px(30.), px(250.)));
        let travel = Travel::Up(px(50.));
        let at = |y: f32| point(px(20.), px(y));
        assert_eq!(handle_at(bounds, travel, 0.5).y, px(135.));
        assert_eq!(under(at(150.), bounds, travel, 0.5), 0.5);
        assert_eq!(under(at(35.), bounds, travel, 0.5), 1.);
        assert_eq!(under(at(12.), bounds, travel, 0.5), 1.);
        assert!((under(at(185.), bounds, travel, 0.5) - 0.25).abs() < 0.001);
        assert_eq!(under(at(12.), bounds, Travel::Turn(px(100.)), 0.3), 0.3);
    }
}
