//! Rotary knobs: the one of the mark, with its slot and its scale.

use super::control::{Control, Travel};
use crate::theme::theme;
use gpui::{
    Background, Bounds, BoxShadow, ElementId, Hsla, PathBuilder, Pixels, Point, SharedString, Window,
    linear_color_stop, linear_gradient, point, px, quad, size,
};
use std::f32::consts::PI;

/// The scale goes from 7 to 5 o'clock.
const START: f32 = PI * 0.75;
const SWEEP: f32 = PI * 1.5;

pub fn on_circle(center: Point<Pixels>, radius: Pixels, angle: f32) -> Point<Pixels> {
    point(center.x + radius * angle.cos(), center.y + radius * angle.sin())
}

/// Part of the scale, between two values from 0 to 1.
pub fn arc(
    center: Point<Pixels>,
    radius: Pixels,
    from: f32,
    to: f32,
    width: Pixels,
    color: impl Into<Background>,
    window: &mut Window,
) {
    if to - from < 0.002 {
        return;
    }
    let angle = |value: f32| START + SWEEP * value;
    let mut path = PathBuilder::stroke(width);
    path.move_to(on_circle(center, radius, angle(from)));
    let steps = ((to - from) * 40.).ceil() as usize;
    for i in 1..=steps {
        path.line_to(on_circle(center, radius, angle(from + (to - from) * i as f32 / steps as f32)));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// `middle` is the place the coloured part starts from. A knob switched off is drawn without colour.
pub fn knob(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: f32,
    middle: f32,
    color: Option<Hsla>,
) -> Control {
    Control::new(id, label, value, Travel::Turn(px(180.)), move |bounds, look, window, cx| {
        let c = theme(cx);
        let center = bounds.center();
        let radius = bounds.size.width.min(bounds.size.height) / 2.;
        let track = radius - px(2.);
        arc(center, track, 0., 1., px(3.), if c.dark { c.strong_line } else { c.line }, window);
        if let Some(color) = color {
            arc(center, track, middle.min(look.value), middle.max(look.value), px(3.), color, window);
        }
        let body = radius - px(8.);
        let disc = Bounds::centered_at(center, size(body * 2., body * 2.));
        let depth = if look.held { 2. } else { 5. };
        let shadow = BoxShadow::new(px(0.), px(depth / 2.), c.shadow).blur_radius(px(depth));
        window.paint_drop_shadows(disc, body.into(), &[shadow]);
        let (light, deep) =
            if look.hovered || look.held { (c.hover, c.raised) } else { (c.raised, c.surface) };
        let light = if c.dark { light.blend(c.text.opacity(0.07)) } else { light };
        let face = linear_gradient(180., linear_color_stop(light, 0.), linear_color_stop(deep, 1.));
        window.paint_quad(quad(disc, body, face, px(1.), c.strong_line, Default::default()));
        let angle = START + SWEEP * look.value;
        let mut slot = PathBuilder::stroke(px(3.));
        slot.move_to(on_circle(center, body * 0.35, angle));
        slot.line_to(on_circle(center, body * 0.82, angle));
        if let Ok(slot) = slot.build() {
            window.paint_path(slot, if color.is_some() { c.text } else { c.faint });
        }
    })
}
