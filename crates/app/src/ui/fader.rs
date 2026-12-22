//! Faders and sliders: a groove, and a cap that one takes.

use super::control::{Control, Look, Travel, handle_at};
use crate::theme::theme;
use gpui::{
    App, Bounds, BoxShadow, ElementId, Hsla, Pixels, SharedString, Styled, Window, fill, linear_color_stop,
    linear_gradient, point, px, quad, size,
};

/// Cap of a fader, seen from above.
const CAP: (Pixels, Pixels) = (px(34.), px(54.));

/// Tall fader of a strip, with its engraved scale.
pub fn fader(id: impl Into<ElementId>, label: impl Into<SharedString>, value: f32, color: Hsla) -> Control {
    let travel = Travel::Up(CAP.1);
    Control::new(id, label, value, travel, move |bounds, look, window, cx| {
        let c = theme(cx);
        let scale = |value: f32| handle_at(bounds, travel, value).y;
        for mark in 0..=20 {
            let long = mark % 5 == 0;
            let length = if long { px(12.) } else { px(6.) };
            let y = window.pixel_snap(scale(mark as f32 / 20.));
            for x in [bounds.left(), bounds.right() - length] {
                let line = Bounds::new(point(x, y), size(length, px(1.)));
                window.paint_quad(fill(line, if long { c.faint } else { c.strong_line }));
            }
        }
        let center = bounds.center().x;
        groove(
            Bounds::new(
                point(center - px(3.), bounds.top() + px(6.)),
                size(px(6.), bounds.size.height - px(12.)),
            ),
            window,
            cx,
        );
        let middle = handle_at(bounds, travel, look.value);
        let cap = Bounds::centered_at(middle, size(CAP.0, CAP.1));
        paint_cap(cap, look, window, cx);
        // The line one reads, between two grips.
        for (offset, height, color) in [
            (-12., 1., c.strong_line),
            (-8., 1., c.strong_line),
            (0., 3., color),
            (8., 1., c.strong_line),
            (12., 1., c.strong_line),
        ] {
            let y = middle.y + px(offset - height / 2.);
            let line = Bounds::new(point(cap.left() + px(4.), y), size(CAP.0 - px(8.), px(height)));
            window.paint_quad(fill(line, color).corner_radii(px(height / 2.)));
        }
    })
}

fn groove(bounds: Bounds<Pixels>, window: &mut Window, cx: &App) {
    let c = theme(cx);
    window.paint_quad(quad(bounds, px(3.), c.well, px(1.), c.strong_line, Default::default()));
}

fn paint_cap(cap: Bounds<Pixels>, look: Look, window: &mut Window, cx: &App) {
    let c = theme(cx);
    let near = if look.held { 3. } else { 6. };
    let shadow = BoxShadow::new(px(0.), px(near / 2.), c.shadow).blur_radius(px(near));
    window.paint_drop_shadows(cap, px(5.).into(), &[shadow]);
    let (light, deep) = if look.hovered || look.held { (c.hover, c.raised) } else { (c.raised, c.surface) };
    let light = if c.dark { light.blend(c.text.opacity(0.06)) } else { light };
    // Hollow in the middle, where the finger rests.
    let body = linear_gradient(180., linear_color_stop(light, 0.), linear_color_stop(deep, 1.));
    window.paint_quad(quad(cap, px(5.), body, px(1.), c.strong_line, Default::default()));
}

/// Horizontal slider. `middle` is the place the coloured part starts from: 0 for a volume, 0.5 for a
/// balance.
pub fn slider(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: f32,
    middle: f32,
    color: Hsla,
) -> Control {
    let travel = Travel::Right(px(14.));
    Control::new(id, label, value, travel, move |bounds, look, window, cx| {
        let c = theme(cx);
        let y = bounds.center().y;
        groove(
            Bounds::new(point(bounds.left() + px(4.), y - px(2.5)), size(bounds.size.width - px(8.), px(5.))),
            window,
            cx,
        );
        // The middle of a balance is marked.
        if middle > 0. && middle < 1. {
            let mark = Bounds::centered_at(handle_at(bounds, travel, middle), size(px(1.), px(15.)));
            window.paint_quad(fill(mark, c.faint));
        }
        let (from, to) = (handle_at(bounds, travel, middle).x, handle_at(bounds, travel, look.value).x);
        let start = if middle == 0. { bounds.left() + px(5.) } else { from };
        let line = Bounds::from_corners(point(start.min(to), y - px(1.5)), point(start.max(to), y + px(1.5)));
        window.paint_quad(fill(line, color).corner_radii(px(1.5)));
        let cap = Bounds::centered_at(point(to, y), size(px(14.), px(22.)));
        paint_cap(cap, look, window, cx);
        let line = Bounds::centered_at(point(to, y), size(px(2.), px(12.)));
        window.paint_quad(fill(line, if look.held { color } else { c.muted }).corner_radii(px(1.)));
    })
    .h(px(26.))
    .min_w(px(60.))
}
