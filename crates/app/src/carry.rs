//! Carrying the window. GPUI lays the whole page out again each time it learns of a new place: with a
//! fast mouse, hundreds of times per second for a page that does not change. While somebody holds the
//! window, only Windows follows it. GPUI learns the last place once it is let go.

use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::Cell;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_MOVE, WM_NCDESTROY};

const NUMBER: usize = 1;

#[derive(Clone, Copy)]
enum Hand {
    Free,
    /// The window is held. The last place it has been to, if it has moved.
    Holds(Option<LPARAM>),
}

thread_local! {
    /// One window at a time can be held.
    static HAND: Cell<Hand> = const { Cell::new(Hand::Free) };
}

/// To be called once, when the window has just been made.
pub fn lighten(window: &Window) {
    if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::Win32(handle) = handle.as_raw()
    {
        // Without it, the window works all the same.
        let _ = unsafe { SetWindowSubclass(HWND(handle.hwnd.get() as *mut _), Some(filter), NUMBER, 0) };
    }
}

unsafe extern "system" fn filter(
    window: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    let pass = |message, w, l| unsafe { DefSubclassProc(window, message, w, l) };
    match message {
        WM_ENTERSIZEMOVE => HAND.set(Hand::Holds(None)),
        WM_MOVE if matches!(HAND.get(), Hand::Holds(_)) => {
            HAND.set(Hand::Holds(Some(l)));
            return LRESULT(0);
        }
        WM_EXITSIZEMOVE => {
            if let Hand::Holds(Some(place)) = HAND.replace(Hand::Free) {
                pass(WM_MOVE, WPARAM(0), place);
            }
        }
        WM_NCDESTROY => {
            let _ = unsafe { RemoveWindowSubclass(window, Some(filter), NUMBER) };
        }
        _ => {}
    }
    pass(message, w, l)
}
