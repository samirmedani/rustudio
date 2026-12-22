//! Short message on screen when a shortcut changes something. It never takes the focus nor the
//! mouse, and disappears by itself.

use crate::draw::{Canvas, Context, Text, arc, disc, line, rounded};
use std::cell::RefCell;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Owned, Result, w};

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub title: String,
    pub detail: String,
    /// Position of the knob, from 0 to 1. Without one, a plain dot.
    pub level: Option<f32>,
    pub color: u32,
    pub dark: bool,
}

/// Sizes at 100 %.
const HEIGHT: f32 = 48.;
const SHADOW: f32 = 20.;
const BOTTOM: f32 = 64.;
const HOLD: u32 = 1_300;
/// Steps of the fades, and time between them.
const FRAME: u32 = 15;
const RISE: i32 = 5;
const FALL: i32 = 12;

const TIMER: usize = 1;

struct State {
    window: HWND,
    picture: Option<(Owned<HBITMAP>, SIZE)>,
    /// From 0 to 255.
    opacity: i32,
    leaving: bool,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn paint(notice: &Notice, scale: f32) -> Result<Canvas> {
    let px = |x: f32| x * scale;
    let size = px(14.).round() as i32;
    let title = Text::new(&notice.title, size, 600)?;
    let detail = Text::new(&notice.detail, size, 400)?;
    let gap = if notice.detail.is_empty() { 0. } else { px(18.) + detail.width as f32 };
    let width = (px(50.) + title.width as f32 + gap + px(20.)).ceil();
    let shadow = px(SHADOW);
    let mut canvas = Canvas::new((width + shadow * 2.) as usize, (px(HEIGHT) + shadow * 2.) as usize);

    let (back, ink, edge) =
        if notice.dark { (0x1d1a17, 0xf4efe7, 0xffffff) } else { (0xfbf9f5, 0x1d1a17, 0x000000) };
    let area = |grow: f32| {
        let corner = [shadow - grow, shadow - grow];
        rounded(corner, [width + grow * 2., px(HEIGHT) + grow * 2.], px(HEIGHT / 2.) + grow)
    };
    let (body, inner) = (area(0.), area(-scale.max(1.)));
    canvas.shade(0, |p| {
        let far = (body([p[0], p[1] - px(5.)]) / shadow + 0.15).clamp(0., 1.);
        0.34 * (1. - far) * (1. - far)
    });
    canvas.cut(&body);
    canvas.fill(back, 0.97, &body);
    canvas.fill(edge, 0.12, |p| body(p).max(-inner(p)));

    let knob = [shadow + px(27.), shadow + px(HEIGHT / 2.)];
    match notice.level {
        Some(level) => {
            let turn = 135. + 270. * level.clamp(0., 1.);
            canvas.fill(ink, 0.16, arc(knob, px(11.), px(3.2), 135., 405.));
            if level > 0.004 {
                canvas.fill(notice.color, 1., arc(knob, px(11.), px(3.2), 135., turn));
            }
            let (sin, cos) = turn.to_radians().sin_cos();
            let along = |r: f32| [knob[0] + px(r) * cos, knob[1] + px(r) * sin];
            canvas.fill(ink, 1., line(along(1.5), along(5.5), px(2.4)));
        }
        None => canvas.fill(notice.color, 1., disc(knob, px(6.))),
    }
    let middle = |text: &Text| shadow + (px(HEIGHT) - text.height as f32) / 2. - scale * 0.5;
    canvas.text(&title, ink, [shadow + px(50.), middle(&title)]);
    if !notice.detail.is_empty() {
        let right = shadow + width - px(20.) - detail.width as f32;
        canvas.text(&detail, ink, [right, middle(&detail)]);
    }
    Ok(canvas)
}

/// Shows a message, or replaces the one on screen. Always from the same thread.
pub fn show(notice: &Notice) {
    if let Err(e) = unsafe { present(notice) } {
        rustudio_system::log!("message on screen: {e}");
    }
}

unsafe fn present(notice: &Notice) -> Result<()> {
    let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    GetMonitorInfoW(monitor, &mut info).ok()?;
    let (mut dpi, mut same) = (96, 96);
    let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
    let scale = dpi as f32 / 96.;
    let canvas = paint(notice, scale)?;
    let size = SIZE { cx: canvas.width as i32, cy: canvas.height as i32 };
    let area = info.rcWork;
    let x = (area.left + area.right - size.cx) / 2;
    let y = area.bottom - size.cy - ((BOTTOM - SHADOW) * scale) as i32;

    let window = match STATE.with_borrow(|s| s.as_ref().map(|s| s.window)) {
        Some(window) => window,
        None => {
            let window = create()?;
            let state = State { window, picture: None, opacity: 0, leaving: false };
            STATE.set(Some(state));
            window
        }
    };
    let picture = canvas.bitmap()?;
    STATE.with_borrow_mut(|state| {
        if let Some(state) = state {
            state.picture = Some((picture, size));
            state.leaving = false;
        }
    });
    let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER;
    SetWindowPos(window, Some(HWND_TOPMOST), x, y, size.cx, size.cy, flags)?;
    step(window);
    Ok(())
}

unsafe fn create() -> Result<HWND> {
    let class =
        WNDCLASSW { lpfnWndProc: Some(message), lpszClassName: w!("RustudioMessage"), ..Default::default() };
    RegisterClassW(&class);
    let style = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOPMOST;
    CreateWindowExW(style, class.lpszClassName, w!("Rustudio"), WS_POPUP, 0, 0, 0, 0, None, None, None, None)
}

/// Next step of a fade, then the time to wait until the one after.
unsafe fn step(window: HWND) {
    let wait = STATE.with_borrow_mut(|state| {
        let state = state.as_mut()?;
        let (picture, size) = state.picture.as_ref()?;
        let change = if state.leaving { -255 / FALL } else { 255 / RISE };
        state.opacity = (state.opacity + change).clamp(0, 255);
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: state.opacity as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        let source = Context(CreateCompatibleDC(None));
        let old = SelectObject(source.0, (**picture).into());
        let _ = UpdateLayeredWindow(
            window,
            None,
            None,
            Some(size),
            Some(source.0),
            Some(&POINT::default()),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        SelectObject(source.0, old);
        match (state.leaving, state.opacity) {
            (false, 255) => {
                state.leaving = true;
                Some(HOLD)
            }
            (true, 0) => {
                state.picture = None;
                None
            }
            _ => Some(FRAME),
        }
    });
    match wait {
        Some(ms) => {
            SetTimer(Some(window), TIMER, ms, None);
        }
        None => {
            let _ = KillTimer(Some(window), TIMER);
            let _ = ShowWindow(window, SW_HIDE);
        }
    }
}

unsafe extern "system" fn message(window: HWND, code: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match code {
        WM_TIMER => {
            step(window);
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        _ => DefWindowProcW(window, code, w, l),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_fits_its_text() {
        let notice = |title: &str| Notice {
            title: title.into(),
            detail: "45 %".into(),
            level: Some(0.45),
            color: 0xe8603a,
            dark: true,
        };
        let (short, long) =
            (paint(&notice("A"), 1.).unwrap(), paint(&notice("A much longer title"), 1.).unwrap());
        assert!(long.width > short.width + 80 && long.height == short.height);
        assert!(paint(&notice("A"), 2.).unwrap().width > short.width * 3 / 2);
    }
}
