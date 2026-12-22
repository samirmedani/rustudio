//! Shortcuts that last as long as a key is held, and those on mouse buttons. Windows only announces
//! the press of a reserved key: these have to be looked at. Only the chosen keys are, and only while
//! such shortcuts exist.

use rustudio_core::Keys;
use rustudio_core::settings::{Action, Hotkey};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};

/// The microphone stays open a moment after the key is released, to keep the end of the last word.
const TAIL: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub talk: bool,
    pub mute: bool,
}

pub enum News {
    Held(Held),
    Pressed(Action),
}

/// Watches the keys as long as it lives.
pub struct Watch(Arc<AtomicBool>);

impl Drop for Watch {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}

/// Shortcuts Windows cannot announce by itself.
pub fn is_watched(hotkey: &Hotkey) -> bool {
    hotkey.action.is_held() || hotkey.keys.is_mouse()
}

/// Starts watching, or does nothing when no shortcut needs it.
pub fn watch(hotkeys: &[Hotkey], tell: impl Fn(News) + Send + 'static) -> Option<Watch> {
    let hotkeys: Vec<Hotkey> = hotkeys.iter().copied().filter(is_watched).collect();
    if hotkeys.is_empty() {
        return None;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let over = stop.clone();
    std::thread::spawn(move || {
        let (mut held, mut down) = (Held::default(), vec![false; hotkeys.len()]);
        let mut released: Option<Instant> = None;
        while !over.load(Relaxed) {
            let mut now = Held::default();
            for (hotkey, was_down) in hotkeys.iter().zip(&mut down) {
                let is_down = is_pressed(hotkey.keys);
                match hotkey.action {
                    Action::PushToTalk => now.talk |= is_down,
                    Action::PushToMute => now.mute |= is_down,
                    action if is_down && !*was_down => tell(News::Pressed(action)),
                    _ => {}
                }
                *was_down = is_down;
            }
            if now.talk {
                released = None;
            } else if held.talk {
                now.talk = released.get_or_insert_with(Instant::now).elapsed() < TAIL;
            }
            if now != held {
                held = now;
                tell(News::Held(held));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    Some(Watch(stop))
}

fn is_down(code: u16) -> bool {
    unsafe { GetAsyncKeyState(code.into()) < 0 }
}

/// The key and the modifiers it needs. Others may be held too: players keep a finger on Shift.
fn is_pressed(keys: Keys) -> bool {
    is_down(keys.code.into())
        && (!keys.ctrl || is_down(VK_CONTROL.0))
        && (!keys.alt || is_down(VK_MENU.0))
        && (!keys.shift || is_down(VK_SHIFT.0))
        && (!keys.win || is_down(VK_LWIN.0) || is_down(VK_RWIN.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_runs_without_such_a_shortcut() {
        let press = Hotkey { keys: "Ctrl+F9".parse().unwrap(), action: Action::MuteVoice };
        assert!(watch(&[press], |_| {}).is_none());
        let talk = Hotkey { action: Action::PushToTalk, ..press };
        assert!(watch(&[press, talk], |_| {}).is_some());
        assert!(is_watched(&Hotkey { keys: "Mouse4".parse().unwrap(), ..press }));
    }
}
