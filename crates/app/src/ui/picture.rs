//! Icons and names of the programs, as Windows shows them, and the mark of Rustudio.

use crate::studio;
use gpui::{
    App, Bounds, Canvas, Global, Hsla, LineCap, PathBuilder, PathStyle, Pixels, RenderImage, SharedString,
    StrokeOptions, Window, canvas, fill, point, px, size,
};
use rustudio_audio::com::Com;
use rustudio_core::apps;
use rustudio_core::look::mark;
use rustudio_system::process;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Larger than what is shown, for screens with small pixels.
const SIDE: u32 = 48;

/// What the file of a program says of it.
#[derive(Clone)]
struct Program {
    icon: Option<Arc<RenderImage>>,
    name: SharedString,
}

#[derive(Default)]
struct Programs(HashMap<String, Program>);

impl Global for Programs {}

/// Icon of a program, once it has been read from its file.
pub fn program(path: &str, cx: &mut App) -> Option<Arc<RenderImage>> {
    known(path, cx).icon
}

/// Name of a program: the one of its file, then the one it gives itself.
pub fn name(path: &str, cx: &mut App) -> SharedString {
    known(path, cx).name
}

fn known(path: &str, cx: &mut App) -> Program {
    let known = &mut cx.default_global::<Programs>().0;
    if let Some(program) = known.get(path) {
        return program.clone();
    }
    let program = Program { icon: None, name: apps::title(path, None).into() };
    known.insert(path.to_owned(), program.clone());
    if path.is_empty() {
        return program;
    }
    let path = path.to_owned();
    let reading = cx.background_executor().spawn({
        let path = path.clone();
        async move {
            let file = present(Path::new(&path))?;
            let name = apps::title(&path, process::description(&file).as_deref());
            Some(Program { icon: read(&file).map(Arc::new), name: name.into() })
        }
    });
    cx.spawn(async move |cx| {
        if let Some(program) = reading.await {
            cx.update(|cx| {
                cx.default_global::<Programs>().0.insert(path, program);
                studio::entity(cx).update(cx, |_, cx| cx.notify());
            });
        }
    })
    .detach();
    program
}

/// File of a program today. Those that update themselves change folder each time, as in
/// `Discord\app-1.0.9\Discord.exe`.
fn present(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_owned());
    }
    let (file, above) = (path.file_name()?, path.parent()?.parent()?);
    std::fs::read_dir(above).ok()?.flatten().map(|e| e.path().join(file)).find(|p| p.is_file())
}

fn read(path: &Path) -> Option<RenderImage> {
    let _com = Com::new();
    let icon = rustudio_system::shell::icon(path, SIDE)?;
    let mut pixels = icon.pixels;
    // Windows multiplies the colours by their opacity, the window does it again.
    for [b, g, r, a] in pixels.as_chunks_mut::<4>().0 {
        if (1..255).contains(a) {
            for color in [b, g, r] {
                *color = (u32::from(*color) * 255 / u32::from(*a)).min(255) as u8;
            }
        }
    }
    let image = image::RgbaImage::from_raw(icon.size, icon.size, pixels)?;
    Some(RenderImage::new(vec![image::Frame::new(image)]))
}

/// The mark: the stem of the R is a fader, its bowl a knob, its leg the pointer of the knob.
pub fn logo(ink: Hsla, ground: Hsla) -> Canvas<()> {
    turned(ink, ground, 0.)
}

/// Where the pointer of the mark stands when the knob is at its lowest, in radians. At rest, it is at
/// its highest.
pub const LOWEST: f32 = -5.356;

/// The mark with its pointer elsewhere, from `LOWEST` to 0.
pub fn turned(ink: Hsla, ground: Hsla, angle: f32) -> Canvas<()> {
    canvas(|_, _, _| {}, move |bounds, (), window, _| paint_logo(bounds, ink, ground, angle, false, window))
}

/// The same with the scale of the knob, lit as far as the pointer goes.
pub fn scaled(ink: Hsla, ground: Hsla, angle: f32) -> Canvas<()> {
    canvas(|_, _, _| {}, move |bounds, (), window, _| paint_logo(bounds, ink, ground, angle, true, window))
}

/// Place of the pointer while one waits: down and up again, like the needles of a car that starts.
/// `x` goes from 0 to 1.
pub fn sweep(x: f32) -> f32 {
    LOWEST * (0.5 - 0.5 * (x * std::f32::consts::TAU).cos())
}

fn paint_logo(bounds: Bounds<Pixels>, ink: Hsla, ground: Hsla, angle: f32, scale: bool, window: &mut Window) {
    // Drawn on a square of 64, of which it fills the middle.
    let unit = bounds.size.height / px(46.);
    let at =
        |[x, y]: [f32; 2]| point(bounds.left() + px((x - 12.) * unit), bounds.top() + px((y - 9.) * unit));
    let line = |(from, to, width): ([f32; 2], [f32; 2], f32), color: Hsla, window: &mut Window| {
        let mut path = PathBuilder::default();
        path.style = PathStyle::Stroke(StrokeOptions {
            line_width: width * unit,
            line_cap: LineCap::Round,
            ..StrokeOptions::default()
        });
        path.move_to(at(from));
        path.line_to(at(to));
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    };
    let (center, radius) = mark::KNOB;
    let turn = |([x, y], width): ([f32; 2], f32)| {
        let (sin, cos) = angle.sin_cos();
        let (x, y) = (x - center[0], y - center[1]);
        (center, [center[0] + x * cos - y * sin, center[1] + x * sin + y * cos], width)
    };
    if scale {
        let [x, y] = mark::LEG.1;
        let pointer = (y - center[1]).atan2(x - center[0]) + angle;
        // Where neither the stem nor the leg stands.
        for i in 0..7 {
            let place = (-112. + 24. * i as f32).to_radians();
            let (sin, cos) = place.sin_cos();
            let end = |r: f32| [center[0] + r * cos, center[1] + r * sin];
            let lit = ((pointer - place) * 6.).clamp(0., 1.);
            line((end(radius + 4.1), end(radius + 7.1), 2.2), ink.opacity(0.22 + 0.7 * lit), window);
        }
    }
    line(mark::STEM, ink, window);
    line(turn((mark::LEG.1, mark::LEG.2)), ink, window);
    let side = px(radius * 2. * unit);
    let knob = Bounds::centered_at(at(center), size(side, side));
    window.paint_quad(fill(knob, ink).corner_radii(side / 2.));
    line(turn((mark::SLOT.1, mark::SLOT.2)), ground, window);
}
