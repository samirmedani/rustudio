//! Pictures of the pages, drawn in a window that nobody sees: for the documentation, and to try each
//! gesture without touching the computer. What they show is invented.
//!
//! ```text
//! Rustudio --capture <folder> [words of the names wanted…] [steps…]
//!
//! click:300,40  double:300,40  right:300,40  drag:300,40>300,90  wheel:300,40,-3
//! move:300,40   key:shift-tab  type:hello     wait:500            size:1400,900   scale:2
//! move:300,40,600  drag:300,40>300,90,600   (gestures that take their time, in milliseconds)
//! play:         (from there on, the sounds go by for real)
//! at:4500       (waits until the sounds have gone by for that long, in milliseconds)
//! film:         (from there on, every picture is kept, with the gestures and what the sounds become)
//! new:          (Rustudio has just been installed: nothing has been set yet)
//! trouble:      (several things go wrong at once)
//! welcome:      (the first minute, after Rustudio 6)
//! update:0.4    (a new version is offered, « offered », then on its way, « installing » or « failed »)
//! part:300,20   (writes beside the picture what Windows finds there: « title bar », « close »…)
//! expert:       (every piece of the voice, instead of three sliders)
//! cost:200      (writes beside the picture how long one takes, page kept then laid out again)
//! carry:2000     (moves the window far from the screens for that long, and writes how smoothly it goes)
//! setup:done    (in the pictures of the setup program: « working », « failed » or « done »)
//! ```

mod demo;

use crate::pages::Page;
use crate::setup::{self, Setup, Step, Task};
use crate::{live, studio, window};
use gpui::{
    AnyView, AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds, Context, Global, IntoElement,
    Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, OperatingSystem, Pixels,
    PlatformInput, Point, QuitMode, Render, ScrollDelta, ScrollEvent, Size, WeakEntity, Window, WindowBounds,
    WindowOptions, point, px, size,
};
use image::RgbaImage;
use raw_window_handle::RawWindowHandle;
use rustudio_core::legacy::Legacy;
use rustudio_core::protocol::{Change, Effect, Failure, Update};
use rustudio_core::settings::{Fader, General, Group, Language, Settings, Theme};
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{FILETIME, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowRect, HTCAPTION, HTCLOSE, HTMAXBUTTON, HTMINBUTTON, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SendMessageW, SetWindowLongPtrW, SetWindowPos, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE,
    WM_NCHITTEST, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

/// What a picture shows.
#[derive(Clone, Copy)]
enum Scene {
    Page(Page),
    /// The setup program, with the version already on the computer.
    Setup(Task, Option<&'static str>),
}

const SCENES: [(Scene, &str); 13] = [
    (Scene::Page(Page::Console), "mixer"),
    (Scene::Page(Page::Voice), "microphone"),
    (Scene::Page(Page::Outputs), "outputs"),
    (Scene::Page(Page::Sounds), "sounds"),
    (Scene::Page(Page::Profiles), "profiles"),
    (Scene::Page(Page::Hotkeys), "shortcuts"),
    (Scene::Page(Page::Doctor), "diagnosis"),
    (Scene::Page(Page::Settings), "settings"),
    (Scene::Setup(Task::Install, None), "install"),
    (Scene::Setup(Task::Install, Some("6.12.0")), "replace"),
    (Scene::Setup(Task::Install, Some("7.0.0-beta.1")), "upgrade"),
    (Scene::Setup(Task::Install, Some(env!("CARGO_PKG_VERSION"))), "repair"),
    (Scene::Setup(Task::Remove, Some(env!("CARGO_PKG_VERSION"))), "remove"),
];

static RUNNING: AtomicBool = AtomicBool::new(false);

/// Pictures are being made: whatever is clicked, nothing may leave the window.
pub fn is_running() -> bool {
    RUNNING.load(Relaxed)
}

pub fn run(folder: PathBuf, words: Vec<String>) {
    RUNNING.store(true, Relaxed);
    let (steps, wanted): (Vec<String>, Vec<String>) = words.into_iter().partition(|w| w.contains(':'));
    let _ = std::fs::create_dir_all(&folder);
    gpui_platform::application().with_assets(crate::ui::icon::Assets).run(move |cx| {
        crate::prepare(cx);
        cx.set_quit_mode(QuitMode::Explicit);
        cx.spawn(async move |cx| {
            for (scene, name) in SCENES {
                for (theme, shade) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
                    for (language, code) in [(Language::English, "en"), (Language::French, "fr")] {
                        let name = format!("{name}-{shade}-{code}");
                        if wanted.iter().all(|w| name.split('-').any(|part| part == w)) {
                            let file = folder.join(name).with_extension("png");
                            shoot(scene, theme, language, &steps, &file, cx).await;
                        }
                    }
                }
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}

/// The window, whatever it holds.
struct Frame(AnyView);

impl Render for Frame {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.clone()
    }
}

struct Shown(WeakEntity<Setup>);

impl Global for Shown {}

fn draw(scene: Scene, window: &mut Window, cx: &mut App) -> AnyView {
    match scene {
        Scene::Page(page) => cx.new(|cx| window::Root::new(page, window, cx)).into(),
        Scene::Setup(task, before) => {
            let before = before.and_then(|version| version.parse().ok());
            let setup = cx.new(|_| Setup::new(task, before, true));
            cx.set_global(Shown(setup.downgrade()));
            setup.into()
        }
    }
}

async fn shoot(
    scene: Scene,
    theme: Theme,
    language: Language,
    steps: &[String],
    file: &Path,
    cx: &mut AsyncApp,
) {
    let usual = if matches!(scene, Scene::Page(_)) { crate::USUAL } else { setup::SIZE };
    let opening = cx.update(|cx| {
        let folder = file.parent().map(Path::to_path_buf).unwrap_or_default();
        demo::start(theme, language, folder, cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(Point::default(), usual))),
            focus: false,
            show: false,
            inactive_frame_interval: None,
            ..WindowOptions::default()
        };
        cx.open_window(options, move |window, cx| {
            crate::carry::lighten(window);
            let view = draw(scene, window, cx);
            cx.new(|_| Frame(view))
        })
    });
    let Ok(handle) = opening.await else { return };
    let handle: AnyWindowHandle = handle.into();
    let mut hand = Hand { handle, file, at: Point::default(), pressed: false, film: None };
    hand.size(usual, 1., cx);
    // Wherever the real mouse is, it points at nothing here.
    hand.go(point(px(-9.), px(-9.)), None, cx);
    hand.wait(400, cx).await;
    for step in steps {
        hand.take(step, cx).await;
    }
    hand.wait(300, cx).await;
    let image = cx.update_window(handle, |_, window, cx| {
        window.draw(cx).clear(cx);
        window.render_to_image()
    });
    match image {
        Ok(Ok(image)) => drop(image.save(file)),
        _ => drop(std::fs::write(file.with_extension("txt"), "no picture")),
    }
    if let Some(film) = hand.film.take() {
        film.end().await;
    }
    let _ = cx.update_window(handle, |_, window, _| window.remove_window());
}

/// Processor time this program has used.
fn process_time() -> Duration {
    let mut times = [FILETIME::default(); 4];
    let [made, ended, kernel, user] = &mut times;
    let _ = unsafe { GetProcessTimes(GetCurrentProcess(), made, ended, kernel, user) };
    let ticks = |t: &FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    Duration::from_nanos((ticks(&times[2]) + ticks(&times[3])) * 100)
}

/// The hand that takes the steps, one after the other.
struct Hand<'a> {
    handle: AnyWindowHandle,
    /// The picture being made.
    file: &'a Path,
    at: Point<Pixels>,
    pressed: bool,
    film: Option<Film>,
}

/// Pictures taken one after the other in a folder, and one line about each: when it was taken, where
/// the hand is and what the settings make of the sounds.
struct Film {
    folder: PathBuf,
    /// Being written.
    pictures: Vec<gpui::Task<()>>,
    story: String,
}

impl Film {
    fn new(folder: PathBuf) -> Self {
        let _ = std::fs::remove_dir_all(&folder);
        let _ = std::fs::create_dir_all(&folder);
        Self { folder, pictures: Vec::new(), story: String::new() }
    }

    fn add(&mut self, picture: RgbaImage, line: &Value, cx: &AsyncApp) {
        let _ = writeln!(self.story, "{line}");
        let path = self.folder.join(format!("{:05}.png", self.pictures.len()));
        self.pictures.push(cx.background_executor().spawn(async move { drop(picture.save(path)) }));
    }

    async fn end(self) {
        for picture in self.pictures {
            picture.await;
        }
        let _ = std::fs::write(self.folder.join("story.jsonl"), self.story);
    }
}

fn numbers(text: &str) -> Vec<f32> {
    text.split(',').filter_map(|n| n.trim().parse().ok()).collect()
}

/// What a gesture takes, after its place, in milliseconds.
fn time(text: &str, usual: f32) -> f32 {
    numbers(text).get(2).copied().unwrap_or(usual)
}

fn place(text: &str) -> Point<Pixels> {
    let n = numbers(text);
    point(px(n.first().copied().unwrap_or_default()), px(n.get(1).copied().unwrap_or_default()))
}

impl Hand<'_> {
    fn window<R>(&self, cx: &mut AsyncApp, work: impl FnOnce(&mut Window, &mut App) -> R) -> Option<R> {
        cx.update_window(self.handle, |_, window, cx| work(window, cx)).ok()
    }

    fn send(&self, event: PlatformInput, cx: &mut AsyncApp) {
        self.window(cx, |window, cx| {
            window.draw(cx).clear(cx);
            window.dispatch_event(event, cx);
        });
    }

    fn raw(&self, cx: &mut AsyncApp) -> Option<isize> {
        let handle = self.window(cx, |window, _| {
            raw_window_handle::HasWindowHandle::window_handle(window).map(|handle| handle.as_raw()).ok()
        });
        let Some(Some(RawWindowHandle::Win32(handle))) = handle else { return None };
        Some(handle.hwnd.get())
    }

    /// Shows the window where no screen is, without giving it the keyboard, and follows its pictures.
    /// Carried, it changes place a thousand times per second, as with a fast mouse.
    async fn carry(&self, window: isize, moves: bool, time: Duration, cx: &mut AsyncApp) -> String {
        const FAR: i32 = -30_000;
        let handle = move || HWND(window as *mut _);
        unsafe {
            SetWindowLongPtrW(handle(), GWL_EXSTYLE, (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0 as isize);
            let _ =
                SetWindowPos(handle(), None, FAR, FAR, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
        cx.background_executor().timer(Duration::from_millis(300)).await;
        let pictures = |cx: &mut AsyncApp| cx.update(|cx| live::pictures(cx));
        let (before, busy) = (pictures(cx), process_time());
        let work = cx.background_executor().spawn(async move {
            let mut waits = Vec::new();
            let start = Instant::now();
            let send = |message| unsafe { SendMessageW(handle(), message, None, None) };
            if moves {
                send(WM_ENTERSIZEMOVE);
            }
            while start.elapsed() < time {
                if moves {
                    let asked = Instant::now();
                    let x = FAR + (waits.len() % 900) as i32;
                    let _ =
                        unsafe { SetWindowPos(handle(), None, x, FAR, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE) };
                    waits.push(asked.elapsed().as_secs_f64() * 1_000.);
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            if moves {
                send(WM_EXITSIZEMOVE);
            }
            waits
        });
        let mut waits = work.await;
        let known = self.window(cx, |window, _| f32::from(window.bounds().origin.x) * window.scale_factor());
        let mut place = RECT::default();
        let _ = unsafe { GetWindowRect(handle(), &mut place) };
        // The invisible edge Windows keeps around a window lies between both.
        let lost = known.is_none_or(|x| (x - place.left as f32).abs() > 20.);
        waits.sort_by(f64::total_cmp);
        let seconds = time.as_secs_f64();
        let mut line = format!(
            "{:.0} pictures per second, {:.0} % of a core",
            (pictures(cx) - before) as f64 / seconds,
            (process_time() - busy).as_secs_f64() / seconds * 100.
        );
        if lost {
            line.push_str(", ITS PLACE IS NOT KNOWN");
        }
        if let Some(last) = waits.last() {
            let at = |part: f64| waits[(waits.len() as f64 * part) as usize];
            let _ = write!(
                line,
                ", {} moves, wait {:.2} ms, 95 % {:.2}, 99 % {:.2}, worst {last:.2}",
                waits.len(),
                at(0.5),
                at(0.95),
                at(0.99)
            );
        }
        line
    }

    /// What Windows does with a click where the hand is. The pages are kept as they are for these
    /// pictures, as when only a meter moves.
    fn part(&self, cx: &mut AsyncApp) -> &'static str {
        let handle = self.window(cx, |window, cx| {
            for _ in 0..3 {
                window.draw(cx).clear(cx);
            }
            raw_window_handle::HasWindowHandle::window_handle(window).map(|handle| handle.as_raw()).ok()
        });
        let Some(Some(RawWindowHandle::Win32(handle))) = handle else { return "nothing" };
        // Far from the edges, which Windows keeps to change the size.
        let mut middle = POINT { x: 400, y: 400 };
        let answer = unsafe {
            let handle = HWND(handle.hwnd.get() as *mut _);
            let _ = ClientToScreen(handle, &mut middle);
            let at = (middle.y << 16) | (middle.x & 0xffff);
            SendMessageW(handle, WM_NCHITTEST, None, Some(LPARAM(at as isize)))
        };
        match answer.0 as u32 {
            HTCAPTION => "title bar",
            HTMINBUTTON => "minimize",
            HTMAXBUTTON => "maximize",
            HTCLOSE => "close",
            _ => "page",
        }
    }

    /// Lets the timers and the animations go on. Nobody asks a hidden window for its next picture.
    async fn wait(&mut self, time: u64, cx: &mut AsyncApp) {
        let end = Instant::now() + Duration::from_millis(time);
        while Instant::now() < end {
            let picture = self.window(cx, |window, cx| {
                demo::follow(cx);
                window.refresh();
                window.draw(cx).clear(cx);
                self.film.is_some().then(|| (window.render_to_image(), demo::moment(cx)))
            });
            if let (Some(film), Some(Some((Ok(picture), moment)))) = (&mut self.film, picture) {
                let hand = json!([f32::from(self.at.x), f32::from(self.at.y), self.pressed]);
                film.add(picture, &json!({ "hand": hand, "sound": moment }), cx);
            }
            cx.background_executor().timer(Duration::from_millis(16)).await;
        }
    }

    /// Size in pixels at 100 %, on a screen set to `scale`.
    fn size(&self, area: Size<Pixels>, scale: f32, cx: &mut AsyncApp) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_DPICHANGED};
        let hwnd = self.window(cx, |window, _| {
            window.resize(area);
            match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
                Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
                _ => 0,
            }
        });
        if let Some(hwnd) = hwnd.filter(|_| scale != 1.) {
            let dpi = (96. * scale) as usize;
            let (w, h) = (f32::from(area.width) * scale, f32::from(area.height) * scale);
            let place = RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
            unsafe {
                SendMessageW(
                    HWND(hwnd as _),
                    WM_DPICHANGED,
                    Some(WPARAM(dpi | dpi << 16)),
                    Some(LPARAM(&raw const place as isize)),
                )
            };
            self.window(cx, |window, _| window.resize(area));
        }
    }

    fn press(&mut self, button: MouseButton, count: usize, cx: &mut AsyncApp) {
        self.pressed = true;
        self.send(
            PlatformInput::MouseDown(MouseDownEvent {
                button,
                position: self.at,
                modifiers: Modifiers::default(),
                click_count: count,
                first_mouse: false,
            }),
            cx,
        );
    }

    fn release(&mut self, button: MouseButton, count: usize, cx: &mut AsyncApp) {
        self.pressed = false;
        self.send(
            PlatformInput::MouseUp(MouseUpEvent {
                button,
                position: self.at,
                modifiers: Modifiers::default(),
                click_count: count,
            }),
            cx,
        );
    }

    fn go(&mut self, at: Point<Pixels>, pressed: Option<MouseButton>, cx: &mut AsyncApp) {
        self.at = at;
        let event = MouseMoveEvent { position: at, pressed_button: pressed, modifiers: Modifiers::default() };
        self.send(PlatformInput::MouseMove(event), cx);
    }

    /// Goes somewhere in `time` milliseconds, slowly at first and at the end.
    async fn glide(&mut self, to: Point<Pixels>, time: f32, pressed: Option<MouseButton>, cx: &mut AsyncApp) {
        let (from, start) = (self.at, Instant::now());
        loop {
            let t = (start.elapsed().as_secs_f32() * 1_000. / time.max(1.)).min(1.);
            self.go(from + (to - from) * (t * t * (3. - 2. * t)), pressed, cx);
            if t == 1. {
                break;
            }
            self.wait(16, cx).await;
        }
    }

    async fn take(&mut self, step: &str, cx: &mut AsyncApp) {
        let Some((name, rest)) = step.split_once(':') else { return };
        let button = if name == "right" { MouseButton::Right } else { MouseButton::Left };
        match name {
            "move" => self.glide(place(rest), time(rest, 0.), None, cx).await,
            "click" | "double" | "right" => {
                self.go(place(rest), None, cx);
                for count in 1..=if name == "double" { 2 } else { 1 } {
                    self.press(button, count, cx);
                    self.release(button, count, cx);
                }
            }
            "drag" => {
                let Some((from, to)) = rest.split_once('>') else { return };
                self.go(place(from), None, cx);
                self.press(button, 1, cx);
                self.glide(place(to), time(to, 160.), Some(button), cx).await;
                self.release(button, 1, cx);
            }
            "hold" => {
                self.go(place(rest), None, cx);
                self.press(button, 1, cx);
            }
            "wheel" => {
                self.go(place(rest), None, cx);
                let lines = numbers(rest).get(2).copied().unwrap_or(-3.);
                let event = ScrollEvent {
                    position: self.at,
                    delta: ScrollDelta::Lines(point(0., lines)),
                    ..ScrollEvent::default()
                };
                self.send(PlatformInput::Scroll(event), cx);
            }
            "key" => {
                if let Ok(keystroke) = Keystroke::parse_with_os(rest, OperatingSystem::Windows) {
                    self.window(cx, |window, cx| window.dispatch_keystroke(keystroke, cx));
                }
            }
            "type" => {
                for letter in rest.chars() {
                    let keystroke = Keystroke {
                        modifiers: Modifiers::default(),
                        key: letter.to_lowercase().to_string(),
                        key_char: Some(letter.to_string()),
                    };
                    self.window(cx, |window, cx| window.dispatch_keystroke(keystroke, cx));
                }
            }
            "size" => {
                let at = place(rest);
                self.size(size(at.x, at.y), 1., cx);
            }
            "scale" => {
                let area = self.window(cx, |window, _| window.viewport_size()).unwrap_or(crate::USUAL);
                self.size(area, rest.parse().unwrap_or(2.), cx);
            }
            "play" => demo::play(),
            "film" => self.film = Some(Film::new(self.file.with_extension(""))),
            "new" => {
                demo::NEW.store(true, Relaxed);
                self.window(cx, |_, cx| {
                    live::clear(cx);
                    studio::entity(cx).update(cx, |studio, cx| {
                        let general = studio.settings.general.clone();
                        studio.settings = Settings { general, ..Settings::default() };
                        for device in &mut studio.world.devices {
                            device.effect = Effect::Absent;
                        }
                        studio.world.apps.retain(|app| app.group != Group::Games);
                        studio.world.playing.clear();
                        cx.notify();
                    });
                });
            }
            "trouble" => {
                self.window(cx, |_, cx| {
                    studio::entity(cx).update(cx, |studio, cx| {
                        let [output, .., microphone, _] = studio.world.devices.as_mut_slice() else { return };
                        (output.muted, microphone.effect) = (true, Effect::Broken);
                        studio.world.apps[2].output = demo::SPEAKERS.into();
                        studio.world.lowers_during_calls = true;
                        // This one is where the person has sent it.
                        studio.world.apps[1].output = demo::SPEAKERS.into();
                        let output = Some(demo::SPEAKERS.to_owned());
                        let fader = Fader { output, ..Fader::default() };
                        studio.settings.profile_mut().mixer.groups.insert(Group::Chat, fader);
                        cx.notify();
                    });
                });
            }
            "expert" => {
                self.window(cx, |_, cx| {
                    let general = studio::studio(cx).settings.general.clone();
                    studio::change(Change::General(General { expert: Some(true), ..general }), cx);
                });
            }
            "welcome" => {
                self.window(cx, |window, cx| crate::welcome::show(Some(Legacy::default()), window, cx));
            }
            "update" => {
                let update = match rest {
                    "offered" => Update::Available(Box::new(demo::release())),
                    "installing" => Update::Installing,
                    "failed" => Update::Failed(Failure::Network),
                    part => Update::Downloading(part.parse().unwrap_or(0.4)),
                };
                self.window(cx, |_, cx| {
                    studio::entity(cx).update(cx, |studio, cx| {
                        (studio.offer, studio.world.update) = (Some(demo::release()), update);
                        cx.notify();
                    });
                });
            }
            "setup" => {
                let step = match rest {
                    "working" => Step::Working,
                    "failed" => Step::Failed(Failure::Denied),
                    _ => Step::Done,
                };
                self.window(cx, |_, cx| {
                    let shown = cx.global::<Shown>().0.clone();
                    let _ = shown.update(cx, |setup, cx| {
                        setup.step = step;
                        cx.notify();
                    });
                });
            }
            "cost" => {
                let count = rest.parse().unwrap_or(200u32).max(1);
                let costs = [false, true].map(|again| {
                    let time = self.window(cx, |window, cx| {
                        let start = Instant::now();
                        for _ in 0..count {
                            if again {
                                window.refresh();
                            }
                            window.draw(cx).clear(cx);
                        }
                        start.elapsed()
                    });
                    time.unwrap_or_default().as_secs_f64() * 1_000. / f64::from(count)
                });
                let line = format!("kept {:.3} ms, laid out again {:.3} ms\n", costs[0], costs[1]);
                let _ = std::fs::write(self.file.with_extension("cost.txt"), line);
            }
            "carry" => {
                let Some(window) = self.raw(cx) else { return };
                let time = Duration::from_millis(rest.parse().unwrap_or(2_000));
                let (still, carried) =
                    (self.carry(window, false, time, cx).await, self.carry(window, true, time, cx).await);
                let lines = format!("still: {still}\ncarried: {carried}\n");
                let _ = std::fs::write(self.file.with_extension("carry.txt"), lines);
            }
            "part" => {
                self.go(place(rest), None, cx);
                let part = self.part(cx);
                let line = format!("{rest} {part}\n");
                let list = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(self.file.with_extension("parts.txt"));
                let _ = list.and_then(|mut list| std::io::Write::write_all(&mut list, line.as_bytes()));
            }
            "at" => self.wait(rest.parse().unwrap_or(0u64).saturating_sub(demo::elapsed()), cx).await,
            "wait" => self.wait(rest.parse().unwrap_or(100), cx).await,
            _ => {}
        }
        self.wait(60, cx).await;
    }
}
