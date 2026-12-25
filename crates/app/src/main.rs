//! The window of Rustudio. It only shows and asks: volumes, profiles and shortcuts belong to the
//! agent, which goes on without it.
#![cfg(windows)]
#![windows_subsystem = "windows"]

#[cfg(feature = "capture")]
mod capture;
mod carry;
mod ear;
mod live;
mod news;
mod outside;
mod pages;
mod place;
mod playback;
mod probe;
mod setup;
mod studio;
mod theme;
mod ui;
mod welcome;
mod window;

use gpui::{
    App, AppContext as _, DisplayId, Pixels, Render, Size, TitlebarOptions, Window, WindowBounds,
    WindowOptions, px, size,
};
use pages::Page;
use rustudio_core::protocol::{Numbered, Order, Request, VERSION, World, agent_pipe};
use rustudio_core::settings::Language;
use rustudio_core::{Settings, text};
use rustudio_system::pipe::Pipe;
use rustudio_system::{desktop, process, user};
use std::borrow::Cow;
use std::time::Duration;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
use windows::core::{PCWSTR, w};

/// Sizes of the window, in pixels at 100 %.
const USUAL: Size<Pixels> = size(px(1120.), px(720.));
const SMALLEST: Size<Pixels> = size(px(960.), px(600.));

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| arguments.iter().any(|a| a == name);
    // With the session: the agent is enough, the window waits to be asked for.
    if has("--tray") {
        return studio::start_agent();
    }
    #[cfg(feature = "capture")]
    if let Some(at) = arguments.iter().position(|a| a == "--capture") {
        return capture::run(arguments[at + 1].clone().into(), arguments[at + 2..].to_vec());
    }
    if let Some(task) = setup::task(has("--uninstall")) {
        return set_up(task, has("--silent"));
    }
    if is_already_open(w!("Local\\Rustudio window")) {
        return show_the_other();
    }
    // After an update, somebody who went back to a game must not be taken out of it.
    let again = has("--again");
    gpui_platform::application().with_assets(ui::icon::Assets).run(move |cx| {
        prepare(cx);
        live::start(Box::new(probe::Computer::default()), cx);
        studio::start(Settings::default(), World::default(), true, user::folder(), cx);
        let place = place::last(cx);
        let front = !again || place::was_in_front();
        let root = |window: &mut Window, cx: &mut gpui::Context<window::Root>| {
            window.on_window_should_close(cx, |window, cx| {
                place::keep(window, cx);
                true
            });
            window::Root::new(Page::Console, window, cx)
        };
        open("Rustudio", USUAL, Some(SMALLEST), place, front, root, cx);
    });
}

/// Installs Rustudio, or removes it.
fn set_up(task: setup::Task, silently: bool) {
    setup::trust_windows_only();
    if silently {
        let failure = setup::run_silently(task).err();
        std::process::exit(failure.map_or(0, |failure| failure.code()));
    }
    text::choose(Language::System, &user::language());
    if is_already_open(w!("Local\\Rustudio setup")) {
        return desktop::bring_to_front(setup::title(task));
    }
    gpui_platform::application().with_assets(ui::icon::Assets).run(move |cx| {
        prepare(cx);
        theme::set_dark(user::is_dark(), cx);
        open(setup::title(task), setup::SIZE, None, None, true, move |_, _| setup::Setup::here(task), cx);
    });
}

/// Opens the window of this program, in the middle of the screen when it has no place of its own. It
/// cannot be resized without a smallest size. In `front`, it takes the keyboard.
fn open<V: Render>(
    title: &'static str,
    usual: Size<Pixels>,
    smallest: Option<Size<Pixels>>,
    place: Option<(DisplayId, WindowBounds)>,
    front: bool,
    root: impl FnOnce(&mut Window, &mut gpui::Context<V>) -> V + 'static,
    cx: &mut App,
) {
    cx.set_reduce_motion(user::wants_stillness());
    let (screen, bounds) = place.unzip();
    // A small screen, or a large scale: the window must hold in it all the same.
    let room = screen.and_then(|id| cx.find_display(id)).or_else(|| cx.primary_display());
    let room = room.map_or(usual, |screen| screen.visible_bounds().size);
    let options = WindowOptions {
        display_id: screen,
        window_bounds: Some(bounds.unwrap_or_else(|| WindowBounds::centered(None, usual, cx))),
        window_min_size: smallest.map(|size| size.min(&room)),
        is_resizable: smallest.is_some(),
        focus: front,
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            appears_transparent: true,
            ..TitlebarOptions::default()
        }),
        // Beside a game, what moves stays smooth without following a fast screen.
        inactive_frame_interval: Some(Duration::from_millis(15)),
        ..WindowOptions::default()
    };
    let opening = cx.open_window(options, |window, cx| {
        carry::lighten(window);
        cx.new(|cx| root(window, cx))
    });
    cx.spawn(async move |cx| {
        let Ok(window) = opening.await else { return cx.update(|cx| cx.quit()) };
        if front {
            // Windows leaves a new window behind when the program that started it is not in front.
            let _ = window.update(cx, |_, window, _| window.activate_window());
        }
    })
    .detach();
}

/// Letters of the window, inside the program.
fn prepare(cx: &App) {
    macro_rules! letters {
        ($($weight:literal)*) => {
            vec![$(Cow::Borrowed(
                include_bytes!(concat!("../../../assets/fonts/SofiaSans-", $weight, ".ttf")).as_slice(),
            )),*]
        };
    }
    let _ = cx.text_system().add_fonts(letters!["Regular" "Medium" "SemiBold" "Bold"]);
}

/// One window per session. The name is given back when this program ends.
fn is_already_open(name: PCWSTR) -> bool {
    match unsafe { CreateMutexW(None, false, name) } {
        Ok(_) => unsafe { GetLastError() == ERROR_ALREADY_EXISTS },
        Err(_) => false,
    }
}

/// The person has just started this program: it may let the other one come to the front.
fn show_the_other() {
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    let name = agent_pipe(process::session(std::process::id()));
    let Ok(pipe) = Pipe::connect(&name, Duration::from_secs(2)) else { return };
    for (n, request) in
        [Request::Hello { version: VERSION }, Request::Do(Order::Show)].into_iter().enumerate()
    {
        let line = serde_json::to_string(&Numbered { n: n as u64, request });
        let _ = line.map(|line| pipe.send(&line));
    }
}
