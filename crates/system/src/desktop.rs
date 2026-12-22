//! Windows open on the desktop, and the programs they belong to.

use crate::{process, wide};
use std::path::PathBuf;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, FindWindowW, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongW,
    GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_RESTORE,
    SetForegroundWindow, ShowWindowAsync, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, PCWSTR};

fn process_of(window: HWND) -> u32 {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process
}

unsafe extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
    let list = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
    list.push(window);
    true.into()
}

/// Program a window belongs to. Those of the Microsoft Store live inside a frame that belongs to
/// Windows: the program is then the one of the content.
pub fn owner(window: HWND) -> u32 {
    let frame = process_of(window);
    let is_frame = process::path_of(frame)
        .is_some_and(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("ApplicationFrameHost.exe")));
    if !is_frame {
        return frame;
    }
    let mut inside: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumChildWindows(Some(window), Some(collect), LPARAM(&raw mut inside as isize)) };
    inside.into_iter().map(process_of).find(|p| *p != frame).unwrap_or(frame)
}

/// What a person calls a window: seen, with a title and a place in the taskbar.
fn is_real(window: HWND) -> bool {
    unsafe {
        let mut hidden = 0u32;
        let _ =
            DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut hidden).cast(), size_of::<u32>() as u32);
        IsWindowVisible(window).as_bool()
            && hidden == 0
            && GetWindowTextLengthW(window) > 0
            && GetWindow(window, GW_OWNER).is_err()
            && GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
    }
}

/// Files of the programs that have a window open, the last one used first. Not this one.
pub fn open_programs() -> Vec<PathBuf> {
    let mut windows: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut windows as isize)) };
    let mut programs: Vec<PathBuf> = Vec::new();
    let here = std::process::id();
    let owners = windows.into_iter().filter(|w| is_real(*w)).map(owner).filter(|p| *p != here);
    for path in owners.filter_map(process::path_of) {
        let shell = path.file_name().is_some_and(|n| n.eq_ignore_ascii_case("explorer.exe"));
        if !shell && !programs.contains(&path) {
            programs.push(path);
        }
    }
    programs
}

/// Brings the window that has this title to the front. Windows only grants it to a program the person
/// has just started.
pub fn bring_to_front(title: &str) {
    let title = wide(title);
    unsafe {
        let Ok(window) = FindWindowW(None, PCWSTR(title.as_ptr())) else { return };
        if IsIconic(window).as_bool() {
            let _ = ShowWindowAsync(window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_listed_once_and_without_this_one() {
        let programs = open_programs();
        let me = std::env::current_exe().unwrap();
        assert!(!programs.contains(&me));
        for (i, path) in programs.iter().enumerate() {
            assert!(path.is_absolute() && !programs[..i].contains(path), "{path:?}");
        }
        assert_eq!(owner(HWND::default()), 0);
    }
}
