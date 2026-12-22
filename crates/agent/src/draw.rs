//! Small pictures drawn by hand: the icon near the clock and the message on screen. A shape is a
//! function that gives the distance to its edge, negative inside: edges are smooth at any size.

use rustudio_core::look::{self, mark};
use windows::Win32::Foundation::{RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};
use windows::core::{HSTRING, Owned, Result};

pub type Point = [f32; 2];

/// Picture whose colours are already multiplied by their opacity.
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pixels: Vec<[f32; 4]>,
}

fn rgb(color: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| (color >> shift & 255) as f32 / 255.)
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Self {
        Self { width, height, pixels: vec![[0.; 4]; width * height] }
    }

    fn each(&mut self, mut paint: impl FnMut(&mut [f32; 4], Point)) {
        let width = self.width;
        for (i, pixel) in self.pixels.iter_mut().enumerate() {
            paint(pixel, [(i % width) as f32 + 0.5, (i / width) as f32 + 0.5]);
        }
    }

    pub fn fill(&mut self, color: u32, alpha: f32, distance: impl Fn(Point) -> f32) {
        self.shade(color, |at| (0.5 - distance(at)).clamp(0., 1.) * alpha);
    }

    /// Paints with an opacity given for each pixel.
    pub fn shade(&mut self, color: u32, alpha: impl Fn(Point) -> f32) {
        let [r, g, b] = rgb(color);
        self.each(|pixel, at| {
            let a = alpha(at);
            for (x, new) in pixel.iter_mut().zip([r * a, g * a, b * a, a]) {
                *x = *x * (1. - a) + new;
            }
        });
    }

    pub fn cut(&mut self, distance: impl Fn(Point) -> f32) {
        self.each(|pixel, at| {
            let keep = (0.5 + distance(at)).clamp(0., 1.);
            *pixel = pixel.map(|x| x * keep);
        });
    }

    /// Writes a text whose top left corner is at `at`.
    pub fn text(&mut self, text: &Text, color: u32, at: Point) {
        let (left, top) = (at[0].round() as i32, at[1].round() as i32);
        self.shade(color, |p| {
            let (x, y) = (p[0] as i32 - left, p[1] as i32 - top);
            let inside = (0..text.width).contains(&x) && (0..text.height).contains(&y);
            if inside { f32::from(text.coverage[(y * text.width + x) as usize]) / 255. } else { 0. }
        });
    }

    /// The same picture for Windows.
    pub fn bitmap(&self) -> Result<Owned<HBITMAP>> {
        let (bitmap, data) = bitmap(self.width as i32, self.height as i32)?;
        for (out, pixel) in data.iter_mut().zip(&self.pixels) {
            let [r, g, b, a] = pixel.map(|x| (x * 255.).round() as u8);
            *out = [b, g, r, a];
        }
        Ok(bitmap)
    }
}

/// New picture of Windows and its pixels, which live as long as it does.
fn bitmap<'a>(width: i32, height: i32) -> Result<(Owned<HBITMAP>, &'a mut [[u8; 4]])> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // From top to bottom.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        let mut data = std::ptr::null_mut();
        let bitmap = Owned::new(CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut data, None, 0)?);
        Ok((bitmap, std::slice::from_raw_parts_mut(data.cast(), (width * height) as usize)))
    }
}

pub fn disc(center: Point, radius: f32) -> impl Fn(Point) -> f32 {
    move |p| (p[0] - center[0]).hypot(p[1] - center[1]) - radius
}

/// Line with round ends.
pub fn line(a: Point, b: Point, width: f32) -> impl Fn(Point) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = (dx * dx + dy * dy).max(1e-6);
    move |p| {
        let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length).clamp(0., 1.);
        (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy) - width / 2.
    }
}

/// Part of a ring, clockwise between two angles in degrees. Zero is on the right.
pub fn arc(center: Point, radius: f32, width: f32, from: f32, to: f32) -> impl Fn(Point) -> f32 {
    let end = |angle: f32| {
        let (sin, cos) = angle.to_radians().sin_cos();
        [center[0] + radius * cos, center[1] + radius * sin]
    };
    let (start, stop) = (disc(end(from), width / 2.), disc(end(to), width / 2.));
    move |p| {
        let (x, y) = (p[0] - center[0], p[1] - center[1]);
        let angle = (y.atan2(x).to_degrees() - from).rem_euclid(360.);
        let ends = start(p).min(stop(p));
        if angle <= to - from { ((x.hypot(y) - radius).abs() - width / 2.).min(ends) } else { ends }
    }
}

pub fn rounded(corner: Point, size: Point, radius: f32) -> impl Fn(Point) -> f32 {
    let half = [size[0] / 2., size[1] / 2.];
    let middle = [corner[0] + half[0], corner[1] + half[1]];
    move |p| {
        let q = [0, 1].map(|i| (p[i] - middle[i]).abs() - half[i] + radius);
        q[0].max(0.).hypot(q[1].max(0.)) + q[0].max(q[1]).min(0.) - radius
    }
}

/// A line of text ready to be painted in any colour.
pub struct Text {
    pub width: i32,
    pub height: i32,
    coverage: Vec<u8>,
}

impl Text {
    /// `size` is the height of the letters in pixels, `weight` goes from 400 to 700.
    pub fn new(text: &str, size: i32, weight: i32) -> Result<Self> {
        let mut letters: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let screen = CreateCompatibleDC(None);
            let screen = Context(screen);
            // The first name only exists on Windows 11. Windows falls back on a close one.
            let font = Owned::new(CreateFontW(
                -size,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_TT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                &HSTRING::from("Segoe UI Variable Text"),
            ));
            let old_font = SelectObject(screen.0, (*font).into());
            let mut measured = SIZE::default();
            let _ = GetTextExtentPoint32W(screen.0, &letters, &mut measured);
            let (width, height) = (measured.cx.max(1) + 2, measured.cy.max(1));
            let (picture, data) = bitmap(width, height)?;
            let old = SelectObject(screen.0, (*picture).into());
            SetBkMode(screen.0, TRANSPARENT);
            SetTextColor(screen.0, windows::Win32::Foundation::COLORREF(0xff_ffff));
            let mut place = RECT { left: 0, top: 0, right: width, bottom: height };
            DrawTextW(screen.0, &mut letters, &mut place, DT_SINGLELINE | DT_NOPREFIX | DT_LEFT | DT_TOP);
            let _ = GdiFlush();
            let coverage = data.iter().map(|p| p[1]).collect();
            SelectObject(screen.0, old);
            SelectObject(screen.0, old_font);
            Ok(Self { width, height, coverage })
        }
    }
}

/// Drawing surface in memory, deleted at the end.
pub struct Context(pub HDC);

impl Drop for Context {
    fn drop(&mut self) {
        let _ = unsafe { DeleteDC(self.0) };
    }
}

/// The mark of Rustudio, near the clock: in the colour of the taskbar, with a dot of rust while the
/// microphone is closed.
pub fn tray(size: i32, dark: bool, muted: bool) -> Result<Owned<HICON>> {
    let side = size as f32;
    let mut canvas = Canvas::new(size as usize, size as usize);
    let color = if dark { 0xffffff } else { 0x1b1917 };
    // On whole pixels: at this size, a segment between two of them would only be a stain.
    let gap = (side * 0.05).round().max(1.);
    let thickness = ((side - 4. * gap) / 5.).floor().max(1.);
    let height = 5. * thickness + 4. * gap;
    let scale = height / mark::HEIGHT;
    let (left, top) = (((side - mark::WIDTH * scale) / 2.).round(), ((side - height) / 2.).floor());
    for (i, segments) in mark::ROWS.iter().enumerate() {
        let y = top + i as f32 * (thickness + gap);
        for [from, to] in *segments {
            let [from, to] = [from, to].map(|x| left + ((x - mark::LEFT) * scale).round());
            canvas.fill(color, 1., rounded([from, y], [to - from, thickness], mark::RADIUS * scale * 0.5));
        }
    }
    if muted {
        let dot = [side * 0.79, side * 0.21];
        canvas.cut(disc(dot, side * 0.29));
        canvas.fill(look::RUST, 1., disc(dot, side * 0.21));
    }
    unsafe {
        let picture = canvas.bitmap()?;
        let mask = Owned::new(CreateBitmap(size, size, 1, 1, None));
        let info = ICONINFO { fIcon: true.into(), hbmMask: *mask, hbmColor: *picture, ..Default::default() };
        CreateIconIndirect(&info).map(|icon| Owned::new(icon))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_have_smooth_edges_and_the_right_size() {
        let mut canvas = Canvas::new(40, 40);
        canvas.fill(0xffffff, 1., disc([20., 20.], 10.));
        let area: f32 = canvas.pixels.iter().map(|p| p[3]).sum();
        assert!((area - std::f32::consts::PI * 100.).abs() < 2., "{area}");
        canvas.cut(rounded([0., 0.], [40., 20.], 0.));
        let half: f32 = canvas.pixels.iter().map(|p| p[3]).sum();
        assert!((half - area / 2.).abs() < 1., "{half}");
    }

    #[test]
    fn an_arc_only_covers_its_angle() {
        let quarter = arc([0., 0.], 10., 2., 0., 90.);
        assert!(quarter([7., 7.]) < 0. && quarter([10., 0.5]) < 0.);
        assert!(quarter([-10., 0.]) > 0. && quarter([0., -10.]) > 0. && quarter([0., 0.]) > 0.);
    }

    #[test]
    fn a_text_is_written() {
        let text = Text::new("Écoute 45 %", 28, 600).unwrap();
        assert!(text.width > 60 && text.height > 20, "{} {}", text.width, text.height);
        assert!(text.coverage.iter().filter(|c| **c > 200).count() > 100);
        assert!(tray(16, true, true).is_ok());
    }
}
