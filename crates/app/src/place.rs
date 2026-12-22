//! Place of the window on the screens, kept from one time to the next.

use gpui::{App, Bounds, DisplayId, Pixels, Window, WindowBounds, point, px, size};
use rustudio_core::store;
use rustudio_system::user;
use serde_json::{Value, json};
use std::path::PathBuf;

fn file() -> PathBuf {
    user::folder().join("window.json")
}

/// The window is about to close, or an update to close it.
pub fn keep(window: &Window, cx: &App) {
    let Some(screen) = window.display(cx).and_then(|d| d.uuid().ok()) else { return };
    let (bounds, maximized) = match window.window_bounds() {
        WindowBounds::Windowed(bounds) => (bounds, false),
        WindowBounds::Maximized(bounds) | WindowBounds::Fullscreen(bounds) => (bounds, true),
    };
    let place = json!({
        "screen": screen.to_string(),
        "x": f32::from(bounds.origin.x),
        "y": f32::from(bounds.origin.y),
        "width": f32::from(bounds.size.width),
        "height": f32::from(bounds.size.height),
        "maximized": maximized,
        "front": window.is_window_active(),
    });
    let _ = store::replace(&file(), place.to_string().as_bytes());
}

fn read() -> Option<Value> {
    serde_json::from_slice(&std::fs::read(file()).ok()?).ok()
}

/// False when another window was in use by the time this one closed.
pub fn was_in_front() -> bool {
    read().is_none_or(|place| place["front"] != false)
}

/// Where it was, if the same screen is there.
pub fn last(cx: &App) -> Option<(DisplayId, WindowBounds)> {
    let place = read()?;
    let number = |name: &str| place[name].as_f64().map(|n| px(n as f32));
    let bounds = Bounds::new(point(number("x")?, number("y")?), size(number("width")?, number("height")?));
    let is_same = |uuid: String| place["screen"] == uuid;
    let screen = cx.displays().into_iter().find(|d| d.uuid().is_ok_and(|id| is_same(id.to_string())))?;
    let bounds = within(bounds, screen.visible_bounds());
    let maximized = place["maximized"] == true;
    Some((
        screen.id(),
        if maximized { WindowBounds::Maximized(bounds) } else { WindowBounds::Windowed(bounds) },
    ))
}

/// Brings a window back inside a screen, whose size may have changed.
fn within(window: Bounds<Pixels>, screen: Bounds<Pixels>) -> Bounds<Pixels> {
    let size = window.size.min(&screen.size);
    let x = window.origin.x.min(screen.right() - size.width).max(screen.left());
    let y = window.origin.y.min(screen.bottom() - size.height).max(screen.top());
    Bounds::new(point(x, y), size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_stays_inside_its_screen() {
        let bounds = |x: f32, y: f32, w: f32, h: f32| Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
        let screen = bounds(-1280., 0., 1280., 680.);
        assert_eq!(within(bounds(-1200., 20., 960., 600.), screen), bounds(-1200., 20., 960., 600.));
        assert_eq!(within(bounds(-300., 300., 960., 600.), screen), bounds(-960., 80., 960., 600.));
        assert_eq!(within(bounds(4000., -90., 1900., 1000.), screen), bounds(-1280., 0., 1280., 680.));
    }
}
