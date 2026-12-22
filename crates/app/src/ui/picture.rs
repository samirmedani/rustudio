//! Icons and names of the programs, as Windows shows them, and the mark of Rustudio.

use crate::studio;
use gpui::{App, Bounds, Canvas, Global, Hsla, RenderImage, SharedString, canvas, fill, point, size};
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

/// The mark: an R made of the segments of a level meter.
pub fn logo(ink: Hsla) -> Canvas<()> {
    lit(ink, 1.)
}

/// The mark, lit from the bottom up to a level that goes from 0 to 1.
pub fn lit(ink: Hsla, level: f32) -> Canvas<()> {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            // The drawing starts at the corner of its place, and is as high as it.
            let unit = bounds.size.height / mark::HEIGHT;
            for (i, segments) in mark::ROWS.iter().enumerate() {
                let below = (mark::ROWS.len() - 1 - i) as f32;
                let light = (level * mark::ROWS.len() as f32 - below).clamp(0., 1.);
                let top = bounds.top() + unit * (i as f32 * mark::STEP);
                for [left, right] in *segments {
                    let place = Bounds::new(
                        point(bounds.left() + unit * (left - mark::LEFT), top),
                        size(unit * (right - left), unit * mark::THICKNESS),
                    );
                    let color = ink.opacity(0.2 + 0.8 * light);
                    window.paint_quad(fill(place, color).corner_radii(unit * mark::RADIUS));
                }
            }
        },
    )
}

/// Level of the mark while one waits: up and down again, like a sound that comes and goes. `x` goes
/// from 0 to 1.
pub fn wave(x: f32) -> f32 {
    0.5 + 0.5 * (x * std::f32::consts::TAU).cos()
}
