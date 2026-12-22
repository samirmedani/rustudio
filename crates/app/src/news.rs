//! What changes from one version to the next: before an update, while it is on its way, then once it
//! is there.

use crate::outside;
use crate::studio::{self, studio};
use crate::theme::{self, theme};
use crate::ui::{Icon, MEDIUM, STRONG, button, column, dialog, hint, row};
use gpui::{
    App, AppContext as _, Context, Div, Hsla, IntoElement, Render, SharedString, Styled, Window, div,
    prelude::*, px,
};
use rustudio_core::look::{BRASS, RUST, STEEL, VERDIGRIS};
use rustudio_core::notes::{self, Kind, Notes, Section};
use rustudio_core::protocol::{Change, Failure, Order, Update};
use rustudio_core::release::Release;
use rustudio_core::{t, text, tf};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");
const VERSIONS: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");

struct News {
    title: SharedString,
    notes: Notes,
    /// Version that can be installed. None for the one in use.
    offer: Option<Release>,
}

fn open(title: String, text: &str, offer: Option<Release>, window: &mut Window, cx: &mut App) {
    let notes = notes::parse(text, text::is_french());
    let news = cx.new(|cx| {
        cx.observe(&studio::entity(cx), |_, _, cx| cx.notify()).detach();
        News { title: title.into(), notes, offer }
    });
    dialog::open(news, window, cx);
}

/// Shows the version that can be installed.
pub fn of_the_offer(window: &mut Window, cx: &mut App) {
    if let Some(release) = studio(cx).offer.clone() {
        let title = format!("Rustudio {}", release.version);
        open(title, &release.notes.clone(), Some(release), window, cx);
    }
}

/// Shows what the version in use has brought. `fresh` when it has just been installed.
pub fn of_this_version(fresh: bool, window: &mut Window, cx: &mut App) {
    let title =
        if fresh { tf("Rustudio {} is installed.", &[&VERSION]) } else { format!("Rustudio {VERSION}") };
    open(title, notes::section(CHANGELOG, VERSION).unwrap_or_default(), None, window, cx);
    if fresh {
        studio::change(Change::NotesRead(VERSION.to_owned()), cx);
    }
}

impl Render for News {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx);
        dialog::frame(self.title.clone(), px(560.), cx)
            .child(
                column()
                    .id("notes")
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(22.))
                    .pt(px(4.))
                    .pb(px(16.))
                    .gap(px(18.))
                    .child(
                        div()
                            .text_size(theme::LARGE)
                            .line_height(gpui::relative(1.4))
                            .text_color(c.muted)
                            .child(self.notes.lead.clone()),
                    )
                    .children(self.notes.sections.iter().map(|s| section(s, cx))),
            )
            .child(div().h(px(1.)).flex_none().bg(c.line))
            .child(self.end(cx))
    }
}

fn section(section: &Section, cx: &App) -> Div {
    let c = theme(cx);
    let (name, metal) = match section.kind {
        Kind::New => (t("New"), VERDIGRIS),
        Kind::Improved => (t("Improved"), BRASS),
        Kind::Fixed => (t("Fixed"), RUST),
        Kind::Other => (t("What changes"), STEEL),
    };
    let ink: Hsla = c.ink(metal);
    column()
        .gap(px(9.))
        .child(
            row()
                .gap(px(8.))
                .child(div().size(px(9.)).rounded(px(2.)).bg(theme::plate(metal)))
                .child(div().font_weight(STRONG).text_color(ink).child(name)),
        )
        .children(section.items.iter().map(|item| {
            column()
                .pl(px(17.))
                .gap(px(1.))
                .when(!item.title.is_empty(), |el| {
                    el.child(div().font_weight(MEDIUM).child(item.title.clone()))
                })
                .child(div().text_color(c.muted).line_height(gpui::relative(1.4)).child(item.detail.clone()))
        }))
}

/// Size of a download: « 9 MB ».
fn size(bytes: u64) -> String {
    tf("{} MB", &[&text::number(bytes as f32 / 1e6, usize::from(bytes < 9_950_000))])
}

impl News {
    /// What one can do now, and what is being done.
    fn end(&self, cx: &App) -> Div {
        let c = theme(cx);
        let close =
            |name: &'static str| button("later", name).on_click(|_, window, cx| dialog::close(window, cx));
        let bar = || dialog::buttons().justify_start().gap(px(10.));
        let words = |words: String| hint(cx).flex_1().min_w_0().pr(px(10.)).child(words);
        let Some(release) = &self.offer else {
            return bar()
                .child(
                    button("versions", t("Every version"))
                        .quiet()
                        .icon(Icon::OUTSIDE)
                        .on_click(|_, _, cx| outside::open(VERSIONS, cx)),
                )
                .child(div().flex_1())
                .child(close(t("Close")).action());
        };
        let install = |name: &'static str| {
            let version = release.version.clone();
            button("install", name)
                .action()
                .on_click(move |_, _, cx| studio::order(Order::Update(version.clone()), cx))
        };
        match &studio(cx).world.update {
            Update::Downloading(part) => bar().child(
                column()
                    .flex_1()
                    .gap(px(9.))
                    .child(
                        row()
                            .h(px(23.))
                            .child(div().flex_1().font_weight(MEDIUM).child(t("On its way from GitHub")))
                            .child(text::percent(part * 100.)),
                    )
                    .child(progress(*part, cx)),
            ),
            Update::Installing => bar().child(
                column()
                    .flex_1()
                    .gap(px(9.))
                    .child(
                        row()
                            .h(px(23.))
                            .font_weight(MEDIUM)
                            .child(t("Checked. Rustudio closes, then comes back in a moment.")),
                    )
                    .child(progress(1., cx)),
            ),
            Update::Failed(failure) => {
                let page = release.page.clone();
                bar()
                    .child(Icon::ALERT.show(px(18.), c.careful()))
                    .child(div().flex_1().min_w_0().child(failure.message()))
                    .child(button("page", t("Download page")).on_click(move |_, _, cx| {
                        outside::open(&page, cx);
                    }))
                    // Trying again would give the same file.
                    .when(*failure != Failure::Altered, |el| el.child(install(t("Try again"))))
            }
            _ => bar()
                .child(words(tf(
                    "{} from GitHub, checked, then installed in a few seconds. Your settings stay.",
                    &[&size(release.size)],
                )))
                .child(close(t("Later")))
                .child(install(t("Update"))),
        }
    }
}

fn progress(part: f32, cx: &App) -> Div {
    let c = theme(cx);
    div()
        .h(px(5.))
        .w_full()
        .rounded(px(2.5))
        .bg(c.well)
        .child(div().h_full().w(gpui::relative(part.clamp(0., 1.))).rounded(px(2.5)).bg(c.good()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_version_tells_what_it_brings_in_both_languages() {
        let text = notes::section(CHANGELOG, VERSION).expect("a section of the changelog for this version");
        for french in [true, false] {
            let notes = notes::parse(text, french);
            assert!(!notes.lead.is_empty() && !notes.sections.is_empty(), "french: {french}");
            assert!(notes.sections.iter().flat_map(|s| &s.items).all(|i| !i.title.is_empty()));
        }
        assert_ne!(notes::parse(text, true), notes::parse(text, false));
    }

    #[test]
    fn a_download_has_a_short_size() {
        assert_eq!([6_640_000, 12_400_000].map(size), ["6.6 MB", "12 MB"]);
    }
}
