//! The window: title bar, page, and what comes over it.

use crate::live::{self, Layer};
use crate::pages::Page;
use crate::studio::{self, Link, Signal, studio};
use crate::theme::{self, theme};
use crate::ui::tooltip::cover;
use crate::ui::{Dropdown, Icon, Item, MEDIUM, Menu, button, column, dialog, icon_button, picture, row};
use crate::{news, place, welcome};
use gpui::{
    Animation, AnimationExt, AnyView, App, AppContext as _, Context, Entity, Global, IntoElement,
    ParentElement, Render, Role, SharedString, SpringAnimation, Styled, Window, WindowControlArea, div,
    prelude::*, px, rgb,
};
use rustudio_core::protocol::{Change, Notice, Order, Update};
use rustudio_core::{look, t, text, tf};
use rustudio_dsp::Flow;
use std::time::{Duration, Instant};

/// Height of the title bar.
const BAR: gpui::Pixels = px(48.);

/// In a narrow window, what can be said shorter is.
pub fn is_narrow(window: &Window) -> bool {
    window.viewport_size().width < px(1080.)
}

/// In a low window, explanations give way to the settings.
pub fn is_low(window: &Window) -> bool {
    window.viewport_size().height < px(690.)
}

pub struct Root {
    page: Page,
    view: AnyView,
    bar: Entity<Bar>,
    layer: Entity<Layer>,
    toasts: Vec<(usize, SharedString)>,
    shown: usize,
}

struct Shared(gpui::WeakEntity<Root>);

impl Global for Shared {}

/// Opens a page.
pub fn go(page: Page, cx: &mut App) {
    let root = cx.global::<Shared>().0.clone();
    let _ = root.update(cx, |root, cx| root.go(page, cx));
}

/// Says something for a few seconds.
pub fn say(text: impl Into<SharedString>, cx: &mut App) {
    let root = cx.global::<Shared>().0.clone();
    let _ = root.update(cx, |root, cx| root.say(text.into(), cx));
}

impl Root {
    pub fn new(page: Page, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.set_global(Shared(cx.weak_entity()));
        cx.subscribe_in(&studio::entity(cx), window, |root, _, signal, window, cx| match signal {
            Signal::Ready => root.greet(window, cx),
            Signal::Show => window.activate_window(),
            Signal::Leaving => place::keep(window, cx),
            Signal::Notice(notice) => root.say(words(notice).into(), cx),
            Signal::Restyle => window.refresh(),
        })
        .detach();
        cx.observe_window_appearance(window, |_, _, cx| {
            studio::entity(cx).update(cx, |studio, cx| studio.follow_windows(cx));
        })
        .detach();
        Self {
            page,
            view: page.open(cx),
            bar: cx.new(|cx| Bar::new(page, cx)),
            layer: cx.new(Layer::new),
            toasts: Vec::new(),
            shown: 0,
        }
    }

    fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        if page != self.page {
            live::clear(cx);
            (self.page, self.view) = (page, page.open(cx));
            self.bar.update(cx, |bar, cx| {
                bar.page = page;
                cx.notify();
            });
            cx.notify();
        }
    }

    /// The agent is there: what has to be said before anything else.
    fn greet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Update::Failed(failure) = &studio(cx).world.update {
            // The window comes back after an update that did not work.
            let words = tf("The update was not installed. {}", &[&failure.message()]);
            self.say(words.into(), cx);
        }
        let settings = &studio(cx).settings;
        if !settings.general.welcomed {
            welcome::open(window, cx);
        } else if settings.notes_read != env!("CARGO_PKG_VERSION") {
            news::of_this_version(true, window, cx);
        }
    }

    fn say(&mut self, text: SharedString, cx: &mut Context<Self>) {
        self.shown += 1;
        let number = self.shown;
        self.toasts.push((number, text));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(5)).await;
            let _ = this.update(cx, |root, cx| {
                root.toasts.retain(|(n, _)| *n != number);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

/// What the agent has to say, in words.
fn words(notice: &Notice) -> String {
    match notice {
        Notice::Failed(failure) => failure.message(),
        Notice::Repaired(0) => t("Nothing needed to be repaired.").to_owned(),
        Notice::Repaired(1) => t("One device repaired.").to_owned(),
        Notice::Repaired(count) => tf("{} devices repaired.", &[count]),
        Notice::SoundRestarted => t("The sound of Windows has started again.").to_owned(),
        Notice::Exported => t("Your settings are saved in this file.").to_owned(),
        Notice::Imported => t("Your settings are back.").to_owned(),
        Notice::Recovered => t("The settings file was damaged. The previous one is in use.").to_owned(),
    }
}

/// What every window lies on: its letters, its colours, and the tab key.
pub fn ground(cx: &App) -> gpui::Stateful<gpui::Div> {
    let c = theme(cx);
    div()
        .id("root")
        .role(Role::Application)
        .aria_label("Rustudio")
        .relative()
        .size_full()
        .overflow_hidden()
        .bg(c.window)
        .text_color(c.text)
        .font_family(theme::FONT)
        .font_features(theme::digits())
        .text_size(theme::BODY)
        .line_height(gpui::relative(1.25))
        .on_key_down(|event: &gpui::KeyDownEvent, window, cx| {
            if event.keystroke.key == "tab" {
                if event.keystroke.modifiers.shift {
                    window.focus_prev(cx)
                } else {
                    window.focus_next(cx)
                }
                cx.stop_propagation();
            }
        })
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let link = studio(cx).link;
        let full = gpui::StyleRefinement::default().size_full();
        ground(cx)
            .child(
                column()
                    .size_full()
                    .child(
                        // What moves the window and its buttons stay out of the view that is kept:
                        // GPUI forgets these places as soon as a kept view is not laid out again.
                        row()
                            .flex_none()
                            .h(BAR)
                            .window_control_area(WindowControlArea::Drag)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .child(self.bar.clone().cached(full.clone())),
                            )
                            .child(controls(window, cx)),
                    )
                    .child(div().flex_1().min_h_0().child(match link {
                        Link::Ready => self.view.clone().cached(full).into_any_element(),
                        _ => waiting(link, cx).into_any_element(),
                    })),
            )
            .children(margins())
            .when(link == Link::Ready, |el| el.child(self.layer.clone()))
            .children(dialog::layer(cx))
            .child(
                column()
                    .absolute()
                    .bottom(px(22.))
                    .w_full()
                    .items_center()
                    .gap(px(8.))
                    .children(self.toasts.iter().map(|(number, text)| toast(*number, text.clone(), cx))),
            )
    }
}

/// The empty space around the page also moves the window. Its outer edge is left to Windows, which
/// changes the size there.
fn margins() -> [gpui::Div; 3] {
    let (edge, inside) = (px(4.), px(20.));
    let strip = || div().absolute().bottom(edge).window_control_area(WindowControlArea::Drag);
    let side = || strip().top(BAR).w(inside - edge);
    [side().left(edge), side().right(edge), strip().left(inside).right(inside).h(inside - edge)]
}

fn toast(number: usize, text: SharedString, cx: &App) -> impl IntoElement {
    let c = theme(cx);
    row()
        .id(("toast", number))
        .role(Role::Status)
        .aria_label(text.clone())
        .max_w(px(560.))
        .px(px(16.))
        .py(px(10.))
        .rounded(theme::SOFT)
        .bg(c.text)
        .text_color(c.window)
        .font_weight(MEDIUM)
        .shadow(crate::ui::menu::float(cx))
        .child(text)
        .with_spring(
            ("rise", number),
            SpringAnimation::new(crate::ui::toggle::SNAP).to(1f32).from(0.),
            |el, x| el.opacity(x.clamp(0., 1.)).mt(px(14. * (1. - x))),
        )
}

/// Shown in place of the page as long as the agent does not answer.
fn waiting(link: Link, cx: &App) -> impl IntoElement {
    let c = theme(cx);
    let words = match link {
        Link::Stranger => t("Rustudio has just been updated. Close this window, then open it again."),
        _ => t("Rustudio is starting…"),
    };
    let ink = c.muted;
    let mark = div().w(px(76.)).h(px(84.));
    column()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(20.))
        .child(match link {
            Link::Waiting => mark
                .with_animation(
                    "wave",
                    Animation::new(Duration::from_millis(1_600)).repeat().with_max_fps(60.),
                    move |el, x| el.child(picture::lit(ink, picture::wave(x)).size_full()),
                )
                .into_any_element(),
            _ => mark.child(picture::logo(ink).size_full()).into_any_element(),
        })
        .child(div().text_size(theme::LARGE).text_color(c.muted).child(words))
        // The agent usually answers at once: nothing appears in that case.
        .with_animation("late", Animation::new(Duration::from_millis(900)), |el, x| {
            el.opacity((x * 3. - 1.5).clamp(0., 1.))
        })
}

/// Title bar: the pages, then what one wants at hand from any of them.
struct Bar {
    page: Page,
    /// When the mark was last set dancing, and how many times it has been.
    danced: Option<(Instant, usize)>,
}

/// How long the mark dances when the mouse comes over it.
const DANCE: Duration = Duration::from_millis(1_100);

impl Bar {
    fn new(page: Page, cx: &mut Context<Self>) -> Self {
        cx.observe(&studio::entity(cx), |_, _, cx| cx.notify()).detach();
        Self { page, danced: None }
    }

    /// The mark of Rustudio. It takes no click: the window is moved from there too.
    fn mark(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let ink = theme(cx).text;
        let mark = div().w(px(20.)).h(px(22.));
        row()
            .id("mark")
            .flex_none()
            .h_full()
            .w(px(56.))
            .justify_center()
            .on_hover(cx.listener(|bar, hovered, _, cx| {
                let count = match bar.danced {
                    Some((start, _)) if start.elapsed() < DANCE => return,
                    danced => danced.map_or(0, |(_, count)| count + 1),
                };
                if *hovered {
                    bar.danced = Some((Instant::now(), count));
                    cx.notify();
                }
            }))
            .child(match self.danced {
                Some((_, count)) => mark
                    .with_animation(
                        ("dance", count),
                        Animation::new(DANCE).with_max_fps(120.),
                        move |el, x| el.child(picture::dance(ink, x).size_full()),
                    )
                    .into_any_element(),
                None => mark.child(picture::logo(ink).size_full()).into_any_element(),
            })
    }
}

impl Render for Bar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx);
        let ready = studio(cx).link == Link::Ready;
        let narrow = is_narrow(window);
        row()
            .size_full()
            .bg(c.window)
            .child(self.mark(cx))
            .when(ready, |el| {
                el.child(
                    row()
                        .id("tabs")
                        .h_full()
                        .gap(px(2.))
                        .role(Role::TabList)
                        .children(Page::TABS.map(|page| tab(page, page == self.page, narrow, cx))),
                )
            })
            .child(div().flex_1())
            .when(ready, |el| {
                el.child(
                    row()
                        .gap(px(6.))
                        .pr(px(10.))
                        .children(update(narrow, cx))
                        .child(profiles(narrow, cx))
                        .children(microphone(narrow, cx))
                        .child(small_tab(Page::Doctor, Icon::DIAGNOSTIC, self.page, cx))
                        .child(small_tab(Page::Settings, Icon::SETTINGS, self.page, cx)),
                )
            })
    }
}

fn tab(page: Page, on: bool, narrow: bool, cx: &App) -> impl IntoElement {
    let c = theme(cx);
    let side = px(if narrow { 10. } else { 13. });
    row()
        .id(page.name())
        .relative()
        .h_full()
        .px(side)
        .occlude()
        .cursor_pointer()
        .role(Role::Tab)
        .aria_label(t(page.name()))
        .aria_selected(on)
        .focusable()
        .tab_stop(true)
        .focus_visible(|s| s.bg(c.hover))
        .text_size(theme::BODY)
        .font_weight(MEDIUM)
        .text_color(if on { c.text } else { c.muted })
        .hover(|s| s.text_color(c.text))
        .child(t(page.name()))
        .when(on, |el| {
            el.child(
                div().absolute().bottom_0().left(side).right(side).h(px(3.)).bg(c.bad()).rounded_t(px(2.)),
            )
        })
        .on_click(move |_, _, cx| go(page, cx))
}

fn small_tab(page: Page, icon: Icon, now: Page, cx: &App) -> impl IntoElement {
    let c = theme(cx);
    let lit = (page == now).then_some(c.text);
    div()
        .occlude()
        .child(icon_button(page.name(), icon, t(page.name())).lit(lit).on_click(move |_, _, cx| go(page, cx)))
}

/// A new version, until it is installed.
fn update(narrow: bool, cx: &App) -> Option<impl IntoElement> {
    let update = &studio(cx).world.update;
    let (words, hint) = match update {
        Update::Available(release) => {
            (release.version.clone(), tf("Rustudio {} is there. See what is new.", &[&release.version]))
        }
        Update::Downloading(part) => {
            (text::percent(part * 100.), t("The new version is on its way").to_owned())
        }
        Update::Installing => (t("Installing…").to_owned(), t("Rustudio is about to restart").to_owned()),
        _ => return None,
    };
    let button = if narrow && !matches!(update, Update::Downloading(_)) {
        icon_button("update", Icon::DOWNLOAD, words)
    } else {
        button("update", words).icon(Icon::DOWNLOAD)
    };
    Some(
        div().occlude().child(
            button
                .lit(Some(theme(cx).good()))
                .hint(hint)
                .on_click(|_, window, cx| news::of_the_offer(window, cx)),
        ),
    )
}

/// Name of a profile. The first one has none until the person gives it one.
pub fn profile_name(profile: &rustudio_core::settings::Profile) -> SharedString {
    if profile.name.is_empty() { t("Everyday").into() } else { profile.name.clone().into() }
}

fn profiles(narrow: bool, cx: &App) -> impl IntoElement {
    let profile = studio(cx).settings.profile();
    let (name, color) = (profile_name(profile), look::color(profile.color));
    let trigger = move |open: bool, _: &mut Window, cx: &mut App| {
        let c = theme(cx);
        row()
            .h(px(32.))
            .max_w(px(if narrow { 160. } else { 190. }))
            .pl(px(10.))
            .pr(px(9.))
            .gap(px(8.))
            .rounded(theme::SOFT)
            .bg(if open { c.hover } else { c.window })
            .hover(|s| s.bg(c.hover))
            .child(div().size(px(11.)).flex_none().rounded(px(3.)).bg(theme::plate(color)))
            .child(div().min_w_0().truncate().font_weight(MEDIUM).child(name))
            .child(Icon::DOWN.show(px(11.), c.muted))
    };
    div().occlude().child(Dropdown::new("profile", t("Profile"), trigger, |_, cx| {
        let settings = &studio(cx).settings;
        let items: Vec<Item> = settings
            .profiles
            .iter()
            .map(|p| {
                let id = p.id;
                Item::new(profile_name(p), move |_, cx| studio::change(Change::UseProfile(id), cx))
                    .color(theme::plate(look::color(p.color)))
                    .chosen(id == settings.active)
            })
            .collect();
        Menu::new()
            .items(items)
            .rule()
            .item(Item::new(t("Manage profiles…"), |_, cx| go(Page::Profiles, cx)))
    }))
}

/// The button one looks for in a hurry.
fn microphone(narrow: bool, cx: &App) -> Option<impl IntoElement> {
    let c = theme(cx);
    let world = &studio(cx).world;
    let device = world.default_device(Flow::Input)?;
    let (guid, muted) = (device.guid.clone(), device.muted);
    let (icon, words, color) = match (muted, world.waiting_for_key) {
        (true, _) => (Icon::MICROPHONE_OFF, text!("Muted"), Some(c.bad())),
        (_, true) => (Icon::MICROPHONE_OFF, text!("Waiting for the key"), Some(c.careful())),
        _ => (Icon::MICROPHONE, text!("Microphone on"), None),
    };
    let ink = color.unwrap_or(c.text);
    Some(
        row()
            .id("mute")
            .occlude()
            .h(px(32.))
            .px(px(11.))
            .gap(px(7.))
            .rounded(theme::SOFT)
            .border_1()
            .border_color(color.map_or(c.strong_line, |c| c.opacity(0.5)))
            .bg(color.map_or(c.raised, |c| c.opacity(0.18)))
            .text_color(ink)
            .font_weight(MEDIUM)
            .cursor_pointer()
            .hover(|s| s.bg(color.map_or(c.hover, |c| c.opacity(0.28))))
            .role(Role::Switch)
            .aria_label(t("Mute the microphone"))
            .aria_toggled(if muted { gpui::Toggled::True } else { gpui::Toggled::False })
            .focusable()
            .tab_stop(true)
            .focus_visible(|s| s.shadow(crate::ui::control::focus_ring(cx)))
            .child(icon.show(px(16.), ink))
            .map(|el| if narrow { el.child(cover(t(words))) } else { el.child(t(words)) })
            .on_click(move |_, _, cx| {
                studio::order(Order::DeviceMuted { guid: guid.clone(), muted: !muted }, cx);
            }),
    )
}

/// The three buttons of every window.
fn controls(window: &Window, cx: &App) -> impl IntoElement {
    let (middle, label) = if window.is_maximized() {
        (Icon::WINDOW_RESTORE, t("Restore"))
    } else {
        (Icon::WINDOW_MAXIMIZE, t("Maximize"))
    };
    row()
        .flex_none()
        .h_full()
        .child(control(Icon::WINDOW_MINIMIZE, t("Minimize"), WindowControlArea::Min, cx))
        .child(control(middle, label, WindowControlArea::Max, cx))
        .child(control(Icon::WINDOW_CLOSE, t("Close"), WindowControlArea::Close, cx))
}

/// One of them. Windows itself acts on the click.
pub fn control(icon: Icon, label: &'static str, area: WindowControlArea, cx: &App) -> impl IntoElement {
    let c = theme(cx);
    let close = area == WindowControlArea::Close;
    row()
        .id(label)
        .h_full()
        .w(px(46.))
        .justify_center()
        .occlude()
        .window_control_area(area)
        .role(Role::Button)
        .aria_label(label)
        .group(label)
        .hover(|s| s.bg(if close { rgb(0xc42b1c).into() } else { c.hover }))
        .child(
            icon.show(px(12.), c.muted)
                .group_hover(label, |s| s.text_color(if close { gpui::white() } else { c.text })),
        )
}
