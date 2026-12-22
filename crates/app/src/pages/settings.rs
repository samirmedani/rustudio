//! Choices about Rustudio itself, then what it is.

use super::confirm;
use crate::studio::{self, studio};
use crate::theme::{self, theme};
use crate::ui::{HEAVY, Icon, MEDIUM, STRONG, button, column, hint, picture, row, segments, toggle};
use crate::window;
use crate::{news, outside};
use gpui::{AnyElement, App, Context, Div, IntoElement, Render, Role, Styled, Window, div, prelude::*, px};
use rustudio_core::protocol::{AGENT, Change, Failure, Order, STARTUP, Update};
use rustudio_core::settings::{General, Language, Theme};
use rustudio_core::{t, text, tf};
use rustudio_system::shell::{self, Place};
use rustudio_system::user;
use std::path::PathBuf;

/// The website, in English and in French.
const SITE: [&str; 2] = ["https://yatofix.com/rustudio/en", "https://yatofix.com/rustudio"];
const SOURCE: &str = env!("CARGO_PKG_REPOSITORY");
/// Licences of everything Rustudio is made of, next to the program.
const LICENCES: &str = "Licences.txt";

pub struct SettingsPage {
    /// Rustudio starts with the session.
    startup: bool,
}

impl SettingsPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.observe(&studio::entity(cx), |_, _, cx| cx.notify()).detach();
        Self { startup: user::startup(STARTUP).is_some() }
    }

    fn start_with_windows(&mut self, on: bool, cx: &mut Context<Self>) {
        let agent = studio::beside(AGENT);
        match outside::set_startup(on.then_some(agent.as_path())) {
            Ok(()) => self.startup = on,
            Err(e) => window::say(Failure::from(e).message(), cx),
        }
        cx.notify();
    }
}

fn change(edit: impl FnOnce(&mut General), cx: &mut App) {
    let mut general = studio(cx).settings.general.clone();
    edit(&mut general);
    studio::change(Change::General(general), cx);
}

/// Path of a backup, which always ends the same way and replaces nothing by surprise.
fn named(path: PathBuf) -> PathBuf {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        return path;
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let names = (1..).map(|n| if n == 1 { format!("{name}.zip") } else { format!("{name} ({n}).zip") });
    names.map(|name| path.with_file_name(name)).find(|p| !p.exists()).unwrap_or(path)
}

fn save_copy(cx: &mut App) {
    let name = format!("Rustudio {}.zip", user::today());
    outside::name_file(&shell::place(Place::Documents), &name, cx, |path, cx| {
        studio::order(Order::Export(named(path).display().to_string()), cx);
    });
}

fn bring_back(window: &mut Window, cx: &mut App) {
    outside::choose_files(t("Open"), false, window, cx, |paths, window, cx| {
        let Some(path) = paths.first().map(|p| p.display().to_string()) else { return };
        confirm(
            t("Bring back this copy?"),
            t("Its profiles, sounds, shortcuts and curves take the place of those you have now."),
            t("Bring back"),
            window,
            cx,
            move |cx| studio::order(Order::Import(path.clone()), cx),
        );
    });
}

impl Render for SettingsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx);
        row().size_full().px(px(20.)).pb(px(20.)).child(
            row()
                .size_full()
                .items_stretch()
                .rounded(theme::ROUND)
                .bg(c.surface)
                .border_1()
                .border_color(c.line)
                .child(self.choices(cx))
                .child(div().w(px(1.)).h_full().flex_none().bg(c.line))
                .child(about(cx)),
        )
    }
}

fn section(name: &'static str) -> Div {
    div().px(px(22.)).pt(px(20.)).pb(px(4.)).text_size(theme::LARGE).font_weight(STRONG).child(name)
}

/// One choice: what it is, what it changes, and the way to make it.
fn line(name: &'static str, words: &'static str, control: impl IntoElement, cx: &App) -> Div {
    row()
        .flex_none()
        .min_h(px(54.))
        .mx(px(22.))
        .py(px(9.))
        .gap(px(24.))
        .border_b_1()
        .border_color(theme(cx).line)
        .child(
            column()
                .flex_1()
                .min_w_0()
                .gap(px(1.))
                .child(div().font_weight(MEDIUM).child(name))
                .when(!words.is_empty(), |el| el.child(hint(cx).child(words))),
        )
        .child(control)
}

impl SettingsPage {
    fn choices(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        const LANGUAGES: [Language; 3] = [Language::System, Language::English, Language::French];
        const THEMES: [Theme; 3] = [Theme::System, Theme::Light, Theme::Dark];
        let general = studio(cx).settings.general.clone();
        let startup = cx.listener(|page, on: &bool, _, cx| page.start_with_windows(*on, cx));
        column()
            .id("choices")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .child(section(t("Look")))
            .child(line(
                t("Language"),
                "",
                segments(
                    "language",
                    t("Language"),
                    [t("Like Windows"), "English", "Français"],
                    LANGUAGES.iter().position(|l| *l == general.language),
                )
                .on_change(|i, _, cx| change(|g| g.language = LANGUAGES[i], cx)),
                cx,
            ))
            .child(line(
                t("Colours"),
                "",
                segments(
                    "theme",
                    t("Colours"),
                    [t("Like Windows"), t("Light"), t("Dark")],
                    THEMES.iter().position(|l| *l == general.theme),
                )
                .on_change(|i, _, cx| change(|g| g.theme = THEMES[i], cx)),
                cx,
            ))
            .child(section(t("Every day")))
            .child(line(
                t("Start with Windows"),
                t("Your volumes, profiles and shortcuts are ready as soon as you open your session."),
                toggle("startup", t("Start with Windows"), self.startup)
                    .on_change(move |on, window, cx| startup(&on, window, cx)),
                cx,
            ))
            .child(line(
                t("Messages on the screen"),
                t("A few words over your programs when a shortcut changes something."),
                toggle("overlay", t("Messages on the screen"), general.overlay)
                    .on_change(|on, _, cx| change(|g| g.overlay = on, cx)),
                cx,
            ))
            .child(section(t("Your settings")))
            .child(line(
                t("Copy"),
                t("Profiles, sounds, shortcuts and curves, in a single file."),
                row()
                    .gap(px(8.))
                    .child(
                        button("import", t("Bring back a copy…"))
                            .quiet()
                            .on_click(|_, window, cx| bring_back(window, cx)),
                    )
                    .child(
                        button("export", t("Save a copy…"))
                            .icon(Icon::SAVE)
                            .on_click(|_, _, cx| save_copy(cx)),
                    ),
                cx,
            ))
            .child(line(
                t("Folder"),
                t("Your settings and your sounds are in it. Nothing is anywhere else."),
                button("folder", t("Open the folder")).icon(Icon::FOLDER).on_click(|_, _, cx| {
                    let folder = studio(cx).folder.display().to_string();
                    outside::open(&folder, cx);
                }),
                cx,
            ))
            .child(
                line(
                    t("Quit Rustudio"),
                    t(
                        "Shortcuts, profiles and sounds stop. Your volumes, your equalizer and your voice stay as they are.",
                    ),
                    button("quit", t("Quit")).icon(Icon::POWER).on_click(|_, _, cx| {
                        studio::order(Order::Quit, cx);
                        cx.quit();
                    }),
                    cx,
                )
                .border_b_0(),
            )
    }
}

/// Rustudio itself: its version, what is new, and where it comes from.
fn about(cx: &App) -> impl IntoElement + use<> {
    let c = theme(cx);
    let part = || column().flex_none().p(px(22.)).gap(px(12.));
    let wall = || div().h(px(1.)).flex_none().bg(c.line);
    column()
        .id("about")
        .w(px(332.))
        .flex_none()
        .overflow_y_scroll()
        .child(
            part()
                .child(
                    row()
                        .gap(px(16.))
                        .child(picture::logo(c.text, c.surface).w(px(42.)).h(px(46.)))
                        .child(
                            column()
                                .child(
                                    div()
                                        .text_size(theme::TITLE)
                                        .line_height(gpui::relative(1.15))
                                        .font_weight(HEAVY)
                                        .child("Rustudio"),
                                )
                                .child(
                                    div()
                                        .text_color(c.muted)
                                        .child(tf("Version {}", &[&env!("CARGO_PKG_VERSION")])),
                                ),
                        ),
                )
                .child(hint(cx).child(t(
                    "Free and open source, for good. No account, no telemetry: your voice and your sounds never leave this computer.",
                ))),
        )
        .child(wall())
        .child(part().child(update(cx)).child(
            row()
                .gap(px(14.))
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(MEDIUM).child(t("Look once a day")))
                        .child(hint(cx).child(t(
                            "The only thing Rustudio asks the internet. Nothing is installed without you.",
                        ))),
                )
                .child(
                    toggle("updates", t("Look once a day"), studio(cx).settings.general.check_updates)
                        .on_change(|on, _, cx| change(|g| g.check_updates = on, cx)),
                ),
        ))
        .child(wall())
        .child(
            column()
                .flex_none()
                .p(px(10.))
                .child(link(t("What is new in this version"), cx).on_click(|_, window, cx| {
                    news::of_this_version(false, window, cx);
                }))
                .child(page(t("Website"), SITE[usize::from(text::is_french())].to_owned(), cx))
                .child(page(t("Source code"), SOURCE.to_owned(), cx))
                .child(page(t("Report a problem"), format!("{SOURCE}/issues/new/choose"), cx))
                .child(link(t("Licences"), cx).on_click(|_, _, cx| {
                    let file = studio::beside(LICENCES);
                    let online = format!("{SOURCE}/blob/main/THIRD-PARTY-NOTICES.md");
                    let target = if file.exists() { file.display().to_string() } else { online };
                    outside::open(&target, cx);
                })),
        )
}

fn update(cx: &App) -> Div {
    let c = theme(cx);
    let update = &studio(cx).world.update;
    let words = match update {
        Update::Unknown => t("Updates").to_owned(),
        Update::Looking => t("Looking…").to_owned(),
        Update::Current => t("You have the latest version.").to_owned(),
        Update::Available(release) => tf("Rustudio {} is there.", &[&release.version]),
        Update::Downloading(part) => tf("On its way: {}", &[&text::percent(part * 100.)]),
        Update::Installing => t("Installing…").to_owned(),
        Update::Failed(failure) => failure.message(),
    };
    let mark = match update {
        Update::Current => Some((Icon::CHECKED, c.good())),
        Update::Available(_) | Update::Downloading(_) | Update::Installing => {
            Some((Icon::DOWNLOAD, c.good()))
        }
        Update::Failed(_) => Some((Icon::ALERT, c.careful())),
        _ => None,
    };
    let action: Option<AnyElement> = match update {
        Update::Available(_) => Some(
            button("offer", t("See what is new"))
                .action()
                .on_click(|_, window, cx| news::of_the_offer(window, cx))
                .into_any_element(),
        ),
        Update::Downloading(_) | Update::Installing => None,
        _ => Some(
            button("look", t("Look for an update"))
                .disabled(*update == Update::Looking)
                .on_click(|_, _, cx| studio::order(Order::LookForUpdate, cx))
                .into_any_element(),
        ),
    };
    column()
        .gap(px(12.))
        .child(
            row()
                .gap(px(9.))
                .items_start()
                .children(mark.map(|(icon, color)| icon.show(px(18.), color)))
                .child(div().flex_1().min_w_0().font_weight(STRONG).child(words)),
        )
        .children(action.map(|action| row().child(action)))
}

fn link(name: &'static str, cx: &App) -> gpui::Stateful<Div> {
    let c = theme(cx);
    row()
        .id(name)
        .h(px(34.))
        .px(px(12.))
        .rounded(theme::SOFT)
        .cursor_pointer()
        .hover(|s| s.bg(c.hover))
        .role(Role::Link)
        .aria_label(name)
        .focusable()
        .tab_stop(true)
        .focus_visible(|s| s.bg(c.hover))
        .child(div().flex_1().font_weight(MEDIUM).child(name))
        .child(Icon::NEXT.show(px(12.), c.faint))
}

/// The same towards the internet.
fn page(name: &'static str, address: String, cx: &App) -> impl IntoElement + use<> {
    link(name, cx).on_click(move |_, _, cx| outside::open(&address, cx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_backup_always_ends_the_same_way() {
        let folder = std::env::temp_dir().join(format!("rustudio-named-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(named(folder.join("Mine.ZIP")), folder.join("Mine.ZIP"));
        assert_eq!(named(folder.join("Mine 7.0")), folder.join("Mine 7.0.zip"));
        std::fs::write(folder.join("Mine.zip"), b"").unwrap();
        assert_eq!(named(folder.join("Mine")), folder.join("Mine (2).zip"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
