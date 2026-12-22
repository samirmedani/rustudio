//! Installs Rustudio and removes it. The setup program is this very program, with the archive of the
//! version glued behind it.

use crate::theme::{self, theme};
use crate::ui::{HEAVY, MEDIUM, button, column, hint, picture, row, toggle};
use crate::{outside, studio, window};
use gpui::{
    Animation, AnimationExt, App, Context, Div, IntoElement, Render, SpringAnimation, SpringConfig, Styled,
    Window, WindowControlArea, div, linear_color_stop, linear_gradient, prelude::*, px, rgb, size,
};
use rustudio_audio::com::Com;
use rustudio_core::protocol::{AGENT, APP, ENGINE, Failure};
use rustudio_core::release::{MAX_ARCHIVE, REPOSITORY, Version};
use rustudio_core::{archive, t, tf};
use rustudio_system::shell::{self, Place};
use rustudio_system::{process, security, user};
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

pub const SIZE: gpui::Size<gpui::Pixels> = size(px(660.), px(384.));
const PANEL: gpui::Pixels = px(236.);

/// The pointer goes down to the lowest volume, and stays there.
const OFF: SpringConfig = SpringConfig::new(60., 14., 1.);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    Install,
    Remove,
}

/// What this program was started for, when it is not to show the window of Rustudio.
pub fn task(remove: bool) -> Option<Task> {
    if remove {
        Some(Task::Remove)
    } else if is_glued() || !studio::beside(AGENT).is_file() {
        Some(Task::Install)
    } else {
        None
    }
}

/// True for a program with an archive behind it. Without one, and alone in its folder, it is a setup
/// program whose download was cut short.
fn is_glued() -> bool {
    /// The end of an archive, then a signature if there is one.
    const END: i64 = 1 << 16;
    let look = || -> io::Result<bool> {
        let mut file = File::open(std::env::current_exe()?)?;
        file.seek(SeekFrom::End(-END))?;
        let mut end = Vec::new();
        file.read_to_end(&mut end)?;
        Ok(end.windows(4).any(|bytes| bytes == b"PK\x05\x06"))
    };
    look().unwrap_or(false)
}

/// Where Rustudio lives.
fn home() -> PathBuf {
    shell::place(Place::ProgramFiles).join("Rustudio")
}

/// Version installed on this computer.
fn installed() -> Option<Version> {
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(home().join("manifest.json")).ok()?).ok()?;
    manifest["version"].as_str()?.parse().ok()
}

/// Does the task without showing anything, for the programs that install others.
pub fn run_silently(task: Task) -> Result<(), Failure> {
    let agent = home().join(AGENT);
    let was_open = process::running_from(&home()).iter().any(|(_, path)| process::same(path, &agent));
    work(task, false)?;
    if task == Task::Install && was_open {
        start(AGENT);
    }
    Ok(())
}

/// With the rights of an administrator, a library planted next to the setup program would have them
/// too.
pub fn trust_windows_only() {
    if security::is_elevated() {
        let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
    }
}

/// Goes to the end of the task. Windows asks the person for the rights it takes.
fn work(task: Task, purge: bool) -> Result<(), Failure> {
    let _com = Com::new();
    match task {
        Task::Install if security::is_elevated() => install(),
        Task::Install => elevate(&std::env::current_exe()?, "--silent"),
        Task::Remove => {
            let rest = if purge { " --purge" } else { "" };
            let arguments = format!("uninstall --spare {}{rest}", std::process::id());
            elevate(&studio::beside(ENGINE), &arguments)?;
            if purge {
                let _ = fs::remove_dir_all(user::folder());
            }
            Ok(())
        }
    }
}

fn elevate(program: &Path, arguments: &str) -> Result<(), Failure> {
    Failure::from_code(process::run_elevated(program, arguments)?).map_or(Ok(()), Err)
}

/// Unpacks the archive where only administrators can write, then lets the service of this version
/// put itself in place.
fn install() -> Result<(), Failure> {
    if installed().is_some_and(|v| v > Version::current()) {
        return Err(Failure::Other(newer()));
    }
    let home = home();
    let new = home.join("Update").join("new");
    if new.exists() {
        fs::remove_dir_all(&new)?;
    }
    fs::create_dir_all(&new)?;
    let result = unpack(&new).and_then(|()| {
        let status = Command::new(new.join(ENGINE))
            .arg("install")
            .arg(&home)
            .creation_flags(CREATE_NO_WINDOW.0)
            .status()?;
        Failure::from_code(status.code().unwrap_or(1) as u32).map_or(Ok(()), Err)
    });
    let _ = fs::remove_dir_all(&new);
    result
}

fn unpack(folder: &Path) -> Result<(), Failure> {
    let file = BufReader::new(File::open(std::env::current_exe()?)?);
    archive::unpack(file, folder, 3 * MAX_ARCHIVE).map(drop).map_err(|e| match e.kind() {
        io::ErrorKind::InvalidData => Failure::Altered,
        _ => e.into(),
    })
}

/// Starts a program of the installation, with the ordinary rights of the person. Comes back once it
/// is ready: the window of the setup program stays until the other one is there.
fn start(name: &str) {
    let program = home().join(name);
    if security::is_elevated() {
        // Windows Explorer has ordinary rights, and what it starts gets the same.
        let _ = Command::new(shell::place(Place::Windows).join("explorer.exe")).arg(program).spawn();
    } else if let Ok(child) = Command::new(program).spawn() {
        process::wait_until_ready(&child, Duration::from_secs(5));
    }
}

fn newer() -> String {
    t("A newer version is installed. To go back to this one, remove Rustudio first.").to_owned()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Asking,
    Working,
    Failed(Failure),
    /// Removed. An installation ends with the window of Rustudio.
    Done,
}

pub struct Setup {
    pub task: Task,
    pub before: Option<Version>,
    pub step: Step,
    /// Settings and sounds go as well.
    purge: bool,
    /// The setup program is complete.
    whole: bool,
}

impl Setup {
    pub fn new(task: Task, before: Option<Version>, whole: bool) -> Self {
        Self { task, before, step: Step::Asking, purge: false, whole }
    }

    /// For this computer.
    pub fn here(task: Task) -> Self {
        Self::new(task, installed(), task == Task::Remove || is_glued())
    }

    fn begin(&mut self, cx: &mut Context<Self>) {
        self.step = Step::Working;
        cx.notify();
        if outside::is_out_of_reach() {
            return;
        }
        let (task, purge) = (self.task, self.purge);
        let end = cx.background_executor().spawn(async move {
            work(task, purge)?;
            if task == Task::Install {
                start(APP);
            }
            Ok(())
        });
        cx.spawn(async move |this, cx| {
            let end = end.await;
            let _ = this.update(cx, |setup, cx| {
                if end.is_ok() && task == Task::Install {
                    return cx.quit();
                }
                setup.step = end.map_or_else(Step::Failed, |()| Step::Done);
                cx.notify();
            });
        })
        .detach();
    }

    /// Title, then what is about to happen.
    fn words(&self) -> (&'static str, String) {
        let version = env!("CARGO_PKG_VERSION");
        match (&self.step, self.task) {
            (Step::Working, Task::Install) => (t("Installing…"), t("This only takes a moment.").into()),
            (Step::Working, Task::Remove) => (t("Removing…"), t("This only takes a moment.").into()),
            (Step::Failed(failure), task) => {
                let title = match task {
                    Task::Install => t("Rustudio was not installed"),
                    Task::Remove => t("Rustudio was not removed"),
                };
                let words = Some(failure.message()).filter(|words| !words.is_empty());
                (title, words.unwrap_or_else(|| t("Restart the computer, then try again.").into()))
            }
            (Step::Done, _) => {
                let words = if self.purge {
                    t("Your devices have the sound of Windows again.")
                } else {
                    t(
                        "Your devices have the sound of Windows again. Your settings stay, in case you come back.",
                    )
                };
                (t("Rustudio is gone"), words.into())
            }
            (Step::Asking, Task::Remove) => {
                (t("Remove Rustudio"), t("Your devices get back the sound of Windows.").into())
            }
            (Step::Asking, Task::Install) if !self.whole => (
                t("This file is incomplete"),
                t("The download stopped before the end. Download Rustudio again.").into(),
            ),
            (Step::Asking, Task::Install) => match &self.before {
                None => (
                    t("Install Rustudio"),
                    t("Your sound and your microphone, in one place. Free, without an account.").into(),
                ),
                Some(v) if v.numbers[0] < 7 => (
                    t("Install Rustudio"),
                    tf(
                        "It takes the place of version {}. Your headphone equalizer and your microphone \
                         settings can come along. Rustudio now takes care of sound alone: it no longer \
                         controls the devices version 6 did.",
                        &[v],
                    ),
                ),
                Some(v) if *v > Version::current() => (t("Rustudio is already here"), newer()),
                Some(v) if *v == Version::current() => (
                    t("Rustudio is already here"),
                    tf(
                        "Version {} is installed. Installing it again repairs it, and your settings stay.",
                        &[v],
                    ),
                ),
                Some(v) => (
                    t("Update Rustudio"),
                    tf("Version {} takes the place of {}. Your settings stay.", &[&version, v]),
                ),
            },
        }
    }

    fn buttons(&self, cx: &mut Context<Self>) -> Div {
        let begin = |name: &'static str, cx: &mut Context<Self>| {
            button("begin", name).action().on_click(cx.listener(|setup, _, _, cx| setup.begin(cx)))
        };
        let leave = |name: &'static str| button("leave", name).on_click(|_, _, cx| cx.quit());
        let bar = row().h(px(32.)).gap(px(10.));
        let is_newer = self.before.as_ref().is_some_and(|v| *v > Version::current());
        match (&self.step, self.task) {
            (Step::Working, _) => bar,
            (Step::Done, _) => bar.child(leave(t("Close")).action()),
            (Step::Asking, Task::Install) if !self.whole => bar
                .child(button("page", t("Download page")).action().on_click(|_, _, cx| {
                    outside::open(&format!("https://github.com/{REPOSITORY}/releases/latest"), cx);
                }))
                .child(leave(t("Close"))),
            (Step::Asking, Task::Install) if is_newer => bar.child(leave(t("Close")).action()),
            (Step::Asking, Task::Install) => {
                let name = match &self.before {
                    Some(v) if *v == Version::current() => t("Repair"),
                    Some(v) if v.numbers[0] >= 7 => t("Update"),
                    _ => t("Install"),
                };
                bar.child(begin(name, cx)).child(permission(cx))
            }
            (Step::Asking, Task::Remove) => {
                bar.child(begin(t("Remove"), cx)).child(leave(t("Cancel"))).child(permission(cx))
            }
            (Step::Failed(_), _) => bar.child(begin(t("Try again"), cx)).child(leave(t("Close"))),
        }
    }

    /// The mark, large. Its knob turns as long as something is being done.
    fn mark(&self) -> impl IntoElement + use<> {
        let (cream, rust) = (rgb(0xfff3e4).into(), rgb(0xd44f28).into());
        let mark = div().absolute().left(px(32.)).top(px(112.)).w(px(156.)).h(px(156.));
        let paint = move |el: Div, angle: f32| el.child(picture::scaled(cream, rust, angle).size_full());
        match self.step {
            Step::Working => mark
                .with_animation(
                    "turning",
                    Animation::new(Duration::from_millis(1_800)).repeat().with_max_fps(60.),
                    move |el, x| paint(el, picture::sweep(x)),
                )
                .into_any_element(),
            Step::Done => mark
                .with_spring("off", SpringAnimation::new(OFF).to(picture::LOWEST).from(0.), paint)
                .into_any_element(),
            _ => paint(mark, 0.).into_any_element(),
        }
    }
}

fn permission(cx: &App) -> Div {
    hint(cx).flex_1().min_w_0().child(t("Windows asks for your permission."))
}

impl Render for Setup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx);
        let (title, words) = self.words();
        let asks_to_purge = self.task == Task::Remove && self.step == Step::Asking;
        window::ground(cx).bg(c.surface).child(
            row()
                .size_full()
                .items_stretch()
                .child(
                    div()
                        .relative()
                        .w(PANEL)
                        .flex_none()
                        .overflow_hidden()
                        .window_control_area(WindowControlArea::Drag)
                        .bg(linear_gradient(
                            160.,
                            linear_color_stop(rgb(0xf4764a), 0.),
                            linear_color_stop(rgb(0xb93a14), 1.),
                        ))
                        .child(self.mark())
                        .child(
                            div()
                                .absolute()
                                .left(px(24.))
                                .bottom(px(20.))
                                .font_weight(MEDIUM)
                                .text_color(rgb(0xffe3cf))
                                .child(env!("CARGO_PKG_VERSION")),
                        ),
                )
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .child(
                            row()
                                .h(px(40.))
                                .flex_none()
                                .justify_end()
                                .window_control_area(WindowControlArea::Drag)
                                .child(window::control(
                                    crate::ui::Icon::WINDOW_CLOSE,
                                    t("Close"),
                                    WindowControlArea::Close,
                                    cx,
                                )),
                        )
                        .child(
                            column()
                                .flex_1()
                                .px(px(32.))
                                .pt(px(18.))
                                .pb(px(28.))
                                .child(
                                    div()
                                        .text_size(px(28.))
                                        .line_height(gpui::relative(1.15))
                                        .font_weight(HEAVY)
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .mt(px(10.))
                                        .text_size(theme::LARGE)
                                        .line_height(gpui::relative(1.45))
                                        .text_color(c.muted)
                                        .child(words),
                                )
                                .when(asks_to_purge, |el| {
                                    let label = t("Delete my settings and my sounds too");
                                    let this = cx.entity();
                                    el.child(
                                        row()
                                            .mt(px(20.))
                                            .gap(px(11.))
                                            .child(toggle("purge", label, self.purge).on_change(
                                                move |on, _, cx| {
                                                    this.update(cx, |setup, cx| {
                                                        setup.purge = on;
                                                        cx.notify();
                                                    });
                                                },
                                            ))
                                            .child(label),
                                    )
                                })
                                .child(div().flex_1())
                                .child(self.buttons(cx)),
                        ),
                ),
        )
    }
}

/// Name of the window in the taskbar.
pub fn title(task: Task) -> &'static str {
    match task {
        Task::Install => t("Install Rustudio"),
        Task::Remove => t("Remove Rustudio"),
    }
}
