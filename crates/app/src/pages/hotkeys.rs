//! Shortcuts: what each one does, and the field that catches the next keys pressed.

use crate::studio::{self, studio};
use crate::theme::{self, theme};
use crate::ui::control::focus_ring;
use crate::ui::{Icon, MEDIUM, STRONG, column, hint, icon_button, row, tooltip};
use crate::window::{self, profile_name};
use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, IntoElement, Render, SharedString, Styled,
    Window, div, prelude::*, px,
};
use rustudio_core::protocol::Change;
use rustudio_core::settings::{Action, Hotkey};
use rustudio_core::{Group, Keys, keys, look, t, text, tf};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, MAPVK_VK_TO_CHAR, MapVirtualKeyW};

/// Name of a key as it is written on the keyboard of the person.
fn key_name(code: u8) -> SharedString {
    let name = match code {
        0x20 => t("Space"),
        0x0d => t("Enter"),
        0x08 => t("Backspace"),
        0x21 => t("Page up"),
        0x22 => t("Page down"),
        0x23 => t("End"),
        0x24 => t("Home"),
        0x25 => "←",
        0x26 => "↑",
        0x27 => "→",
        0x28 => "↓",
        0x2d => t("Insert"),
        0x2e => t("Del"),
        0x04 => t("Middle button"),
        0x05 => t("Mouse 4"),
        0x06 => t("Mouse 5"),
        0xa0 => t("Left Shift"),
        0xa1 => t("Right Shift"),
        0xa2 => t("Left Ctrl"),
        0xa3 => t("Right Ctrl"),
        0xa4 => t("Left Alt"),
        0xa5 => t("Right Alt"),
        // These keys do not carry the same sign everywhere.
        0xba..=0xc0 | 0xdb..=0xe2 => {
            let sign = unsafe { MapVirtualKeyW(code.into(), MAPVK_VK_TO_CHAR) } & 0xffff;
            return match char::from_u32(sign).filter(|c| !c.is_control()) {
                Some(sign) => sign.to_uppercase().to_string().into(),
                None => keys::name(code).into(),
            };
        }
        _ => return keys::name(code).into(),
    };
    name.into()
}

/// « Ctrl », « Alt », « M ».
pub fn words(keys: Keys) -> Vec<SharedString> {
    let modifiers =
        [(keys.ctrl, "Ctrl"), (keys.alt, "Alt"), (keys.shift, t("Shift")), (keys.win, "Win")].into_iter();
    let held = modifiers.filter(|(on, _)| *on).map(|(_, name)| name.into());
    held.chain([key_name(keys.code)]).collect()
}

fn action_name(action: Action, cx: &App) -> SharedString {
    let settings = &studio(cx).settings;
    let family = |words: &'static str, group: Group| tf(words, &[&t(group.name())]).into();
    match action {
        Action::MuteVoice => t("Mute the microphone").into(),
        Action::PushToTalk => t("Hold to talk").into(),
        Action::PushToMute => t("Hold to be silent").into(),
        Action::GroupVolume(group, step) if step > 0 => family(text!("{} louder"), group),
        Action::GroupVolume(group, _) => family(text!("{} quieter"), group),
        Action::MuteGroup(group) => family(text!("Mute {}"), group),
        Action::Balance(step) if step < 0 => t("More game").into(),
        Action::Balance(_) => t("More chat").into(),
        Action::PlayPad(id) => match settings.sounds.pads.iter().find(|p| p.id == id) {
            Some(pad) => pad.name.clone().into(),
            None => t("Sound").into(),
        },
        Action::StopSounds => t("Stop all sounds").into(),
        Action::Profile(id) => match settings.profiles.iter().find(|p| p.id == id) {
            Some(profile) => profile_name(profile),
            None => t("Profile").into(),
        },
        Action::NextOutput => t("Next output").into(),
        Action::Equalizer => t("Equalizer on or off").into(),
        Action::Monitor => t("Hear myself").into(),
        Action::Open => t("Open Rustudio").into(),
    }
}

/// Gives an action its keys, or takes them away. Keys do one thing at a time: the last one asked
/// for.
fn assigned(hotkeys: &[Hotkey], action: Action, keys: Option<Keys>) -> (Vec<Hotkey>, Option<Action>) {
    let other = hotkeys.iter().find(|h| Some(h.keys) == keys && h.action != action).map(|h| h.action);
    let kept = hotkeys.iter().filter(|h| h.action != action && Some(h.keys) != keys).copied();
    (kept.chain(keys.map(|keys| Hotkey { keys, action })).collect(), other)
}

fn assign(action: Action, keys: Option<Keys>, cx: &mut App) {
    let (hotkeys, other) = assigned(&studio(cx).settings.hotkeys, action, keys);
    studio::change(Change::Hotkeys(hotkeys), cx);
    if let Some(other) = other {
        let words = tf("“{}” no longer has a shortcut: these were its keys.", &[&action_name(other, cx)]);
        window::say(words, cx);
    }
}

const ESCAPE: u8 = 0x1b;

fn is_modifier(code: u8) -> bool {
    matches!(code, 0xa0..=0xa5 | 0x5b | 0x5c)
}

/// Keys being pressed one after the other.
#[derive(Default)]
struct Catch {
    /// Already down when the choice started: the click, or the key that opened the field.
    ignored: Vec<u8>,
    modifier: Option<u8>,
}

#[derive(Debug, PartialEq)]
enum Caught {
    Nothing,
    GivenUp,
    Keys(Keys),
}

impl Catch {
    /// Follows the keys that are down. `alone`: a modifier is enough.
    fn follow(&mut self, down: &[u8], alone: bool) -> Caught {
        self.ignored.retain(|code| down.contains(code));
        let new = || down.iter().copied().filter(|code| !self.ignored.contains(code));
        let holds = |codes: [u8; 2]| down.iter().any(|code| codes.contains(code));
        if let Some(code) = new().find(|code| !is_modifier(*code)) {
            let keys = Keys {
                ctrl: holds([0xa2, 0xa3]),
                alt: holds([0xa4, 0xa5]),
                shift: holds([0xa0, 0xa1]),
                win: holds([0x5b, 0x5c]),
                code,
            };
            let plain = Keys { code: ESCAPE, ..Keys::default() };
            return if keys == plain { Caught::GivenUp } else { Caught::Keys(keys) };
        }
        let modifiers: Vec<u8> = new().collect();
        match (modifiers.as_slice(), self.modifier) {
            ([code], None) => self.modifier = Some(*code),
            ([], Some(code)) => {
                self.modifier = None;
                if alone && !matches!(code, 0x5b | 0x5c) {
                    return Caught::Keys(Keys { code, ..Keys::default() });
                }
            }
            _ => {}
        }
        Caught::Nothing
    }
}

/// Keys that are down now, without the two main buttons of the mouse nor the generic modifiers.
fn down() -> Vec<u8> {
    let is_down = |code: u8| unsafe { GetAsyncKeyState(code.into()) < 0 };
    (4..=254u8).filter(|code| !matches!(code, 0x10..=0x12) && is_down(*code)).collect()
}

/// Shortcut of an action: a click, then the keys.
pub struct KeyField {
    action: Action,
    catch: Option<Catch>,
    /// What was wrong with the keys just pressed.
    refused: bool,
}

/// Nobody hesitates that long.
const PATIENCE: Duration = Duration::from_secs(12);

impl KeyField {
    pub fn new(action: Action, cx: &mut Context<Self>) -> Self {
        cx.observe(&studio::entity(cx), |_, _, cx| cx.notify()).detach();
        Self { action, catch: None, refused: false }
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.catch = Some(Catch { ignored: down(), modifier: None });
        self.refused = false;
        cx.notify();
        let start = Instant::now();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(12)).await;
                let goes_on = this.update_in(cx, |field, window, cx| {
                    let there = window.is_window_active() && start.elapsed() < PATIENCE;
                    there && field.follow(cx)
                });
                if !goes_on.unwrap_or(false) {
                    break;
                }
            }
            let _ = this.update(cx, |field, cx| {
                (field.catch, field.refused) = (None, false);
                cx.notify();
            });
        })
        .detach();
    }

    /// Looks at the keyboard. False once the choice is made.
    fn follow(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(catch) = &mut self.catch else { return false };
        match catch.follow(&down(), self.action.is_held()) {
            Caught::Nothing => true,
            Caught::GivenUp => false,
            // Reserved alone, a letter could no longer be typed anywhere.
            Caught::Keys(keys) if keys.is_typed() && !self.action.is_held() => {
                catch.ignored = down();
                self.refused = true;
                cx.notify();
                true
            }
            Caught::Keys(keys) => {
                assign(self.action, Some(keys), cx);
                false
            }
        }
    }
}

/// A key as it looks on a keyboard.
fn cap(name: SharedString, cx: &App) -> Div {
    let c = theme(cx);
    row()
        .h(px(22.))
        .min_w(px(22.))
        .px(px(6.))
        .justify_center()
        .rounded(theme::TIGHT)
        .bg(c.raised)
        .border_1()
        .border_b_2()
        .border_color(c.strong_line)
        .text_size(theme::SMALL)
        .font_weight(MEDIUM)
        .whitespace_nowrap()
        .child(name)
}

impl Render for KeyField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx);
        let action = self.action;
        let keys = studio(cx).settings.hotkeys.iter().find(|h| h.action == action).map(|h| h.keys);
        let taken = keys.is_some_and(|k| studio(cx).world.taken.contains(&k));
        let catching = self.catch.is_some();
        let label = match keys {
            Some(keys) => format!("{}, {}", action_name(action, cx), words(keys).join(" + ")).into(),
            None => action_name(action, cx),
        };
        let inside: AnyElement = if catching {
            let words = if self.refused { t("Add Ctrl, Alt or Win") } else { t("Press the keys…") };
            let remove = icon_button("remove", Icon::DELETE, t("Remove this shortcut")).size(px(24.));
            row()
                .min_w_0()
                .px(px(4.))
                .gap(px(4.))
                .text_color(if self.refused { c.careful() } else { c.text })
                .child(div().min_w_0().child(words))
                .when(keys.is_some(), |el| {
                    el.child(remove.on_click(cx.listener(move |field, _, _, cx| {
                        field.catch = None;
                        assign(action, None, cx);
                    })))
                })
                .into_any()
        } else if let Some(keys) = keys {
            // Many keys in a narrow window take two lines.
            let caps = words(keys).into_iter().map(|name| cap(name, cx));
            row().min_w_0().flex_wrap().justify_end().gap(px(4.)).children(caps).into_any()
        } else {
            div().px(px(4.)).text_color(c.faint).child(t("Choose…")).into_any()
        };
        let ring = focus_ring(cx);
        row()
            .max_w_full()
            .min_w_0()
            .when(taken, |el| {
                el.child(
                    div()
                        .id("taken")
                        .pr(px(4.))
                        .child(Icon::WARNING.show(px(16.), c.careful()))
                        .tooltip(tooltip::tip(t("Another program already uses these keys."))),
                )
            })
            .child(
                row()
                    .id("field")
                    .min_w_0()
                    .min_h(px(32.))
                    .px(px(5.))
                    .py(px(4.))
                    .rounded(theme::SOFT)
                    .border_1()
                    .border_color(if catching { c.text } else { c.text.opacity(0.) })
                    .when(catching, |el| el.bg(c.well))
                    .when(!catching, |el| el.hover(|s| s.bg(c.hover)))
                    .cursor_pointer()
                    .role(gpui::Role::Button)
                    .aria_label(label)
                    .focusable()
                    .tab_stop(true)
                    .focus_visible(|s| s.shadow(ring))
                    // What is pressed now is for this field only.
                    .when(catching, |el| el.capture_key_down(|_, _, cx| cx.stop_propagation()))
                    .child(inside)
                    .on_click(cx.listener(|field, _, window, cx| {
                        if field.catch.is_none() {
                            field.start(window, cx);
                        }
                        cx.stop_propagation();
                    })),
            )
    }
}

/// Step of a volume, in hundredths.
const STEP: i8 = 5;

pub struct Hotkeys {
    fields: HashMap<String, Entity<KeyField>>,
}

impl Hotkeys {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.observe(&studio::entity(cx), |_, _, cx| cx.notify()).detach();
        Self { fields: HashMap::new() }
    }

    fn field(&mut self, action: Action, cx: &mut Context<Self>) -> Entity<KeyField> {
        self.fields
            .entry(format!("{action:?}"))
            .or_insert_with(|| cx.new(|cx| KeyField::new(action, cx)))
            .clone()
    }

    /// Action, a few words about it when its name is not enough, then its keys.
    fn line(&mut self, action: Action, words: Option<&'static str>, cx: &mut Context<Self>) -> Div {
        let c = theme(cx);
        let field = self.field(action, cx);
        let color = match action {
            Action::Profile(id) => {
                studio(cx).settings.profiles.iter().find(|p| p.id == id).map(|p| look::color(p.color))
            }
            Action::PlayPad(id) => {
                studio(cx).settings.sounds.pads.iter().find(|p| p.id == id).map(|p| look::color(p.color))
            }
            _ => None,
        };
        row()
            .min_h(px(if words.is_some() { 48. } else { 38. }))
            .gap(px(10.))
            .border_b_1()
            .border_color(c.line)
            .children(
                color.map(|color| div().size(px(11.)).flex_none().rounded(px(3.)).bg(theme::plate(color))),
            )
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(action_name(action, cx)))
                    .children(words.map(|words| hint(cx).truncate().child(words))),
            )
            .child(field)
    }

    /// One line per family of programs, with a column for each thing one can do to it.
    fn families(&mut self, cx: &mut Context<Self>) -> Div {
        let c = theme(cx);
        let first = || row().flex_none().w(px(80.)).gap(px(9.));
        let other = || row().flex_1().flex_basis(px(0.)).min_w_0().justify_end();
        let names = [t("Quieter"), t("Louder"), t("Mute")];
        let head = row()
            .h(px(28.))
            .text_size(theme::SMALL)
            .text_color(c.muted)
            .child(first())
            .children(names.map(|name| other().pr(px(9.)).child(name)));
        let lines: Vec<Div> = Group::ALL
            .into_iter()
            .map(|group| {
                let actions = [
                    Action::GroupVolume(group, -STEP),
                    Action::GroupVolume(group, STEP),
                    Action::MuteGroup(group),
                ];
                let fields = actions.map(|action| other().child(self.field(action, cx)));
                row()
                    .min_h(px(38.))
                    .border_b_1()
                    .border_color(c.line)
                    .child(
                        first()
                            .child(super::console::group_icon(group).show(px(17.), c.ink(look::group(group))))
                            .child(t(group.name())),
                    )
                    .children(fields)
            })
            .collect();
        column().child(head).children(lines)
    }
}

fn part(name: &'static str) -> Div {
    column().child(div().pb(px(4.)).text_size(theme::LARGE).font_weight(STRONG).child(name))
}

impl Render for Hotkeys {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx);
        let settings = &studio(cx).settings;
        let profiles: Vec<u32> = settings.profiles.iter().map(|p| p.id).collect();
        let has_shortcut = |id: u32| settings.hotkeys.iter().any(|h| h.action == Action::PlayPad(id));
        let pads: Vec<u32> =
            settings.sounds.pads.iter().map(|p| p.id).filter(|id| has_shortcut(*id)).collect();
        let voice = part(t("Microphone"))
            .child(self.line(Action::MuteVoice, None, cx))
            .child(self.line(
                Action::PushToTalk,
                Some(t("The microphone stays closed the rest of the time.")),
                cx,
            ))
            .child(self.line(Action::PushToMute, Some(t("To cough, or to answer the door.")), cx))
            .child(self.line(Action::Monitor, None, cx));
        let output = part(t("Output"))
            .child(self.line(
                Action::NextOutput,
                Some(t("Headphones, speakers… in the order of your list.")),
                cx,
            ))
            .child(self.line(Action::Equalizer, None, cx));
        let window = part(t("Window")).child(self.line(Action::Open, None, cx));
        let mixer = part(t("Mixer"))
            .child(self.families(cx))
            .child(self.line(Action::Balance(-10), None, cx))
            .child(self.line(Action::Balance(10), None, cx));
        let profiles: Vec<Div> =
            profiles.into_iter().map(|id| self.line(Action::Profile(id), None, cx)).collect();
        let pads: Vec<Div> = pads.into_iter().map(|id| self.line(Action::PlayPad(id), None, cx)).collect();
        let sounds = part(t("Sounds"))
            .child(self.line(Action::StopSounds, None, cx))
            .children(pads)
            .child(hint(cx).pt(px(8.)).child(t("To give a sound its own shortcut, right-click on its pad.")));
        let side = || column().flex_1().flex_basis(px(0.)).min_w_0().gap(px(26.)).px(px(24.)).py(px(20.));
        div().size_full().px(px(20.)).pb(px(20.)).child(
            div()
                .id("shortcuts")
                .size_full()
                .rounded(theme::ROUND)
                .bg(c.surface)
                .border_1()
                .border_color(c.line)
                .overflow_y_scroll()
                .child(
                    row()
                        .min_h_full()
                        .items_stretch()
                        .child(
                            side().child(voice).child(output).child(part(t("Profiles")).children(profiles)),
                        )
                        .child(
                            side().border_l_1().border_color(c.line).child(mixer).child(sounds).child(window),
                        ),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::sounds::color_name;
    use super::*;

    const CTRL: u8 = 0xa2;
    const RIGHT_ALT: u8 = 0xa5;

    #[test]
    fn a_shortcut_is_what_is_held_when_the_key_comes() {
        let mut catch = Catch { ignored: vec![b'\r'], modifier: None };
        assert_eq!(catch.follow(b"\r", false), Caught::Nothing, "the key that opened the field");
        assert_eq!(catch.follow(&[], false), Caught::Nothing);
        assert_eq!(catch.follow(&[CTRL], false), Caught::Nothing);
        assert_eq!(catch.follow(&[CTRL, b'M'], false), Caught::Keys("Ctrl+M".parse().unwrap()));
        assert_eq!(Catch::default().follow(&[0x05], false), Caught::Keys("Mouse4".parse().unwrap()));
        assert_eq!(Catch::default().follow(&[ESCAPE], false), Caught::GivenUp);
    }

    #[test]
    fn a_modifier_alone_only_serves_what_is_held() {
        for (alone, wanted) in [(true, Caught::Keys("RightAlt".parse().unwrap())), (false, Caught::Nothing)] {
            let mut catch = Catch::default();
            assert_eq!(catch.follow(&[RIGHT_ALT], alone), Caught::Nothing);
            assert_eq!(catch.follow(&[], alone), wanted);
        }
    }

    #[test]
    fn keys_do_one_thing_at_a_time() {
        let keys: Keys = "Ctrl+F9".parse().unwrap();
        let (one, other) = assigned(&[], Action::MuteVoice, Some(keys));
        assert_eq!((one.len(), other), (1, None));
        let (two, other) = assigned(&one, Action::Monitor, Some(keys));
        assert_eq!(
            (two.as_slice(), other),
            ([Hotkey { keys, action: Action::Monitor }].as_slice(), Some(Action::MuteVoice))
        );
        assert!(assigned(&two, Action::Monitor, None).0.is_empty());
    }

    #[test]
    fn every_colour_has_a_name() {
        assert_ne!(color_name(0), color_name(look::PALETTE.len() - 1));
    }
}
