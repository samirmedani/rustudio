//! The equalizer: a curve that one takes by its points, over the sound that goes by.

use super::dial::{Range, dial};
use super::graph::{area, line, points, response};
use super::menu::{Item, Menu, select};
use super::{Icon, button, column, graph, hint, icon_button, row};
use crate::live::{Live, Side, live};
use crate::theme::theme;
use gpui::{
    App, Bounds, BoxShadow, Context, CursorStyle, HitboxBehavior, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, ScrollDelta, ScrollEvent, Styled, Window, canvas,
    div, fill, point, prelude::*, px, quad, size,
};
use rustudio_core::{t, text};
use rustudio_dsp::analysis::{log_frequency, log_position};
use rustudio_dsp::{Band, Flow, Shape};
use std::rc::Rc;

/// Height of the graph above and below zero, in decibels.
const RANGE: f32 = 15.;
/// How close the mouse has to be to take a point.
const REACH: Pixels = px(15.);

const GAIN: Range = Range::new(-RANGE, RANGE, 0.5);
const HERTZ: Range = Range::log(20., 20_000.);
const WIDTH: Range = Range::log(0.3, 10.);

/// What the equalizer of a device looks like now.
pub struct Shown {
    pub bands: Vec<Band>,
    /// Correction of the headphones, drawn apart.
    pub correction: Vec<Band>,
    pub on: bool,
}

type Read = Rc<dyn Fn(&App) -> Shown>;
type Write = Rc<dyn Fn(Vec<Band>, &mut App)>;

pub struct Equalizer {
    flow: Flow,
    guid: String,
    /// Bands that can be added. None: they are there for good, with their shapes.
    free: Option<usize>,
    read: Read,
    write: Write,
    chosen: Option<usize>,
    /// Point under the mouse.
    near: Option<usize>,
    /// Point being moved, and what lies between it and the mouse.
    held: Option<(usize, Point<Pixels>)>,
}

impl Equalizer {
    pub fn new(
        flow: Flow,
        guid: &str,
        free: Option<usize>,
        read: impl Fn(&App) -> Shown + 'static,
        write: impl Fn(Vec<Band>, &mut App) + 'static,
    ) -> Self {
        Self {
            flow,
            guid: guid.to_owned(),
            free,
            read: Rc::new(read),
            write: Rc::new(write),
            chosen: None,
            near: None,
            held: None,
        }
    }

    fn set(&self, i: usize, band: Band, cx: &mut Context<Self>) {
        let mut bands = (self.read)(cx).bands;
        if let Some(place) = bands.get_mut(i) {
            *place = band.sanitized();
            (self.write)(bands, cx);
        }
    }

    fn add(&mut self, hz: f32, gain: f32, cx: &mut Context<Self>) {
        let mut bands = (self.read)(cx).bands;
        if self.free.is_some_and(|most| bands.len() < most) {
            bands.push(Band::new(Shape::Bell, hz, gain, 1.));
            self.chosen = Some(bands.len() - 1);
            (self.write)(bands, cx);
            cx.notify();
        }
    }

    fn remove(&mut self, i: usize, cx: &mut Context<Self>) {
        let mut bands = (self.read)(cx).bands;
        if self.free.is_some() && i < bands.len() {
            bands.remove(i);
            self.chosen = None;
            (self.write)(bands, cx);
            cx.notify();
        }
    }
}

fn to_screen(band: &Band, bounds: Bounds<Pixels>) -> Point<Pixels> {
    let gain = if band.shape.has_gain() { band.db.clamp(-RANGE, RANGE) } else { 0. };
    point(
        bounds.left() + bounds.size.width * log_position(band.hz).clamp(0., 1.),
        bounds.center().y - bounds.size.height / 2. * (gain / RANGE),
    )
}

fn from_screen(at: Point<Pixels>, bounds: Bounds<Pixels>) -> (f32, f32) {
    let x = ((at.x - bounds.left()) / bounds.size.width).clamp(0., 1.);
    let y = ((bounds.center().y - at.y) / (bounds.size.height / 2.)).clamp(-1., 1.);
    // Half decibels, and a zero that holds.
    let gain = (y * RANGE * 2.).round() / 2.;
    (log_frequency(x), if gain.abs() < 0.6 { 0. } else { gain })
}

/// Closest point to the mouse, if it is close enough.
fn nearest(bands: &[Band], at: Point<Pixels>, bounds: Bounds<Pixels>) -> Option<usize> {
    let distance = |band: &Band| {
        let away = to_screen(band, bounds) - at;
        f32::from(away.x).hypot(f32::from(away.y))
    };
    let far = bands.iter().enumerate().map(|(i, b)| (i, distance(b)));
    far.filter(|(_, d)| *d < f32::from(REACH)).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
}

const SHAPES: [(Shape, &str); 6] = [
    (Shape::Bell, text!("Bell")),
    (Shape::LowShelf, text!("Low shelf")),
    (Shape::HighShelf, text!("High shelf")),
    (Shape::LowCut, text!("Low cut")),
    (Shape::HighCut, text!("High cut")),
    (Shape::Notch, text!("Notch")),
];

impl Render for Equalizer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = (self.read)(cx);
        self.chosen = self.chosen.filter(|i| *i < shown.bands.len());
        column().size_full().child(self.graph(&shown, cx)).child(self.details(&shown, cx))
    }
}

impl Equalizer {
    fn graph(&self, shown: &Shown, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme(cx);
        let this = cx.entity();
        let bands = shown.bands.clone();
        let hands = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, cx| {
                let held = this.read(cx).held.is_some();
                if held || this.read(cx).near.is_some() {
                    let style = if held { CursorStyle::ClosedHand } else { CursorStyle::OpenHand };
                    window.set_cursor_style(style, &hitbox);
                }
                window.on_mouse_event({
                    let (this, bands, hitbox) = (this.clone(), bands.clone(), hitbox.clone());
                    move |event: &MouseDownEvent, phase, window, cx| {
                        if !phase.bubble() || event.button != MouseButton::Left || !hitbox.is_hovered(window)
                        {
                            return;
                        }
                        let near = nearest(&bands, event.position, bounds);
                        this.update(cx, |eq, cx| match near {
                            // Back to zero, or a new point.
                            Some(i) if event.click_count == 2 => {
                                eq.set(i, Band { db: 0., ..bands[i] }, cx);
                            }
                            Some(i) => {
                                eq.held = Some((i, to_screen(&bands[i], bounds) - event.position));
                                eq.chosen = Some(i);
                                window.capture_pointer(hitbox.id);
                                cx.notify();
                            }
                            None if event.click_count == 2 => {
                                let (hz, gain) = from_screen(event.position, bounds);
                                eq.add(hz, gain, cx);
                            }
                            None => {}
                        });
                    }
                });
                window.on_mouse_event({
                    let (this, bands, hitbox) = (this.clone(), bands.clone(), hitbox.clone());
                    move |event: &MouseMoveEvent, phase, window, cx| {
                        if !phase.bubble() {
                            return;
                        }
                        this.update(cx, |eq, cx| {
                            if let Some((i, away)) = eq.held
                                && let Some(band) = bands.get(i)
                            {
                                let (hz, gain) = from_screen(event.position + away, bounds);
                                let gain = if band.shape.has_gain() { gain } else { band.db };
                                if (hz, gain) != (band.hz, band.db) {
                                    eq.set(i, Band { hz, db: gain, ..*band }, cx);
                                }
                                return;
                            }
                            let near =
                                hitbox.is_hovered(window).then(|| nearest(&bands, event.position, bounds));
                            if near.flatten() != eq.near {
                                eq.near = near.flatten();
                                cx.notify();
                            }
                        });
                    }
                });
                window.on_mouse_event({
                    let this = this.clone();
                    move |event: &MouseUpEvent, phase, _, cx| {
                        if phase.bubble() && event.button == MouseButton::Left {
                            this.update(cx, |eq, cx| {
                                if eq.held.take().is_some() {
                                    cx.notify();
                                }
                            });
                        }
                    }
                });
                window.on_mouse_event({
                    let bands = bands.clone();
                    move |event: &ScrollEvent, phase, window, cx| {
                        if !phase.bubble() || !hitbox.should_handle_scroll(window) {
                            return;
                        }
                        let turns = match event.delta {
                            ScrollDelta::Lines(delta) => delta.y,
                            ScrollDelta::Pixels(delta) => delta.y / px(40.),
                        };
                        if let Some(i) = nearest(&bands, event.position, bounds) {
                            let q = bands[i].q * 1.12f32.powf(turns.clamp(-3., 3.));
                            let q = q.clamp(WIDTH.value(0.), WIDTH.value(1.));
                            this.update(cx, |eq, cx| {
                                eq.chosen = Some(i);
                                eq.set(i, Band { q, ..bands[i] }, cx);
                            });
                            cx.stop_propagation();
                        }
                    }
                });
            },
        );
        let curve = Curve {
            flow: self.flow,
            guid: self.guid.clone(),
            total: response(&shown.bands, 240),
            correction: Some(&shown.correction).filter(|c| !c.is_empty()).map(|c| response(c, 160)),
            chosen: self.chosen.map(|i| response(&shown.bands[i..=i], 160)),
            bands: shown.bands.clone(),
            marked: self.chosen,
            near: self.near,
            on: shown.on,
        };
        div()
            .relative()
            .flex_1()
            .min_h(px(110.))
            .bg(c.well)
            .child(
                canvas(|_, _, _| {}, |bounds, (), window, cx| paint_grid(bounds, window, cx))
                    .absolute()
                    .size_full(),
            )
            .child(scale(cx))
            .child(
                live(move |bounds, live, window, cx| curve.paint(bounds, live, window, cx))
                    .absolute()
                    .size_full(),
            )
            .child(hands.absolute().size_full())
    }

    /// The points one by one, and the settings of the chosen one.
    fn details(&self, shown: &Shown, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme(cx);
        let chips = shown.bands.iter().enumerate().map(|(i, band)| {
            let on = self.chosen == Some(i);
            button(("band", i), text::hertz(band.hz))
                .quiet()
                .lit(on.then_some(c.text))
                .h(px(28.))
                .px(px(8.))
                .on_click(cx.listener(move |eq, _, _, cx| {
                    eq.chosen = if on { None } else { Some(i) };
                    cx.notify();
                }))
        });
        let more = self.free.filter(|most| shown.bands.len() < *most).map(|_| {
            icon_button("add band", Icon::ADD, t("Add a point"))
                .size(px(28.))
                .on_click(cx.listener(|eq, _, _, cx| eq.add(1_000., 3., cx)))
        });
        row()
            .flex_none()
            .h(px(92.))
            .px(px(14.))
            .gap(px(18.))
            .border_t_1()
            .border_color(c.line)
            .child(row().flex_1().min_w_0().flex_wrap().gap(px(2.)).children(chips).children(more))
            .child(match self.chosen {
                Some(i) => self.settings(i, shown, cx).into_any_element(),
                None => hint(cx)
                    .w(px(250.))
                    .child(if self.free.is_some() {
                        t("Drag a point to shape the sound. The wheel changes its width, a double click adds one.")
                    } else {
                        t("Drag a point to shape your voice. The wheel changes its width.")
                    })
                    .into_any_element(),
            })
    }

    fn settings(&self, i: usize, shown: &Shown, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme(cx);
        let band = shown.bands[i];
        let color = shown.on.then_some(c.text);
        let set = |change: fn(&mut Band, f32)| {
            let this = cx.entity();
            move |value: f32, cx: &mut App| {
                this.update(cx, |eq, cx| {
                    let mut band = band;
                    change(&mut band, value);
                    eq.set(i, band, cx);
                });
            }
        };
        let name = SHAPES.iter().find(|(shape, _)| *shape == band.shape).map_or("", |(_, name)| t(name));
        let this = cx.entity();
        row()
            .flex_none()
            .gap(px(18.))
            .when(self.free.is_some(), |el| {
                el.child(column().w(px(132.)).gap(px(6.)).child(hint(cx).child(t("Shape"))).child(select(
                    "shape",
                    t("Shape"),
                    name,
                    move |_, _| {
                        let this = this.clone();
                        Menu::new().items(SHAPES.iter().map(move |(shape, name)| {
                            let this = this.clone();
                            Item::new(t(name), move |_, cx| {
                                this.update(cx, |eq, cx| eq.set(i, Band { shape: *shape, ..band }, cx));
                            })
                            .chosen(*shape == band.shape)
                        }))
                    },
                )))
            })
            .child(
                dial(("hz", i), t("Frequency"), HERTZ, band.hz, text::hertz)
                    .size(px(42.))
                    .color(color)
                    .on_change(set(|b, v| b.hz = v)),
            )
            .child(
                dial(("gain", i), t("Gain"), GAIN, band.db, text::gain)
                    .size(px(42.))
                    .usual(0.)
                    .color(color.filter(|_| band.shape.has_gain()))
                    .on_change(set(|b, v| b.db = v)),
            )
            .child(
                dial(("width", i), t("Sharpness"), WIDTH, band.q, |q| text::number(q, 2))
                    .size(px(42.))
                    .usual(1.)
                    .color(color)
                    .hint(t("Low, it touches everything around. High, almost nothing else."))
                    .on_change(set(|b, v| b.q = v)),
            )
            .when(self.free.is_some(), |el| {
                el.child(
                    icon_button("remove band", Icon::DELETE, t("Remove this point"))
                        .on_click(cx.listener(move |eq, _, _, cx| eq.remove(i, cx))),
                )
            })
    }
}

/// Frequencies with a line, and those with a name.
const LINES: [(f32, &str); 28] = [
    (30., ""),
    (40., ""),
    (50., "50"),
    (60., ""),
    (70., ""),
    (80., ""),
    (90., ""),
    (100., "100"),
    (200., "200"),
    (300., ""),
    (400., ""),
    (500., "500"),
    (600., ""),
    (700., ""),
    (800., ""),
    (900., ""),
    (1_000., "1k"),
    (2_000., "2k"),
    (3_000., ""),
    (4_000., ""),
    (5_000., "5k"),
    (6_000., ""),
    (7_000., ""),
    (8_000., ""),
    (9_000., ""),
    (10_000., "10k"),
    (20_000., ""),
    (20., ""),
];

fn paint_grid(bounds: Bounds<Pixels>, window: &mut Window, cx: &App) {
    let c = theme(cx);
    for (hz, name) in LINES {
        let x = window.pixel_snap(bounds.left() + bounds.size.width * log_position(hz));
        let strength = if name.is_empty() { 0.45 } else { 1. };
        let line = Bounds::new(point(x, bounds.top()), size(px(1.), bounds.size.height));
        window.paint_quad(fill(line, c.line.opacity(strength)));
    }
    for db in [-10., -5., 0., 5., 10.] {
        let y = window.pixel_snap(bounds.center().y - bounds.size.height / 2. * (db / RANGE));
        let line = Bounds::new(point(bounds.left(), y), size(bounds.size.width, px(1.)));
        window.paint_quad(fill(line, if db == 0. { c.strong_line } else { c.line.opacity(0.7) }));
    }
}

/// Names of the lines.
fn scale(cx: &App) -> impl IntoElement + use<> {
    let c = theme(cx);
    let small = || div().absolute().text_size(px(11.)).text_color(c.faint);
    div()
        .absolute()
        .size_full()
        .children(LINES.iter().filter(|(_, name)| !name.is_empty()).map(|(hz, name)| {
            small().bottom(px(3.)).left(gpui::relative(log_position(*hz))).ml(px(4.)).child(*name)
        }))
        .children([(10., "+10"), (5., "+5"), (-5., "\u{2212}5"), (-10., "\u{2212}10")].map(|(db, name)| {
            small().left(px(6.)).top(gpui::relative(0.5 - db / RANGE / 2.)).mt(px(-14.)).child(name)
        }))
}

/// Everything over the grid.
struct Curve {
    flow: Flow,
    guid: String,
    total: Vec<f32>,
    correction: Option<Vec<f32>>,
    chosen: Option<Vec<f32>>,
    bands: Vec<Band>,
    marked: Option<usize>,
    near: Option<usize>,
    on: bool,
}

impl Curve {
    fn paint(&self, bounds: Bounds<Pixels>, live: &mut Live, window: &mut Window, cx: &App) {
        let c = theme(cx);
        let ink = if self.on { c.text } else { c.faint };
        let steel = c.ink(rustudio_core::look::STEEL);
        graph::spectrum(bounds, live, (self.flow, &self.guid, Side::After), steel, window);
        let middle = bounds.center().y;
        if let Some(chosen) = &self.chosen {
            area(&points(bounds, chosen, RANGE), middle, ink.opacity(0.13), window);
        }
        if let Some(correction) = &self.correction {
            line(&points(bounds, correction, RANGE), px(1.5), c.good().opacity(0.8), window);
        }
        line(&points(bounds, &self.total, RANGE), px(2.5), ink, window);
        for (i, band) in self.bands.iter().enumerate() {
            let at = to_screen(band, bounds);
            let (marked, near) = (self.marked == Some(i), self.near == Some(i));
            let radius = if marked || near { px(8.) } else { px(6.5) };
            let disc = Bounds::centered_at(at, size(radius * 2., radius * 2.));
            let shadow = BoxShadow::new(px(0.), px(1.), c.shadow).blur_radius(px(4.));
            window.paint_drop_shadows(disc, radius.into(), &[shadow]);
            let (body, edge) = if marked { (ink, ink) } else { (c.raised, ink) };
            window.paint_quad(quad(disc, radius, body, px(2.), edge, Default::default()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds() -> Bounds<Pixels> {
        Bounds::new(point(px(100.), px(50.)), size(px(600.), px(300.)))
    }

    #[test]
    fn a_point_is_where_its_band_says() {
        let band = Band::new(Shape::Bell, 632.5, 7.5, 1.);
        let at = to_screen(&band, bounds());
        assert!((f32::from(at.x) - 400.).abs() < 0.1 && at.y == px(125.));
        let (hz, gain) = from_screen(at, bounds());
        assert!((hz - 632.5).abs() < 1. && gain == 7.5);
        // Zero holds a little.
        assert_eq!(from_screen(point(px(400.), px(195.)), bounds()).1, 0.);
    }

    #[test]
    fn the_closest_point_is_taken() {
        let bands = [Band::new(Shape::Bell, 200., 0., 1.), Band::new(Shape::Bell, 230., 0., 1.)];
        let at = to_screen(&bands[1], bounds());
        assert_eq!(nearest(&bands, at + point(px(3.), px(0.)), bounds()), Some(1));
        assert_eq!(nearest(&bands, at + point(px(0.), px(60.)), bounds()), None);
    }
}
