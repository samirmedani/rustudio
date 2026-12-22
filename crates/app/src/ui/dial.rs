//! A setting with its knob, its value and its name.

use super::knob::knob;
use super::tooltip::tip;
use super::{column, hint};
use crate::theme::{self, theme};
use gpui::{
    App, ElementId, Hsla, IntoElement, Pixels, RenderOnce, SharedString, Styled, Window, div, prelude::*, px,
};

/// Values a knob can take.
#[derive(Clone, Copy)]
pub struct Range {
    low: f32,
    high: f32,
    /// Smallest useful difference, for the wheel and the arrows.
    step: f32,
    /// Even steps for the ear: frequencies, times, ratios.
    log: bool,
}

impl Range {
    pub const fn new(low: f32, high: f32, step: f32) -> Self {
        Self { low, high, step, log: false }
    }

    pub const fn log(low: f32, high: f32) -> Self {
        Self { low, high, step: 0., log: true }
    }

    pub fn place(self, value: f32) -> f32 {
        let place = if self.log {
            (value.max(self.low) / self.low).ln() / (self.high / self.low).ln()
        } else {
            (value - self.low) / (self.high - self.low)
        };
        place.clamp(0., 1.)
    }

    pub fn value(self, place: f32) -> f32 {
        if self.log {
            self.low * (self.high / self.low).powf(place)
        } else {
            let value = self.low + (self.high - self.low) * place;
            // Round values are easier to read, and to find again.
            (value / self.step).round() * self.step
        }
    }

    /// Part of the way one step takes.
    fn stride(self) -> f32 {
        if self.log { 0.02 } else { self.step / (self.high - self.low) }
    }
}

type OnChange = Box<dyn Fn(f32, &mut App)>;

#[derive(IntoElement)]
pub struct Dial {
    id: ElementId,
    label: SharedString,
    range: Range,
    value: f32,
    show: fn(f32) -> String,
    usual: Option<f32>,
    color: Option<Hsla>,
    size: Pixels,
    /// The name is already written elsewhere.
    bare: bool,
    hint: Option<&'static str>,
    change: Option<OnChange>,
}

/// `show` writes the value with its unit.
pub fn dial(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    range: Range,
    value: f32,
    show: fn(f32) -> String,
) -> Dial {
    Dial {
        id: id.into(),
        label: label.into(),
        range,
        value,
        show,
        usual: None,
        color: None,
        size: px(48.),
        bare: false,
        hint: None,
        change: None,
    }
}

/// The same without its name, which is written elsewhere.
pub fn bare(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    range: Range,
    value: f32,
    show: fn(f32) -> String,
) -> Dial {
    Dial { bare: true, ..dial(id, label, range, value, show) }
}

impl Dial {
    /// Value a double click returns to.
    pub fn usual(self, usual: f32) -> Self {
        Self { usual: Some(usual), ..self }
    }

    /// Without a colour, the knob is off.
    pub fn color(self, color: Option<Hsla>) -> Self {
        Self { color, ..self }
    }

    pub fn size(self, size: Pixels) -> Self {
        Self { size, ..self }
    }

    /// What it does, for those who do not know its name.
    pub fn hint(self, hint: &'static str) -> Self {
        Self { hint: Some(hint), ..self }
    }

    pub fn on_change(self, change: impl Fn(f32, &mut App) + 'static) -> Self {
        Self { change: Some(Box::new(change)), ..self }
    }
}

impl RenderOnce for Dial {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx);
        let Self { range, value, .. } = self;
        let text: SharedString = (self.show)(value).into();
        // The coloured part starts from zero for a gain, from the left for the rest.
        let middle = if range.low < 0. && range.high > 0. { range.place(0.) } else { 0. };
        let change = self.change;
        column()
            .id(self.id.clone())
            .items_center()
            .flex_none()
            .when_some(self.hint, |el, hint| el.tooltip(tip(hint)))
            .child(
                knob(self.id, self.label.clone(), range.place(value), middle, self.color)
                    .size(self.size)
                    .text(text.clone())
                    .usual(self.usual.map(|v| range.place(v)))
                    .step(range.stride())
                    .on_change(move |place, _, cx| {
                        if let Some(change) = &change {
                            change(range.value(place), cx);
                        }
                    }),
            )
            .child(
                div()
                    .mt(px(5.))
                    .text_size(theme::BODY)
                    .font_weight(super::MEDIUM)
                    .text_color(if self.color.is_some() { c.text } else { c.faint })
                    .whitespace_nowrap()
                    .child(text),
            )
            .when(!self.bare, |el| el.child(hint(cx).whitespace_nowrap().child(self.label)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_leads_to_a_round_value_and_back() {
        let gain = Range::new(-24., 36., 0.5);
        assert_eq!((gain.place(-24.), gain.place(6.), gain.place(80.)), (0., 0.5, 1.));
        assert_eq!(gain.value(0.504), 6.);
        let hz = Range::log(20., 20_000.);
        assert!((hz.value(hz.place(632.5)) - 632.5).abs() < 0.5);
        assert!((hz.place(632.5) - 0.5).abs() < 0.001);
    }
}
