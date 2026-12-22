//! Level meters: ladders whose colours are those of the metals, from steel to rust.

use crate::live::{Live, Needle, Source, live, position};
use crate::theme::theme;
use gpui::{App, Bounds, Canvas, Pixels, Window, fill, point, px, size};

/// Height of a rung, then distance from one to the next.
const RUNG: Pixels = px(3.);
const PITCH: Pixels = px(5.);

/// Level in dBFS at each height: the reverse of [`position`].
fn level_at(place: f32) -> f32 {
    let (mut low, mut high) = (-60f32, 0f32);
    for _ in 0..12 {
        let middle = (low + high) / 2.;
        if position(middle) < place { low = middle } else { high = middle }
    }
    low
}

/// A ladder that fills its bounds, upwards.
pub fn paint_ladder(bounds: Bounds<Pixels>, needle: Needle, window: &mut Window, cx: &App) {
    let c = theme(cx);
    let rungs = (bounds.size.height / PITCH).floor() as usize;
    let (lit, top) = (position(needle.db) * rungs as f32, position(needle.top) * rungs as f32);
    for i in 0..rungs {
        let y = bounds.bottom() - PITCH * i as f32 - RUNG;
        let on = (i as f32) < lit || (top > 0.5 && i == top as usize);
        let color = if on { c.level(level_at((i as f32 + 0.5) / rungs as f32)) } else { c.line };
        window.paint_quad(
            fill(Bounds::new(point(bounds.left(), y), size(bounds.size.width, RUNG)), color)
                .corner_radii(px(1.)),
        );
    }
}

/// Meter of a device or of a group.
pub fn ladder(source: Source) -> Canvas<()> {
    live(move |bounds, live, window, cx| {
        let needle = live.level(source.clone());
        paint_ladder(bounds, needle, window, cx);
    })
}

/// Thin line under a program: it only says that something plays, and how loud.
pub fn thread(source: Source) -> Canvas<()> {
    live(move |bounds, live: &mut Live, window, cx| {
        let needle = live.level(source.clone());
        let width = bounds.size.width * position(needle.db);
        if width > px(0.5) {
            let bar = Bounds::new(bounds.origin, size(width, bounds.size.height));
            window.paint_quad(fill(bar, theme(cx).level(needle.db)));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_height_has_its_level() {
        for db in [-55., -42., -20., -12., -3.] {
            assert!((level_at(position(db)) - db).abs() < 0.1, "{db}");
        }
    }
}
