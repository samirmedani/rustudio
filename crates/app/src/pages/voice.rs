//! The microphone: the voice as it goes by, its style, and the pieces its sound goes through.

mod simple;

use super::console::{device_menu, form_icon};
use super::guide::Guide;
use crate::live::{self, Live, Side, Tape, live};
use crate::outside;
use crate::playback::Playback;
use crate::studio::{self, studio};
use crate::theme::{self, theme};
use crate::ui::button::Button;
use crate::ui::equalizer::Shown;
use crate::ui::{
    Dropdown, Equalizer, HEAVY, Icon, Item, MEDIUM, Menu, Range, STRONG, button, column, dial, graph, hint,
    icon_button, row, segments, slider, toggle, tooltip,
};
use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Entity, Hsla, IntoElement, Pixels, Render,
    SharedString, Styled, Window, canvas, div, fill, point, prelude::*, px, size,
};
use rustudio_core::protocol::{Change, Device, Effect, Order};
use rustudio_core::settings::{General, Monitor, Voice};
use rustudio_core::{look, presets, t, text, tf};
use rustudio_dsp::{Flow, Source, VoiceMeters, VoiceParams, can_be_precise, gain_to_db};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Longest try, in seconds.
const TRY: f32 = 15.;
/// Width kept for the measure of the voice, beside the styles.
const MEASURE: Pixels = px(156.);

/// Pieces of the chain, in the order the voice goes through them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Gain,
    LowCut,
    Noise,
    Gate,
    Tone,
    Hiss,
    Compressor,
    Leveler,
    Output,
}

impl Part {
    const ALL: [Self; 9] = [
        Self::Gain,
        Self::LowCut,
        Self::Noise,
        Self::Gate,
        Self::Tone,
        Self::Hiss,
        Self::Compressor,
        Self::Leveler,
        Self::Output,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Gain => text!("Gain"),
            Self::LowCut => text!("Low cut"),
            Self::Noise => text!("Noise"),
            Self::Gate => text!("Gate"),
            Self::Tone => text!("Tone"),
            Self::Hiss => text!("De-esser"),
            Self::Compressor => text!("Compressor"),
            Self::Leveler => text!("Steady level"),
            Self::Output => text!("Output level"),
        }
    }

    fn words(self) -> &'static str {
        match self {
            Self::Gain => text!("Brings your voice to the right level before everything else."),
            Self::LowCut => text!("Removes what lies under the voice: rumble, knocks on the desk, breath."),
            Self::Noise => {
                text!("Keeps the voice and removes the rest: fan, keyboard, street, other voices far away.")
            }
            Self::Gate => text!(
                "Lowers the microphone when nobody speaks. The two lines on the voice show its threshold."
            ),
            Self::Tone => text!("The colour of the voice."),
            Self::Hiss => text!("Softens “s” and “sh” when they hurt, and only then."),
            Self::Compressor => text!("Brings loud and quiet words closer: the voice stays present."),
            Self::Leveler => {
                text!("Keeps the same loudness from one sentence to the next, even when you move.")
            }
            Self::Output => text!("Last volume. The limiter holds back the shouts before they saturate."),
        }
    }

    /// Setting of the knob in the rack, except for the tone.
    fn value(self, p: &VoiceParams) -> f32 {
        match self {
            Self::Gain => p.gain,
            Self::LowCut => p.low_cut.max(LOW_CUT.value(0.)),
            Self::Noise => p.denoise,
            Self::Gate => p.gate.threshold,
            Self::Tone => 0.,
            Self::Hiss => p.deesser,
            Self::Compressor => p.compressor.threshold,
            Self::Leveler => p.leveler.target,
            Self::Output => p.output,
        }
    }

    fn turn(self, p: &mut VoiceParams, value: f32) {
        match self {
            Self::Gain => p.gain = value,
            Self::LowCut => p.low_cut = value,
            Self::Noise => p.denoise = value,
            Self::Gate => p.gate.threshold = value,
            Self::Tone => {}
            Self::Hiss => p.deesser = value,
            Self::Compressor => p.compressor.threshold = value,
            Self::Leveler => p.leveler.target = value,
            Self::Output => p.output = value,
        }
    }

    /// Range of the knob, and value a double click returns to.
    fn range(self) -> (Range, f32) {
        match self {
            Self::Gain => (Range::new(-24., 36., 0.5), 0.),
            Self::LowCut => (LOW_CUT, 80.),
            Self::Noise => (Range::new(0., 100., 1.), 60.),
            Self::Gate => (Range::new(-80., -10., 1.), -46.),
            Self::Hiss => (Range::new(0., 100., 1.), 30.),
            Self::Compressor => (Range::new(-60., 0., 1.), -22.),
            Self::Leveler => (Range::new(-36., -10., 1.), -19.),
            Self::Tone | Self::Output => (Range::new(-24., 24., 0.5), 0.),
        }
    }

    fn show(self) -> fn(f32) -> String {
        match self {
            Self::Gain | Self::Output | Self::Tone => text::gain,
            Self::LowCut => text::hertz,
            Self::Noise | Self::Hiss => text::percent,
            Self::Gate | Self::Compressor | Self::Leveler => text::level,
        }
    }

    /// Whether the piece works, or nothing for those that always do.
    fn is_on(self, p: &VoiceParams) -> Option<bool> {
        match self {
            Self::Gain | Self::Tone | Self::Output => None,
            Self::LowCut => Some(p.low_cut > 0.),
            Self::Noise => Some(p.denoise > 0.),
            Self::Gate => Some(p.gate.on),
            Self::Hiss => Some(p.deesser > 0.),
            Self::Compressor => Some(p.compressor.on),
            Self::Leveler => Some(p.leveler.on),
        }
    }

    /// `strength`: what those that stop at zero had before.
    fn switch(self, p: &mut VoiceParams, on: bool, strength: f32) {
        match self {
            Self::Gain | Self::Tone | Self::Output => {}
            Self::Gate => p.gate.on = on,
            Self::Compressor => p.compressor.on = on,
            Self::Leveler => p.leveler.on = on,
            Self::LowCut | Self::Noise | Self::Hiss => self.turn(p, if on { strength } else { 0. }),
        }
    }

    /// What the piece is taking away at this moment, in decibels.
    fn work(self, m: &VoiceMeters) -> f32 {
        match self {
            Self::Gate => m.gate,
            Self::Hiss => m.deesser,
            Self::Compressor => m.compressor,
            Self::Leveler => m.leveler.abs(),
            Self::Output => m.limiter,
            _ => 0.,
        }
    }
}

const LOW_CUT: Range = Range::log(20., 400.);

/// Where a try stands.
enum Trial {
    Idle,
    Recording(Instant),
    Playing(Side, Playback),
}

pub struct VoicePage {
    /// Microphone shown. The current one, until another is chosen.
    chosen: Option<String>,
    part: Part,
    /// Strength of the pieces switched off since the page is open.
    strengths: HashMap<Part, f32>,
    equalizer: Option<(String, Entity<Equalizer>)>,
    guide: Option<Entity<Guide>>,
    trial: Trial,
    tape: Option<Tape>,
    /// Bluetooth headset one has agreed to put in call quality.
    agreed: Option<String>,
}

impl VoicePage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.observe(&studio::entity(cx), |page, _, cx| {
            page.listen(cx);
            cx.notify();
        })
        .detach();
        let mut page = Self {
            chosen: None,
            part: Part::Noise,
            strengths: HashMap::new(),
            equalizer: None,
            guide: None,
            trial: Trial::Idle,
            tape: None,
            agreed: None,
        };
        page.listen(cx);
        if cx.has_global::<GuideWanted>() {
            cx.remove_global::<GuideWanted>();
            page.measure(cx);
        }
        page
    }

    /// Starts the guided setup of the microphone shown.
    fn measure(&mut self, cx: &mut Context<Self>) {
        let Some(device) = self.device(cx) else { return };
        let guide = cx.new(|_| Guide::new(device.guid));
        cx.subscribe(&guide, |page, _, _: &super::guide::Over, cx| {
            page.guide = None;
            cx.notify();
        })
        .detach();
        (self.trial, self.guide) = (Trial::Idle, Some(guide));
        cx.notify();
    }

    fn device(&self, cx: &App) -> Option<Device> {
        let world = &studio(cx).world;
        let chosen = self.chosen.as_deref().and_then(|guid| world.device(guid));
        chosen.or_else(|| world.default_device(Flow::Input)).cloned()
    }

    /// Whether the microphone may be opened: a Bluetooth one changes the sound of its headset.
    fn may_listen(&self, device: &Device) -> bool {
        !device.bluetooth || self.agreed.as_ref() == Some(&device.guid)
    }

    fn listen(&self, cx: &App) {
        let device = self.device(cx).filter(|d| self.may_listen(d) && !studio(cx).world.microphone_denied);
        live::open(device.map(|d| d.guid).as_deref(), cx);
    }

    fn equalizer(&mut self, guid: &str, cx: &mut Context<Self>) -> Entity<Equalizer> {
        if let Some((known, equalizer)) = &self.equalizer
            && known == guid
        {
            return equalizer.clone();
        }
        let equalizer = cx.new(|cx| {
            cx.observe(&studio::entity(cx), |_, _, cx| cx.notify()).detach();
            let (reading, writing) = (guid.to_owned(), guid.to_owned());
            let read = move |cx: &App| {
                let params = studio(cx).settings.voice(&reading).params;
                Shown { bands: params.eq.to_vec(), correction: Vec::new(), on: params.on }
            };
            let write = move |bands: Vec<rustudio_dsp::Band>, cx: &mut App| {
                adjust(&writing, cx, |p| p.eq.iter_mut().zip(bands).for_each(|(old, new)| *old = new));
            };
            Equalizer::new(Flow::Input, guid, None, read, write)
        });
        self.equalizer = Some((guid.to_owned(), equalizer.clone()));
        equalizer
    }
}

/// The page has to open on the guided setup.
struct GuideWanted;

impl gpui::Global for GuideWanted {}

pub fn open_guide(cx: &mut App) {
    cx.set_global(GuideWanted);
    crate::window::go(super::Page::Voice, cx);
}

/// Changes a setting of the chain: the voice is no longer the ready-made one.
fn adjust(guid: &str, cx: &mut App, edit: impl FnOnce(&mut VoiceParams)) {
    studio::edit_voice(guid, cx, |voice| {
        edit(&mut voice.params);
        voice.preset = None;
    });
}

/// Gives a microphone a ready-made voice, and turns it on.
pub fn choose(guid: &str, style: &presets::VoiceStyle, cx: &mut App) {
    studio::edit_voice(guid, cx, |voice| {
        voice.params = presets::voice(style, voice.calibration.as_ref(), &voice.params);
        voice.preset = Some(style.key.to_owned());
    });
    studio::switch_voice(guid, true, cx);
}

impl Render for VoicePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx);
        let frame = column()
            .id("voice")
            .size_full()
            .rounded(theme::ROUND)
            .bg(c.surface)
            .border_1()
            .border_color(c.line)
            .overflow_y_scroll();
        let inside = match self.device(cx) {
            None => frame.child(div().p(px(22.)).text_color(c.muted).child(t("No microphone is connected."))),
            Some(device) => {
                let voice = studio(cx).settings.voice(&device.guid);
                let expert = studio(cx).settings.general.expert == Some(true);
                let frame = frame
                    .child(self.top(&device, &voice, expert, cx))
                    .children(super::trouble(&device, cx))
                    .children(refused(cx));
                match self.guide.clone() {
                    Some(guide) => frame.child(self.ribbon(&device, &voice, cx)).child(guide),
                    None if !expert => frame.child(self.simple(&device, &voice, window, cx)),
                    None => frame
                        .child(self.ribbon(&device, &voice, cx))
                        .child(self.styles(&device, &voice, window, cx))
                        .child(self.rack(&device, &voice, cx))
                        .child(self.details(&device, &voice, cx)),
                }
            }
        };
        div().size_full().px(px(20.)).pb(px(20.)).child(inside)
    }
}

/// Windows keeps the microphone from every desktop program.
fn refused(cx: &App) -> Option<impl IntoElement + use<>> {
    let c = theme(cx);
    studio(cx).world.microphone_denied.then(|| {
        row()
            .flex_none()
            .px(px(18.))
            .py(px(8.))
            .gap(px(10.))
            .bg(c.careful().opacity(0.14))
            .child(Icon::WARNING.show(px(16.), c.careful()))
            .child(div().flex_1().child(t("Windows does not let programs use the microphone.")))
            .child(button("privacy", t("Open the Windows settings")).on_click(|_, _, cx| {
                outside::open("ms-settings:privacy-microphone", cx);
            }))
    })
}

impl VoicePage {
    fn top(
        &self,
        device: &Device,
        voice: &Voice,
        expert: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = theme(cx);
        let settings = &studio(cx).settings;
        let on = voice.params.on && studio(cx).has_effect(&device.guid);
        let heard = studio(cx).world.monitor.as_ref().filter(|m| m.guid == device.guid);
        let (listened, delay) = (heard.is_some(), heard.map(|m| m.delay));
        let volume = settings.monitor.volume;
        let (icon, name, detail) = (form_icon(device), device.name.clone(), device.detail.clone());
        let trigger = move |open: bool, _: &mut Window, cx: &mut App| {
            let c = theme(cx);
            row()
                .h(px(36.))
                .px(px(9.))
                .gap(px(9.))
                .rounded(theme::SOFT)
                .when(open, |el| el.bg(c.hover))
                .hover(|s| s.bg(c.hover))
                .child(icon.show(px(18.), c.text))
                .child(div().text_size(theme::LARGE).font_weight(STRONG).truncate().child(name))
                .child(hint(cx).truncate().child(detail))
                .child(Icon::DOWN.show(px(11.), c.muted))
        };
        let (switched, monitored) = (device.guid.clone(), device.guid.clone());
        row()
            .flex_none()
            .h(px(56.))
            .pl(px(9.))
            .pr(px(18.))
            .gap(px(14.))
            .child(Dropdown::new("microphone", t("Microphone in use"), trigger, |_, cx| {
                device_menu(Flow::Input, cx)
            }))
            .child(div().flex_1())
            .child(
                segments("view", t("Settings shown"), [t("Simple"), t("Expert")], Some(usize::from(expert)))
                    .on_change(|i, _, cx| {
                        let general = studio(cx).settings.general.clone();
                        studio::change(Change::General(General { expert: Some(i == 1), ..general }), cx);
                    }),
            )
            .when(listened, |el| {
                el.child(
                    row().gap(px(8.)).child(Icon::HEADPHONES.show(px(16.), c.muted)).child(
                        slider("own volume", t("Volume of your own voice"), volume, 0., c.text)
                            .w(px(110.))
                            .on_change(|volume, _, cx| {
                                studio::change(Change::Monitor(Monitor { volume }), cx);
                            }),
                    ),
                )
            })
            .child(
                row()
                    .gap(px(10.))
                    .child(div().text_color(c.muted).child(match delay.filter(|d| *d > 0.) {
                        Some(delay) => tf("Hear myself · {}", &[&text::duration(delay)]),
                        None => t("Hear myself").to_owned(),
                    }))
                    .child(
                        toggle("monitor", t("Hear myself"), listened)
                            .hint(t("Hear your own microphone in your headphones."))
                            .on_change(move |on, _, cx| {
                                studio::order(Order::Monitor(on.then(|| monitored.clone())), cx);
                            }),
                    ),
            )
            .child(super::wall(px(24.), cx))
            .child(
                row().gap(px(10.)).child(div().font_weight(MEDIUM).child(super::state(device, on))).child(
                    toggle("voice", t("Processing of this microphone"), on)
                        .disabled(device.effect == Effect::Busy)
                        .hint(t("Turns everything below on or off, to compare."))
                        .on_change(move |on, _, cx| studio::switch_voice(&switched, on, cx)),
                ),
            )
    }

    /// The voice as it goes by, and the try.
    fn ribbon(&self, device: &Device, voice: &Voice, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme(cx);
        let guid = device.guid.clone();
        // In a low window, it gives way before the settings.
        let band = row().h(px(116.)).min_h(px(66.)).items_stretch().bg(c.well);
        if !self.may_listen(device) {
            return band.child(
                row()
                    .size_full()
                    .justify_center()
                    .gap(px(16.))
                    .child(hint(cx).w(px(380.)).child(t(
                        "While its microphone is open, a Bluetooth headset plays everything in phone quality.",
                    )))
                    .child(button("agree", t("Try this microphone")).on_click(cx.listener(
                        move |page, _, _, cx| {
                            page.agreed = Some(guid.clone());
                            page.listen(cx);
                            cx.notify();
                        },
                    ))),
            );
        }
        let threshold = (voice.params.on && voice.params.gate.on).then_some(voice.params.gate.threshold);
        band.child(graph::voice(guid.clone(), threshold).flex_1()).child(
            column()
                .flex_none()
                .w(px(232.))
                .bg(c.surface)
                .border_l_1()
                .border_color(c.line)
                .justify_center()
                .gap(px(9.))
                .px(px(14.))
                .child(
                    live(move |bounds, live, window, cx| verdict(bounds, live, &guid, window, cx))
                        .h(px(18.))
                        .w_full(),
                )
                // The guided setup records on its own.
                .children(self.guide.is_none().then(|| self.trial(device, cx))),
        )
    }

    /// Records a few words, then plays them without and with the processing.
    fn trial(&self, device: &Device, cx: &mut Context<Self>) -> gpui::Div {
        let c = theme(cx);
        let guid = device.guid.clone();
        let playing = |side| matches!(&self.trial, Trial::Playing(now, _) if *now == side);
        let block = row().gap(px(6.));
        if let Trial::Recording(start) = &self.trial {
            let seconds = text::number(start.elapsed().as_secs_f32(), 0);
            return block.child(
                button("stop", tf("Stop · {} s", &[&seconds]))
                    .flex_1()
                    .icon(Icon::STOP)
                    .lit(Some(c.bad()))
                    .on_click(cx.listener(|page, _, _, cx| page.stop(cx))),
            );
        }
        let record = |button: Button| {
            button.icon(Icon::RECORD).on_click(cx.listener(move |page, _, _, cx| page.start(&guid, cx)))
        };
        if self.tape.is_none() {
            let words = t("Say a few words, then listen to them before and after the processing.");
            return block.child(record(button("record", t("Record a try")).flex_1().hint(words)));
        }
        let side = |id: &'static str, name: &'static str, side: Side| {
            let on = playing(side);
            button(id, name)
                .flex_1()
                .px(px(8.))
                .icon(if on { Icon::STOP } else { Icon::PLAY })
                .lit(on.then_some(c.text))
                .on_click(cx.listener(move |page, _, _, cx| page.play(side, cx)))
        };
        block
            .child(side("before", t("Before"), Side::Before))
            .child(side("after", t("After"), Side::After))
            .child(record(icon_button("record", Icon::RECORD, t("Record another try"))))
    }

    fn start(&mut self, guid: &str, cx: &mut Context<Self>) {
        self.tape = None;
        live::record(Some(guid), cx);
        self.trial = Trial::Recording(Instant::now());
        self.tick(cx);
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.trial = Trial::Idle;
        self.tape = live::record(None, cx).filter(|tape| tape.before.len() > tape.rate as usize / 2);
        cx.notify();
    }

    fn play(&mut self, side: Side, cx: &mut Context<Self>) {
        let again = matches!(&self.trial, Trial::Playing(now, _) if *now == side);
        self.trial = match &self.tape {
            Some(tape) if !again => {
                let sound = if side == Side::Before { &tape.before } else { &tape.after };
                let sound = sound.iter().map(|x| [x.clamp(-1., 1.); 2]).collect();
                Trial::Playing(side, Playback::new(sound, tape.rate, None))
            }
            _ => Trial::Idle,
        };
        self.tick(cx);
    }

    /// Follows the try until it ends.
    fn tick(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(120)).await;
                let goes_on = this.update(cx, |page, cx| {
                    match &page.trial {
                        Trial::Idle => return false,
                        Trial::Recording(start) if start.elapsed().as_secs_f32() > TRY => page.stop(cx),
                        Trial::Recording(_) => {}
                        Trial::Playing(_, playback) if playback.is_over() => page.trial = Trial::Idle,
                        Trial::Playing(..) => return true,
                    }
                    cx.notify();
                    !matches!(page.trial, Trial::Idle)
                });
                if !goes_on.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }
}

/// Highest level of the voice over the last two seconds, once processed.
fn loudest(live: &mut Live, guid: &str) -> f32 {
    gain_to_db(live.ribbon(guid).columns.iter().rev().take(100).fold(0f32, |top, c| top.max(c[1])))
}

/// Says in words whether the voice comes at the right level.
pub fn verdict(bounds: Bounds<Pixels>, live: &mut Live, guid: &str, window: &mut Window, cx: &mut App) {
    let c = theme(cx);
    let (words, color) = match loudest(live, guid) {
        db if db < -48. => (t("Nobody speaks"), c.faint),
        db if db < -30. => (t("Too quiet"), c.careful()),
        db if db > -0.9 => (t("Too loud"), c.bad()),
        _ => (t("Good level"), c.good()),
    };
    let at = bounds.origin;
    let dot = Bounds::new(point(at.x + px(1.), at.y + px(5.)), size(px(8.), px(8.)));
    window.paint_quad(fill(dot, color).corner_radii(px(4.)));
    graph::words(words, point(at.x + px(17.), at.y), theme::BODY, c.text, window, cx);
}

impl VoicePage {
    /// The voices to choose from: those that are ready, then one's own.
    fn tiles(&self, device: &Device, voice: &Voice, width: Pixels, low: bool, cx: &App) -> Vec<AnyElement> {
        // The simple page has room for real cards.
        let card = (studio(cx).settings.general.expert != Some(true)).then_some(theme(cx).raised);
        let settings = &studio(cx).settings;
        let now = voice.preset.clone().filter(|_| voice.params.on && studio(cx).has_effect(&device.guid));
        let ready = presets::VOICES.iter().map(|style| {
            let guid = device.guid.clone();
            let chosen = now.as_deref() == Some(style.key);
            tile(style.key.into(), t(style.name).into(), Some(t(style.hint)), low, chosen, cx)
                .w(width)
                .when_some(card.filter(|_| !chosen), |el, card| el.bg(card))
                .on_click(move |_, _, cx| choose(&guid, style, cx))
                .into_any_element()
        });
        let own = settings.voices.iter().map(|(name, params)| {
            let (guid, name, params) = (device.guid.clone(), name.clone(), *params);
            let chosen = now.as_ref() == Some(&name);
            tile(name.clone().into(), name.clone().into(), None, low, chosen, cx)
                .w(width)
                .when_some(card.filter(|_| !chosen), |el, card| el.bg(card))
                .on_click(move |_, _, cx| {
                    studio::edit_voice(&guid, cx, |voice| {
                        (voice.params, voice.preset) = (params, Some(name.clone()));
                    });
                    studio::switch_voice(&guid, true, cx);
                })
                .into_any_element()
        });
        ready.chain(own).collect()
    }

    fn styles(
        &self,
        device: &Device,
        voice: &Voice,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = theme(cx);
        // Those that are ready hold in one line.
        let count = presets::VOICES.len() as f32;
        let line = window.viewport_size().width - px(42. + 24. + 10.) - MEASURE;
        let width = ((line - px(4.) * (count - 1.)) / count).clamp(px(104.), px(180.)).floor();
        let tiles = self.tiles(device, voice, width, crate::window::is_low(window), cx);
        let measured = voice.calibration.is_some();
        let measure = button("measure", if measured { t("Measure again") } else { t("Measure my voice") })
            .icon(Icon::GUIDE)
            .hint(t("Fifteen seconds to adapt every style to your voice, your microphone and your room."))
            .on_click(cx.listener(|page, _, _, cx| page.measure(cx)));
        row()
            .flex_none()
            .items_start()
            .px(px(12.))
            .py(px(12.))
            .gap(px(10.))
            .border_b_1()
            .border_color(c.line)
            .child(row().flex_1().flex_wrap().items_stretch().gap(px(4.)).children(tiles))
            .child(
                column()
                    .flex_none()
                    .w(MEASURE)
                    .items_end()
                    .gap(px(4.))
                    .child(if measured { measure } else { measure.action() })
                    .child(self.more(device, voice, cx)),
            )
    }

    /// What one does with a voice once it is made.
    fn more(&self, device: &Device, voice: &Voice, cx: &App) -> impl IntoElement + use<> {
        let c = theme(cx);
        let trigger = move |open: bool, _: &mut Window, _: &mut App| {
            row()
                .h(px(28.))
                .px(px(10.))
                .gap(px(6.))
                .rounded(theme::SOFT)
                .text_color(c.muted)
                .when(open, |el| el.bg(c.hover))
                .hover(|s| s.bg(c.hover).text_color(c.text))
                .child(t("My voices"))
                .child(Icon::DOWN.show(px(11.), c.muted))
        };
        let guid = device.guid.clone();
        let (params, preset) = (voice.params, voice.preset.clone());
        Dropdown::new("voices", t("My voices"), trigger, move |_, cx| {
            let guid = guid.clone();
            let mut menu = Menu::new().item(
                Item::new(t("Save this voice…"), move |window, cx| {
                    let guid = guid.clone();
                    let title = t("Save this voice");
                    super::ask_name(title, t("Name of the voice"), "", window, cx, move |name, cx| {
                        let params = Some(Box::new(params));
                        studio::change(Change::SaveVoice { name: name.clone(), params }, cx);
                        studio::edit_voice(&guid, cx, |voice| voice.preset = Some(name));
                    });
                })
                .icon(Icon::SAVE),
            );
            let own = preset.clone().filter(|name| studio(cx).settings.voices.contains_key(name));
            if let Some(name) = own {
                menu = menu.rule().item(
                    Item::new(tf("Delete “{}”", &[&name]), move |_, cx| {
                        studio::change(Change::SaveVoice { name: name.clone(), params: None }, cx);
                    })
                    .icon(Icon::DELETE)
                    .danger(),
                );
            }
            menu
        })
    }

    /// The pieces side by side, as in a rack.
    fn rack(&self, device: &Device, voice: &Voice, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme(cx);
        let pieces: Vec<AnyElement> = Part::ALL
            .into_iter()
            .map(|part| self.piece(part, device, &voice.params, cx).into_any_element())
            .collect();
        row().flex_none().h(px(152.)).items_stretch().border_b_1().border_color(c.line).children(pieces)
    }

    fn piece(
        &self,
        part: Part,
        device: &Device,
        params: &VoiceParams,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = theme(cx);
        let chosen = self.part == part;
        let switch = part.is_on(params);
        let works = params.on && switch.unwrap_or(true);
        let color = works.then_some(c.text);
        let (range, usual) = part.range();
        let turning = device.guid.clone();
        let working = device.guid.clone();
        let middle =
            if part == Part::Tone {
                let curve = graph::small_curve(params.eq.to_vec(), color.unwrap_or(c.faint));
                column()
                    .items_center()
                    .child(div().w(px(84.)).h(px(48.)).child(curve.size_full()))
                    .child(hint(cx).mt(px(5.)).h(px(18.)).child(
                        if params.eq.iter().any(|b| b.is_audible()) { t("Shaped") } else { t("Flat") },
                    ))
                    .into_any_element()
            } else {
                let value = part.value(params);
                crate::ui::dial::bare(part.name(), t(part.name()), range, value, part.show())
                    .usual(usual)
                    .color(color)
                    .on_change(move |value, cx| adjust(&turning, cx, |p| part.turn(p, value)))
                    .into_any_element()
            };
        column()
            .id(part.name())
            .relative()
            .flex_1()
            .flex_basis(px(0.))
            .items_center()
            .pt(px(10.))
            .gap(px(8.))
            .cursor_pointer()
            .when(chosen, |el| el.bg(c.raised))
            .when(!chosen, |el| el.hover(|s| s.bg(c.raised.opacity(0.5))))
            .on_click(cx.listener(move |page, _, _, cx| {
                page.part = part;
                cx.notify();
            }))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(MEDIUM)
                    .whitespace_nowrap()
                    .text_color(if chosen { c.text } else { c.muted })
                    .child(t(part.name())),
            )
            .child(middle)
            .children(switch.map(|on| {
                let guid = device.guid.clone();
                let switch =
                    cx.listener(move |page: &mut Self, on: &bool, _, cx| page.switch(part, &guid, *on, cx));
                toggle(("switch", part as usize), t(part.name()), on)
                    .on_change(move |on, window, cx| switch(&on, window, cx))
            }))
            .child(
                live(move |bounds, live, window, cx| {
                    if let Some(meters) = live.voice(&working).filter(|_| works) {
                        paint_work(bounds, part.work(&meters), window, cx);
                    }
                })
                .absolute()
                .left(px(10.))
                .right(px(10.))
                .bottom(px(0.))
                .h(px(3.)),
            )
            .when(part != Part::Output, |el| {
                el.child(div().absolute().right_0().top_0().bottom_0().w(px(1.)).bg(c.line))
            })
    }

    fn switch(&mut self, part: Part, guid: &str, on: bool, cx: &mut Context<Self>) {
        let now = part.value(&studio(cx).settings.voice(guid).params);
        if !on {
            self.strengths.insert(part, now);
        }
        let strength = self.strengths.get(&part).copied().unwrap_or(part.range().1);
        self.part = part;
        adjust(guid, cx, |p| part.switch(p, on, strength));
        cx.notify();
    }
}

/// Decibels being taken away by a piece: a line that grows from the middle.
fn paint_work(bounds: Bounds<Pixels>, db: f32, window: &mut Window, cx: &App) {
    let width = bounds.size.width * (db / 18.).clamp(0., 1.);
    if width >= px(1.) {
        let center = point(bounds.center().x - width / 2., bounds.top());
        window.paint_quad(fill(Bounds::new(center, size(width, bounds.size.height)), theme(cx).careful()));
    }
}

fn tile(
    key: SharedString,
    name: SharedString,
    note: Option<&'static str>,
    low: bool,
    chosen: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let c = theme(cx);
    let ring = crate::ui::control::focus_ring(cx);
    let (ink, soft) = if chosen { (c.on_chosen, c.on_chosen.opacity(0.72)) } else { (c.text, c.muted) };
    column()
        .id(key)
        .flex_none()
        .px(px(11.))
        .py(px(8.))
        .rounded(theme::SOFT)
        .cursor_pointer()
        .when(chosen, |el| el.bg(c.chosen))
        .when(!chosen, |el| el.hover(|s| s.bg(c.hover)))
        .role(gpui::Role::RadioButton)
        .aria_label(name.clone())
        .aria_selected(chosen)
        .focusable()
        .tab_stop(true)
        .focus_visible(|s| s.shadow(ring))
        .child(div().truncate().font_weight(STRONG).text_color(ink).child(name))
        .when_some(note, |el, note| {
            el.tooltip(tooltip::tip(note)).when(!low, |el| {
                el.child(hint(cx).text_color(soft).line_clamp(2).text_ellipsis().child(note))
            })
        })
}

impl VoicePage {
    /// Everything about the chosen piece.
    fn details(&mut self, device: &Device, voice: &Voice, cx: &mut Context<Self>) -> AnyElement {
        let c = theme(cx);
        let params = voice.params;
        let part = self.part;
        if part == Part::Tone {
            let equalizer = self.equalizer(&device.guid, cx);
            return div().flex_1().min_h(px(204.)).child(equalizer).into_any_element();
        }
        let on = params.on && part.is_on(&params).unwrap_or(true);
        let set = |edit: fn(&mut VoiceParams, f32)| {
            let guid = device.guid.clone();
            move |value: f32, cx: &mut App| adjust(&guid, cx, |p| edit(p, value))
        };
        let knob = |name: &'static str, range: Range, value: f32, usual: f32, show: fn(f32) -> String| {
            dial(name, t(name), range, value, show).usual(usual).color(on.then_some(c.text))
        };
        let (g, k, l) = (params.gate, params.compressor, params.leveler);
        let more = match part {
            Part::Gain => row().child(self.channels(device, params.source)),
            Part::Noise => row().child(self.precision(device, params.denoise_quick, cx)),
            Part::Gate => row()
                .gap(px(18.))
                .child(
                    knob(text!("Depth"), Range::new(3., 80., 1.), g.depth, 24., text::level)
                        .hint(t("How much quieter it gets when nobody speaks."))
                        .on_change(set(|p, v| p.gate.depth = v)),
                )
                .child(
                    knob(text!("Hold"), Range::new(0., 1_000., 10.), g.hold, 180., text::duration)
                        .hint(t("How long it stays open after the last word."))
                        .on_change(set(|p, v| p.gate.hold = v)),
                )
                .child(
                    knob(text!("Release"), Range::log(10., 2_000.), g.release, 140., text::duration)
                        .hint(t("How long it takes to close."))
                        .on_change(set(|p, v| p.gate.release = v)),
                ),
            Part::Compressor => row()
                .gap(px(14.))
                .child(
                    knob(text!("Ratio"), Range::log(1., 20.), k.ratio, 3., |v| {
                        format!("{} : 1", text::number(v, 1))
                    })
                    .hint(t("How firmly the loudest words are held back."))
                    .on_change(set(|p, v| p.compressor.ratio = v)),
                )
                .child(
                    knob(text!("Knee"), Range::new(0., 24., 1.), k.knee, 8., text::level)
                        .hint(t("How gently it starts to act around the threshold."))
                        .on_change(set(|p, v| p.compressor.knee = v)),
                )
                .child(
                    knob(text!("Attack"), Range::log(0.5, 200.), k.attack, 6., text::duration)
                        .hint(t("How fast it holds a loud word back."))
                        .on_change(set(|p, v| p.compressor.attack = v)),
                )
                .child(
                    knob(text!("Release"), Range::log(5., 2_000.), k.release, 110., text::duration)
                        .hint(t("How fast it lets go."))
                        .on_change(set(|p, v| p.compressor.release = v)),
                )
                .child(
                    knob(text!("Make-up"), Range::new(0., 24., 0.5), k.makeup, 0., text::gain)
                        .hint(t("Gain added afterwards, for what was held back."))
                        .on_change(set(|p, v| p.compressor.makeup = v)),
                ),
            Part::Leveler => row().child(
                knob(text!("Reach"), Range::new(0., 24., 1.), l.range, 9., text::level)
                    .hint(t("How far it may raise or lower your voice."))
                    .on_change(set(|p, v| p.leveler.range = v)),
            ),
            Part::Output => row().child(
                knob(text!("Ceiling"), Range::new(-12., 0., 0.5), params.ceiling, -1., |v| {
                    format!("{} dB", text::number(v, 1))
                })
                .hint(t("Your voice never goes above this level."))
                .on_change(set(|p, v| p.ceiling = v)),
            ),
            Part::LowCut | Part::Hiss | Part::Tone => row(),
        };
        let graph = if part == Part::Compressor {
            transfer(device.guid.clone(), params, on, cx).into_any_element()
        } else {
            before_and_after(device.guid.clone(), cx).into_any_element()
        };
        row()
            .flex_1()
            .min_h(px(196.))
            .items_stretch()
            .child(
                column()
                    .flex_none()
                    .p(px(18.))
                    .gap(px(12.))
                    .w(px(400.))
                    .child(
                        column()
                            .gap(px(3.))
                            .child(div().text_size(theme::LARGE).font_weight(HEAVY).child(t(part.name())))
                            .child(hint(cx).child(t(part.words()))),
                    )
                    .child(more),
            )
            .child(graph)
            .into_any_element()
    }

    /// Channels to keep: many interfaces put the microphone on one side only.
    fn channels(&self, device: &Device, source: Source) -> impl IntoElement + use<> {
        let guid = device.guid.clone();
        let names = [t("Both"), t("Left"), t("Right"), t("Stereo")];
        segments("channels", t("Channels of the microphone"), names, Some(source as usize))
            .on_change(move |i, _, cx| adjust(&guid, cx, |p| p.source = Source::from_id(i as u32)))
    }

    fn precision(&self, device: &Device, quick: bool, cx: &App) -> impl IntoElement + use<> {
        let guid = device.guid.clone();
        let possible = can_be_precise();
        let quick = quick || !possible;
        column()
            .items_start()
            .gap(px(8.))
            .child(
                segments(
                    "precision",
                    t("Kind of noise reduction"),
                    [t("Precise"), t("Quick")],
                    Some(usize::from(quick)),
                )
                .disabled(!possible)
                .on_change(move |i, _, cx| adjust(&guid, cx, |p| p.denoise_quick = i == 1)),
            )
            .child(hint(cx).max_w(px(330.)).child(match (possible, quick) {
                (false, _) => t("This processor is not fast enough for the precise reduction."),
                (_, true) => t("Your voice leaves 10 ms later. Loud noises are less well removed."),
                _ => t("Your voice leaves 30 ms later, and nothing but your voice."),
            }))
    }
}

/// Two outlines: what enters the microphone, and what leaves it.
fn before_and_after(guid: String, cx: &App) -> impl IntoElement + use<> {
    let c = theme(cx);
    let name = |name: &'static str, color: Hsla| {
        row().gap(px(6.)).child(div().size(px(8.)).rounded(px(2.)).bg(color)).child(hint(cx).child(name))
    };
    let (raw, clean) = (c.ink(look::STEEL), c.good());
    div()
        .relative()
        .flex_1()
        .min_w(px(240.))
        .bg(c.well)
        .child(
            live(move |bounds, live, window, _| {
                graph::spectrum(bounds, live, (Flow::Input, &guid, Side::Before), raw, window);
                graph::spectrum(bounds, live, (Flow::Input, &guid, Side::After), clean, window);
            })
            .absolute()
            .size_full(),
        )
        .child(
            row()
                .absolute()
                .top(px(10.))
                .right(px(14.))
                .gap(px(14.))
                .child(name(t("Before"), raw))
                .child(name(t("After"), clean)),
        )
}

/// Level that leaves the compressor for each level that enters, and where the voice is.
fn transfer(guid: String, params: VoiceParams, on: bool, cx: &App) -> impl IntoElement + use<> {
    const LOW: f32 = -60.;
    let c = theme(cx);
    let compressor = params.compressor;
    let place = move |bounds: Bounds<Pixels>, input: f32, output: f32| {
        let part = |db: f32| ((db - LOW) / -LOW).clamp(0., 1.);
        point(
            bounds.left() + bounds.size.width * part(input),
            bounds.bottom() - bounds.size.height * part(output),
        )
    };
    let ink = if on { c.text } else { c.faint };
    let curve = canvas(
        |_, _, _| {},
        move |bounds, (), window, cx| {
            let c = theme(cx);
            graph::line(&[place(bounds, LOW, LOW), place(bounds, 0., 0.)], px(1.), c.strong_line, window);
            let points: Vec<_> = (0..=60)
                .map(|i| {
                    let input = LOW + i as f32;
                    place(bounds, input, input - compressor.reduction_at(input))
                })
                .collect();
            graph::line(&points, px(2.5), ink, window);
        },
    );
    div().relative().flex_1().min_w(px(220.)).bg(c.well).flex().justify_center().py(px(14.)).child(
        div().relative().h_full().w(px(190.)).child(curve.absolute().size_full()).child(
            live(move |bounds, live, window, cx| {
                let Some(meters) = live.voice(&guid).filter(|_| on) else { return };
                // The compressor works on the level of the voice, after the gain.
                let input = (meters.input + params.gain).clamp(LOW, 0.);
                let at = place(bounds, input, input - compressor.reduction_at(input));
                let dot = Bounds::centered_at(at, size(px(11.), px(11.)));
                window.paint_quad(fill(dot, theme(cx).careful()).corner_radii(px(5.5)));
            })
            .absolute()
            .size_full(),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piece_switched_off_comes_back_as_it_was() {
        let mut p = VoiceParams { denoise: 45., ..VoiceParams::default() };
        for part in Part::ALL {
            let strength = part.value(&p);
            if part.is_on(&p).is_some() {
                part.switch(&mut p, true, strength.max(20.));
                assert_eq!(part.is_on(&p), Some(true), "{part:?}");
                part.switch(&mut p, false, strength);
                assert_eq!(part.is_on(&p), Some(false), "{part:?}");
            }
        }
        Part::Noise.switch(&mut p, true, 45.);
        assert_eq!(p.denoise, 45.);
    }

    #[test]
    fn every_knob_turns_its_own_setting() {
        for part in Part::ALL.into_iter().filter(|p| *p != Part::Tone) {
            let mut p = VoiceParams::default();
            let (range, usual) = part.range();
            for value in [range.value(0.), usual, range.value(1.)] {
                part.turn(&mut p, value);
                assert!((part.value(&p.sanitized()) - value).abs() < 0.01, "{part:?} {value}");
            }
        }
    }
}
