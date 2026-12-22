//! What needs a window of Windows, even a hidden one: the icon near the clock and its menu, the
//! reserved shortcuts, the program in front, sleep and the end of the session.

use crate::draw;
use crate::overlay::{self, Notice};
use rustudio_core::protocol::Order;
use rustudio_core::settings::{Action, Hotkey};
use rustudio_core::{Keys, t};
use rustudio_system::user;
use std::cell::RefCell;
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Owned, PCSTR, PCWSTR, Result, w};

/// From this window to the rest of the agent.
pub enum News {
    Pressed(Action),
    /// These shortcuts already belong to another program.
    Taken(Vec<Keys>),
    /// Another program has come to the front.
    Front(u32),
    Resumed,
    /// Another account uses the computer, or this one is back.
    Away(bool),
    Theme,
    Do(Order),
    UseProfile(u32),
    /// Opens the window of Rustudio.
    Open,
}

pub enum Command {
    Menu(Menu),
    Hotkeys(Vec<Hotkey>),
    /// Tells which program is in front, or stops doing so.
    Follow(bool),
    Notice(Notice),
    Quit,
}

/// What the icon and its menu show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Menu {
    pub tip: String,
    pub muted: bool,
    /// Name, identifier, and whether it is the current one.
    pub outputs: Vec<(String, String, bool)>,
    pub profiles: Vec<(String, u32, bool)>,
}

/// Reaches the window from any thread.
#[derive(Clone)]
pub struct Desk {
    window: usize,
    inbox: Arc<Mutex<Vec<Command>>>,
}

impl Desk {
    pub fn tell(&self, command: Command) {
        if let Ok(mut inbox) = self.inbox.lock() {
            inbox.push(command);
        }
        let _ = unsafe { PostMessageW(Some(HWND(self.window as _)), INBOX, WPARAM(0), LPARAM(0)) };
    }
}

const INBOX: u32 = WM_APP;
const ICON: u32 = WM_APP + 1;

/// A click on the icon, or Enter once it is reached with the keyboard.
const CHOSEN: [u32; 2] = [NIN_SELECT, NIN_SELECT | NINF_KEY];

const OPEN: usize = 1;
const MUTE: usize = 2;
const QUIT: usize = 3;
const OUTPUTS: usize = 100;
const PROFILES: usize = 200;

struct State {
    tell: Box<dyn Fn(News)>,
    inbox: Arc<Mutex<Vec<Command>>>,
    icon: Option<Owned<HICON>>,
    menu: Menu,
    hotkeys: Vec<Hotkey>,
    hook: Option<HWINEVENTHOOK>,
    /// Sent by the taskbar when it starts again.
    taskbar: u32,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with<T>(work: impl FnOnce(&mut State) -> T) -> Option<T> {
    // A menu or a message box handles other messages while it is open: never hold on to the state.
    STATE.with(|s| s.try_borrow_mut().ok()?.as_mut().map(work))
}

fn tell(news: News) {
    with(|s| (s.tell)(news));
}

/// Creates the window. [`run`] then has to be called from the same thread.
pub fn open(tell: impl Fn(News) + 'static) -> Result<Desk> {
    let inbox = Arc::new(Mutex::new(Vec::new()));
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(message),
            lpszClassName: w!("RustudioAgent"),
            ..Default::default()
        };
        RegisterClassW(&class);
        // An ordinary window, never shown: the ones only made for messages do not hear about sleep
        // nor about the taskbar.
        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.lpszClassName,
            w!("Rustudio"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )?;
        allow_dark_menus();
        if let Err(e) = WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION) {
            rustudio_system::log!("changes of account: {e}");
        }
        STATE.set(Some(State {
            tell: Box::new(tell),
            inbox: inbox.clone(),
            icon: None,
            menu: Menu::default(),
            hotkeys: Vec::new(),
            hook: None,
            taskbar: RegisterWindowMessageW(w!("TaskbarCreated")),
        }));
        Ok(Desk { window: window.0 as usize, inbox })
    }
}

/// Handles messages until [`Command::Quit`].
pub fn run() {
    let mut message = MSG::default();
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
    }
    STATE.set(None);
}

/// Menus follow the dark mode of Windows. This function has no name, but every program uses it.
unsafe fn allow_dark_menus() {
    let Ok(library) = LoadLibraryW(w!("uxtheme.dll")) else { return };
    if let Some(function) = GetProcAddress(library, PCSTR(135 as _)) {
        let set: extern "system" fn(i32) -> i32 = std::mem::transmute(function);
        set(1);
    }
}

fn wide<const N: usize>(text: &str) -> [u16; N] {
    let mut out = [0; N];
    for (o, c) in out[..N - 1].iter_mut().zip(text.encode_utf16()) {
        *o = c;
    }
    out
}

/// Creates the icon near the clock, or brings it up to date.
unsafe fn show_icon(window: HWND) {
    let taskbar = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or(window);
    let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(taskbar).max(96));
    with(|state| {
        let icon = match draw::tray(size, user::is_taskbar_dark(), state.menu.muted) {
            Ok(icon) => icon,
            Err(e) => {
                rustudio_system::log!("icon: {e}");
                return;
            }
        };
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: ICON,
            hIcon: *icon,
            szTip: wide(&state.menu.tip),
            ..Default::default()
        };
        if !Shell_NotifyIconW(NIM_MODIFY, &data).as_bool() {
            // The taskbar may not be ready yet: it announces itself later.
            if Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
                data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
            }
        }
        state.icon = Some(icon);
    });
}

unsafe fn remove_icon(window: HWND) {
    let data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        ..Default::default()
    };
    let _ = Shell_NotifyIconW(NIM_DELETE, &data);
}

unsafe fn show_menu(window: HWND, at: POINT) {
    let Some(menu) = with(|s| s.menu.clone()) else { return };
    let Some(choice) = pick(window, at, &menu) else { return };
    match choice {
        OPEN => tell(News::Open),
        MUTE => tell(News::Pressed(Action::MuteVoice)),
        QUIT => tell(News::Do(Order::Quit)),
        PROFILES.. => {
            if let Some((_, id, _)) = menu.profiles.get(choice - PROFILES) {
                tell(News::UseProfile(*id));
            }
        }
        OUTPUTS.. => {
            if let Some((_, guid, _)) = menu.outputs.get(choice - OUTPUTS) {
                tell(News::Do(Order::UseDevice { guid: guid.clone(), calls_only: false }));
            }
        }
        _ => {}
    }
}

unsafe fn pick(window: HWND, at: POINT, content: &Menu) -> Option<usize> {
    let menu = CreatePopupMenu().ok()?;
    let add = |menu: HMENU, checked: bool, id: usize, text: &str| {
        // An ampersand would underline the next letter.
        let text = HSTRING::from(text.replace('&', "&&"));
        let check = if checked { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING | check, id, &text);
    };
    let line = |menu: HMENU| {
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    };
    let group = |menu: HMENU, title: &str, first: usize, items: &mut dyn Iterator<Item = (&str, bool)>| {
        let Ok(inside) = CreatePopupMenu() else { return };
        let mut current = None;
        let mut count = 0;
        for (i, (name, used)) in items.enumerate() {
            add(inside, false, first + i, name);
            current = current.or(used.then_some(i));
            count = i;
        }
        if let Some(i) = current {
            let _ = CheckMenuRadioItem(inside, 0, count as u32, i as u32, MF_BYPOSITION.0);
        }
        let _ = AppendMenuW(menu, MF_POPUP, inside.0 as usize, &HSTRING::from(title));
    };
    add(menu, false, OPEN, t("Open Rustudio"));
    let _ = SetMenuDefaultItem(menu, OPEN as u32, 0);
    line(menu);
    add(menu, content.muted, MUTE, t("Mute the microphone"));
    if content.outputs.len() > 1 {
        let mut items = content.outputs.iter().map(|(name, _, used)| (name.as_str(), *used));
        group(menu, t("Output"), OUTPUTS, &mut items);
    }
    if content.profiles.len() > 1 {
        let mut items = content.profiles.iter().map(|(name, _, used)| (name.as_str(), *used));
        group(menu, t("Profile"), PROFILES, &mut items);
    }
    line(menu);
    add(menu, false, QUIT, t("Quit"));
    // Without this, a click elsewhere would not close the menu.
    let _ = SetForegroundWindow(window);
    let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
    let chosen = TrackPopupMenuEx(menu, flags.0, at.x, at.y, window, None);
    let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
    let _ = DestroyMenu(menu);
    Some(chosen.0 as usize).filter(|id| *id != 0)
}

/// Reserves the shortcuts, and says which ones another program already has.
unsafe fn reserve(window: HWND, hotkeys: Vec<Hotkey>) {
    let Some(old) = with(|s| s.hotkeys.len()) else { return };
    for id in 0..old {
        let _ = UnregisterHotKey(Some(window), id as i32);
    }
    let mut taken = Vec::new();
    for (id, hotkey) in hotkeys.iter().enumerate() {
        let k = hotkey.keys;
        let mut modifiers = HOT_KEY_MODIFIERS(0);
        for (on, modifier) in
            [(k.ctrl, MOD_CONTROL), (k.alt, MOD_ALT), (k.shift, MOD_SHIFT), (k.win, MOD_WIN)]
        {
            if on {
                modifiers |= modifier;
            }
        }
        // Held down, a volume key goes on turning the volume. The others act once.
        if !matches!(hotkey.action, Action::GroupVolume(..) | Action::Balance(_)) {
            modifiers |= MOD_NOREPEAT;
        }
        // A key people type with stays theirs.
        if k.is_typed() || RegisterHotKey(Some(window), id as i32, modifiers, k.code.into()).is_err() {
            taken.push(k);
        }
    }
    with(|s| s.hotkeys = hotkeys);
    tell(News::Taken(taken));
}

unsafe fn follow(on: bool) {
    let new = with(|s| on && s.hook.is_none()) == Some(true);
    with(|state| match (on, state.hook) {
        (true, None) => {
            let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
            let event = EVENT_SYSTEM_FOREGROUND;
            state.hook = Some(SetWinEventHook(event, event, None, Some(in_front), 0, 0, flags));
        }
        (false, Some(hook)) => {
            let _ = UnhookWinEvent(hook);
            state.hook = None;
        }
        _ => {}
    });
    if new {
        tell_front(GetForegroundWindow());
    }
}

unsafe fn tell_front(window: HWND) {
    let process = rustudio_system::desktop::owner(window);
    if process != 0 {
        tell(News::Front(process));
    }
}

unsafe extern "system" fn in_front(_: HWINEVENTHOOK, _: u32, window: HWND, _: i32, _: i32, _: u32, _: u32) {
    tell_front(window);
}

unsafe fn obey(window: HWND) {
    let commands = with(|s| s.inbox.lock().map(|mut i| std::mem::take(&mut *i)).unwrap_or_default());
    for command in commands.into_iter().flatten() {
        match command {
            Command::Menu(menu) => {
                with(|s| s.menu = menu);
                show_icon(window);
            }
            Command::Hotkeys(hotkeys) => reserve(window, hotkeys),
            Command::Follow(on) => follow(on),
            Command::Notice(notice) => overlay::show(&notice),
            Command::Quit => {
                follow(false);
                remove_icon(window);
                PostQuitMessage(0);
            }
        }
    }
}

unsafe extern "system" fn message(window: HWND, code: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match code {
        INBOX => obey(window),
        ICON => {
            let at = POINT { x: (w.0 & 0xffff) as i16 as i32, y: (w.0 >> 16 & 0xffff) as i16 as i32 };
            match l.0 as u32 & 0xffff {
                code if CHOSEN.contains(&code) => tell(News::Open),
                WM_CONTEXTMENU => show_menu(window, at),
                WM_MBUTTONUP => tell(News::Pressed(Action::MuteVoice)),
                _ => {}
            }
        }
        WM_HOTKEY => {
            let action = with(|s| s.hotkeys.get(w.0).map(|h| h.action)).flatten();
            if let Some(action) = action {
                tell(News::Pressed(action));
            }
        }
        WM_POWERBROADCAST => {
            if w.0 as u32 == PBT_APMRESUMEAUTOMATIC {
                tell(News::Resumed);
            }
            return LRESULT(1);
        }
        WM_WTSSESSION_CHANGE => match w.0 as u32 {
            WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => tell(News::Away(false)),
            WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT => tell(News::Away(true)),
            _ => {}
        },
        WM_SETTINGCHANGE => {
            let name = PCWSTR(l.0 as *const u16);
            if !name.is_null() && name.to_string().is_ok_and(|n| n == "ImmersiveColorSet") {
                show_icon(window);
                tell(News::Theme);
            }
        }
        WM_DISPLAYCHANGE => show_icon(window),
        WM_CLOSE => tell(News::Do(Order::Quit)),
        WM_QUERYENDSESSION => return LRESULT(1),
        WM_ENDSESSION => {
            if w.0 != 0 {
                tell(News::Do(Order::Quit));
                // Windows may end the program as soon as this function returns.
                crate::wait_for_the_end();
            }
        }
        _ if with(|s| s.taskbar) == Some(code) => show_icon(window),
        _ => return DefWindowProcW(window, code, w, l),
    }
    LRESULT(0)
}
