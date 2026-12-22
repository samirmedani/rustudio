//! The half of Rustudio that works without a window. It keeps the volumes, the outputs, the
//! profiles and the shortcuts, plays the sounds of the soundboard, and rests the remaining time.
#![cfg(windows)]
#![windows_subsystem = "windows"]

mod actions;
mod backup;
mod board;
mod clients;
mod desk;
mod devices;
mod draw;
mod engine;
mod keys;
mod monitor;
mod overlay;
mod programs;
mod studio;
mod updates;

use rustudio_audio::com::Com;
use rustudio_core::protocol::{STARTUP, agent_pipe};
use rustudio_system::pipe::Listener;
use rustudio_system::{log, process, user};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};
use studio::{Message, Studio};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

const HELP: &str = "\
rustudio-agent [--folder <folder>]

--folder   keeps the settings and the sounds somewhere else, to try something without touching yours";

/// Folder of this program.
fn folder() -> PathBuf {
    let program = std::env::current_exe().unwrap_or_default();
    program.parent().map(Path::to_path_buf).unwrap_or_default()
}

/// The person has just asked for the window: it may take the front, wherever it runs.
fn let_window_come_forward() {
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

static OVER: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

/// Waits until everything is saved.
fn wait_for_the_end() {
    if let Ok(over) = OVER.0.lock() {
        let _ = OVER.1.wait_timeout_while(over, Duration::from_secs(3), |over| !*over);
    }
}

/// Only one agent runs in a session: it owns the pipe. After a fault, the new one waits for the old
/// one to let go of it.
fn listener(again: bool) -> Option<Listener> {
    let name = agent_pipe(process::session(std::process::id()));
    let access = clients::access().ok()?;
    let end = Instant::now() + Duration::from_secs(if again { 5 } else { 0 });
    loop {
        match Listener::bind(&name, &access) {
            Ok(listener) => return Some(listener),
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return None,
        }
    }
}

/// A fault in any thread starts the program again, unless it has just been started.
fn watch_for_faults(arguments: Vec<String>) {
    let start = Instant::now();
    std::panic::set_hook(Box::new(move |fault| {
        log!("fault: {fault}");
        if start.elapsed() > Duration::from_secs(30)
            && let Ok(program) = std::env::current_exe()
        {
            let others = arguments.iter().filter(|a| *a != "--again");
            let _ = std::process::Command::new(program).args(others).arg("--again").spawn();
        }
        std::process::exit(1);
    }));
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.iter().any(|a| a == "--help") {
        println!("{HELP}");
        return;
    }
    let elsewhere = arguments.iter().skip_while(|a| *a != "--folder").nth(1).map(PathBuf::from);
    let Some(listener) = listener(arguments.iter().any(|a| a == "--again")) else { return };
    let folder = elsewhere.clone().unwrap_or_else(user::folder);
    log::open(&folder.join("agent.log"));
    log!("Rustudio {}", env!("CARGO_PKG_VERSION"));
    watch_for_faults(arguments);
    if elsewhere.is_none() && !folder.join(rustudio_core::store::FILE).exists() {
        // First start: Rustudio comes back with the session, until the person decides otherwise.
        let started = std::env::current_exe().and_then(|me| user::set_startup(STARTUP, Some(&me)));
        if let Err(e) = started {
            log!("start with Windows: {e}");
        }
    }

    let (out, inbox) = std::sync::mpsc::channel();
    let to_studio = out.clone();
    let desk = match desk::open(move |news| drop(to_studio.send(Message::Desk(news)))) {
        Ok(desk) => desk,
        Err(e) => return log!("no window: {e}"),
    };
    let from_windows = out.clone();
    clients::listen(listener, move |id, talk| drop(from_windows.send(Message::Window(id, talk))));
    let studio = std::thread::spawn(move || {
        let _com = Com::new();
        match Studio::new(folder, desk.clone(), out) {
            Ok(studio) => studio.run(&inbox),
            Err(e) => {
                log!("no audio in Windows: {e}");
                desk.tell(desk::Command::Quit);
            }
        }
        if let Ok(mut over) = OVER.0.lock() {
            *over = true;
            OVER.1.notify_all();
        }
    });
    desk::run();
    let _ = studio.join();
}
