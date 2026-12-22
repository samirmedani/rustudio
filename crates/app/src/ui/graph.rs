//! Drawings of sound: the curve of an equalizer, and the voice as it goes by.

use crate::live::{Live, Ribbon, Side, live, position};
use crate::theme::{self, theme};
use gpui::{
    App, Bounds, Canvas, Hsla, PathBuilder, Pixels, Point, TextRun, Window, canvas, fill, point, px, size,
};
use rustudio_dsp::analysis::{log_frequency, response_db};
use rustudio_dsp::{Band, Flow, gain_to_db};

/// Response of an equalizer at `count` places of the logarithmic scale, in decibels.
pub fn response(bands: &[Band], count: usize) -> Vec<f32> {
    let last = count.saturating_sub(1).max(1) as f32;
    (0..count)
        .map(|i| response_db(bands, f64::from(log_frequency(i as f32 / last)), 48_000.) as f32)
        .collect()
}

/// Places of a curve on the screen. `range` decibels take half of the height.
pub fn points(bounds: Bounds<Pixels>, curve: &[f32], range: f32) -> Vec<Point<Pixels>> {
    let last = curve.len().saturating_sub(1).max(1) as f32;
    let middle = bounds.center().y;
    let place = |(i, db): (usize, &f32)| {
        let height = (db / range).clamp(-1., 1.) * f32::from(bounds.size.height) / 2.;
        point(bounds.left() + bounds.size.width * (i as f32 / last), middle - px(height))
    };
    curve.iter().enumerate().map(place).collect()
}

pub fn line(points: &[Point<Pixels>], width: Pixels, color: Hsla, window: &mut Window) {
    let mut path = PathBuilder::stroke(width);
    for (i, at) in points.iter().enumerate() {
        if i == 0 { path.move_to(*at) } else { path.line_to(*at) }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// Fills what lies between the points and the height `base`.
pub fn area(points: &[Point<Pixels>], base: Pixels, color: Hsla, window: &mut Window) {
    let (Some(first), Some(last)) = (points.first(), points.last()) else { return };
    let mut path = PathBuilder::fill();
    path.move_to(point(first.x, base));
    points.iter().for_each(|at| path.line_to(*at));
    path.line_to(point(last.x, base));
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// Small curve, to recognise an equalizer at a glance.
pub fn small_curve(bands: Vec<Band>, color: Hsla) -> Canvas<()> {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, cx| {
            let middle = window.pixel_snap(bounds.center().y);
            window.paint_quad(fill(
                Bounds::new(point(bounds.left(), middle), size(bounds.size.width, px(1.))),
                theme(cx).line,
            ));
            let curve = response(&bands, 72);
            // A gentle curve must not look flat.
            let range = curve.iter().fold(6f32, |a, b| a.max(b.abs())) * 1.15;
            let points = points(bounds, &curve, range);
            area(&points, bounds.center().y, color.opacity(0.16), window);
            line(&points, px(2.), color, window);
        },
    )
}

/// A few words in a drawing.
pub fn words(
    text: &'static str,
    at: Point<Pixels>,
    height: Pixels,
    color: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    let run = TextRun {
        len: text.len(),
        font: gpui::font(theme::FONT),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().shape_line(text.into(), height, &[run], None);
    let _ = line.paint(at, height * 1.3, gpui::TextAlign::Left, None, window, cx);
}

/// Outline of the sound of a device, between -84 and -12 dB: what one hears of a voice or of music.
pub fn spectrum(
    bounds: Bounds<Pixels>,
    live: &mut Live,
    (flow, guid, side): (Flow, &str, Side),
    color: Hsla,
    window: &mut Window,
) {
    const BANDS: usize = 150;
    let Some(levels) = live.spectrum(flow, guid, side, BANDS) else { return };
    let height = |db: f32| bounds.bottom() - bounds.size.height * ((db + 84.) / 72.).clamp(0., 0.92);
    let mut top = vec![point(bounds.left(), height(levels[0]))];
    top.extend(levels.iter().enumerate().map(|(i, db)| {
        point(bounds.left() + bounds.size.width * ((i as f32 + 0.5) / BANDS as f32), height(*db))
    }));
    top.push(point(bounds.right(), height(levels[BANDS - 1])));
    area(&top, bounds.bottom(), color.opacity(0.2), window);
    line(&top, px(1.), color.opacity(0.5), window);
}

/// Distance from one column of the ribbon to the next.
const PITCH: Pixels = px(3.);

/// The voice as it goes by, from right to left: what enters the microphone, and over it what
/// leaves it, in the colours of its level.
/// The threshold of the gate is a line on each side.
pub fn voice(guid: String, threshold: Option<f32>) -> Canvas<()> {
    live(move |bounds, live, window, cx| {
        paint_ribbon(bounds, live.ribbon(&guid), window, cx);
        if let Some(threshold) = threshold {
            let away = bounds.size.height * position(threshold) / 2.;
            for y in [bounds.center().y - away, bounds.center().y + away] {
                let line =
                    Bounds::new(point(bounds.left(), window.pixel_snap(y)), size(bounds.size.width, px(1.)));
                window.paint_quad(fill(line, theme(cx).text.opacity(0.35)));
            }
        }
    })
}

fn paint_ribbon(bounds: Bounds<Pixels>, ribbon: &Ribbon, window: &mut Window, cx: &App) {
    let c = theme(cx);
    let middle = bounds.center().y;
    let mut x = bounds.right() - PITCH * ribbon.part;
    for [before, after] in ribbon.columns.iter().rev() {
        x -= PITCH;
        if x < bounds.left() {
            break;
        }
        for (level, color) in [(before, None), (after, Some(()))] {
            let db = gain_to_db(*level);
            let height = (bounds.size.height * position(db)).max(px(1.));
            let bar = Bounds::new(point(x, middle - height / 2.), size(PITCH - px(1.), height));
            let color = color.map_or(c.strong_line, |()| c.level(db));
            window.paint_quad(fill(bar, color).corner_radii(px(1.)));
        }
    }
}
