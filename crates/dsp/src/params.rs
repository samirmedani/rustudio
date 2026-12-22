//! All the settings of a microphone and of an output, and how they are written as 32-bit words for the
//! shared memory. Reading trusts nothing: every value is brought back into its range.

use crate::bounded;
use crate::dynamics::{CompressorParams, GateParams, LevelerParams};
use crate::eq::Band;
use crate::svf::Shape;

/// Direction of a device: microphone or output.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u32)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Flow {
    Input = 1,
    Output = 2,
}

/// Bands of the voice equalizer.
pub const VOICE_BANDS: usize = 6;
/// Free bands of an output, and as many for the correction of the headphones.
pub const OUTPUT_BANDS: usize = 10;

/// Input channels to keep. Many audio interfaces present a microphone on the left channel only: `Left`
/// brings it to both sides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Source {
    /// All the channels together, as one voice.
    #[default]
    Mix = 0,
    Left = 1,
    Right = 2,
    Stereo = 3,
}

impl Source {
    pub fn from_id(id: u32) -> Self {
        [Self::Mix, Self::Left, Self::Right, Self::Stereo].get(id as usize).copied().unwrap_or_default()
    }
}

/// Settings of a microphone.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct VoiceParams {
    /// False: the microphone goes through untouched, to the last bit.
    pub on: bool,
    pub source: Source,
    /// Input gain, in decibels.
    pub gain: f32,
    /// Frequency of the low cut (24 dB per octave); 0 removes it.
    pub low_cut: f32,
    /// Strength of the noise reduction, from 0 (off) to 100.
    pub denoise: f32,
    /// Noise reduction with less delay, 10 ms instead of 30, but less precise.
    pub denoise_quick: bool,
    pub gate: GateParams,
    pub eq: [Band; VOICE_BANDS],
    /// Strength of the de-esser, from 0 (off) to 100.
    pub deesser: f32,
    pub compressor: CompressorParams,
    pub leveler: LevelerParams,
    /// Output gain, in decibels.
    pub output: f32,
    /// Ceiling of the limiter, in dBFS. It watches as soon as the chain is on: without it, the driver
    /// would clip a burst of voice.
    pub ceiling: f32,
    /// Immediate cut without a click, for push to talk. Never saved.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub muted: bool,
}

impl Default for VoiceParams {
    fn default() -> Self {
        Self {
            on: false,
            source: Source::Mix,
            gain: 0.,
            low_cut: 0.,
            denoise: 0.,
            denoise_quick: false,
            gate: GateParams::default(),
            eq: [
                Band::new(Shape::LowShelf, 120., 0., 0.7),
                Band::new(Shape::Bell, 300., 0., 1.),
                Band::new(Shape::Bell, 900., 0., 1.),
                Band::new(Shape::Bell, 2_800., 0., 1.),
                Band::new(Shape::Bell, 5_500., 0., 1.),
                Band::new(Shape::HighShelf, 10_000., 0., 0.7),
            ],
            deesser: 0.,
            compressor: CompressorParams::default(),
            leveler: LevelerParams::default(),
            output: 0.,
            ceiling: -1.,
            muted: false,
        }
    }
}

impl VoiceParams {
    pub fn sanitized(self) -> Self {
        let (g, c, l) = (self.gate, self.compressor, self.leveler);
        Self {
            gain: bounded(self.gain, -24., 36., 0.),
            low_cut: if self.low_cut >= 20. { bounded(self.low_cut, 20., 400., 0.) } else { 0. },
            denoise: bounded(self.denoise, 0., 100., 0.),
            gate: GateParams {
                on: g.on,
                threshold: bounded(g.threshold, -80., -10., -45.),
                depth: bounded(g.depth, 3., 80., 24.),
                hold: bounded(g.hold, 0., 1_000., 180.),
                release: bounded(g.release, 10., 2_000., 140.),
            },
            eq: self.eq.map(Band::sanitized),
            deesser: bounded(self.deesser, 0., 100., 0.),
            compressor: CompressorParams {
                on: c.on,
                threshold: bounded(c.threshold, -60., 0., -22.),
                ratio: bounded(c.ratio, 1., 20., 3.),
                knee: bounded(c.knee, 0., 24., 8.),
                attack: bounded(c.attack, 0.5, 200., 6.),
                release: bounded(c.release, 5., 2_000., 110.),
                makeup: bounded(c.makeup, 0., 24., 0.),
            },
            leveler: LevelerParams {
                on: l.on,
                target: bounded(l.target, -36., -10., -20.),
                range: bounded(l.range, 0., 24., 12.),
            },
            output: bounded(self.output, -24., 24., 0.),
            ceiling: bounded(self.ceiling, -24., 0., -1.),
            ..self
        }
    }

    /// Neutral chain, used when the settings are off but sounds go through the microphone.
    pub(crate) fn neutral(self) -> Self {
        Self { source: Source::Stereo, ceiling: -0.3, muted: self.muted, ..Self::default() }
    }
}

/// Settings of an output: headphones, speakers, television…
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutputParams {
    /// False: the sound goes through untouched, to the last bit.
    pub on: bool,
    /// Gain before the equalizer, in decibels.
    pub preamp: f32,
    /// Correction of the response of the headphones.
    pub correction: [Band; OUTPUT_BANDS],
    pub eq: [Band; OUTPUT_BANDS],
    /// Steady level: brings loud and quiet passages closer, from 0 (off) to 100.
    pub leveling: f32,
    /// Balance between left and right, from -1 to 1.
    pub balance: f32,
    /// Same sound on both sides.
    pub mono: bool,
    /// Ceiling of the limiter, in dBFS.
    pub ceiling: f32,
}

impl Default for OutputParams {
    fn default() -> Self {
        Self {
            on: false,
            preamp: 0.,
            correction: [Band::OFF; OUTPUT_BANDS],
            eq: [Band::OFF; OUTPUT_BANDS],
            leveling: 0.,
            balance: 0.,
            mono: false,
            ceiling: -0.5,
        }
    }
}

impl OutputParams {
    pub fn sanitized(self) -> Self {
        Self {
            preamp: bounded(self.preamp, -30., 24., 0.),
            correction: self.correction.map(Band::sanitized),
            eq: self.eq.map(Band::sanitized),
            leveling: bounded(self.leveling, 0., 100., 0.),
            balance: bounded(self.balance, -1., 1., 0.),
            ceiling: bounded(self.ceiling, -24., 0., -0.5),
            ..self
        }
    }
}

/// Writing and reading as 32-bit words, in the order of the fields.
pub trait Wire: Sized {
    fn put(&self, out: &mut Words);
    fn get(input: &mut Words) -> Self;
}

/// Words set aside for the settings of a device, room to grow included.
pub const WORDS: usize = 192;

/// Settings being written or read.
#[derive(Clone, Copy)]
pub struct Words {
    data: [u32; WORDS],
    at: usize,
}

impl Words {
    pub fn from_array(data: [u32; WORDS]) -> Self {
        Self { data, at: 0 }
    }

    pub fn of(value: &impl Wire) -> Self {
        let mut words = Self { data: [0; WORDS], at: 0 };
        value.put(&mut words);
        words
    }

    pub fn into_array(self) -> [u32; WORDS] {
        self.data
    }

    pub fn len(&self) -> usize {
        self.at
    }

    pub fn is_empty(&self) -> bool {
        self.at == 0
    }

    fn push(&mut self, word: u32) {
        self.data[self.at] = word;
        self.at += 1;
    }

    fn next(&mut self) -> u32 {
        let word = self.data.get(self.at).copied().unwrap_or(0);
        self.at += 1;
        word
    }
}

impl Wire for f32 {
    fn put(&self, out: &mut Words) {
        out.push(self.to_bits());
    }
    fn get(input: &mut Words) -> Self {
        Self::from_bits(input.next())
    }
}

impl Wire for bool {
    fn put(&self, out: &mut Words) {
        out.push((*self).into());
    }
    fn get(input: &mut Words) -> Self {
        input.next() != 0
    }
}

impl Wire for Shape {
    fn put(&self, out: &mut Words) {
        out.push(*self as u32);
    }
    fn get(input: &mut Words) -> Self {
        Self::from_id(input.next())
    }
}

impl Wire for Source {
    fn put(&self, out: &mut Words) {
        out.push(*self as u32);
    }
    fn get(input: &mut Words) -> Self {
        Self::from_id(input.next())
    }
}

impl<T: Wire, const N: usize> Wire for [T; N] {
    fn put(&self, out: &mut Words) {
        for item in self {
            item.put(out);
        }
    }
    fn get(input: &mut Words) -> Self {
        std::array::from_fn(|_| T::get(input))
    }
}

macro_rules! wire {
    ($type:ty { $($field:ident),+ $(,)? }) => {
        impl Wire for $type {
            fn put(&self, out: &mut Words) {
                $( self.$field.put(out); )+
            }
            fn get(input: &mut Words) -> Self {
                $( let $field = Wire::get(input); )+
                Self { $($field),+ }
            }
        }
    };
}

wire!(Band { on, shape, hz, db, q });
wire!(GateParams { on, threshold, depth, hold, release });
wire!(CompressorParams { on, threshold, ratio, knee, attack, release, makeup });
wire!(LevelerParams { on, target, range });
wire!(VoiceParams {
    on,
    source,
    gain,
    low_cut,
    denoise,
    denoise_quick,
    gate,
    eq,
    deesser,
    compressor,
    leveler,
    output,
    ceiling,
    muted
});
wire!(OutputParams { on, preamp, correction, eq, leveling, balance, mono, ceiling });

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_go_both_ways_as_words() {
        let voice = VoiceParams {
            on: true,
            source: Source::Left,
            gain: 7.5,
            low_cut: 85.,
            denoise: 70.,
            denoise_quick: true,
            deesser: 35.,
            muted: true,
            ..VoiceParams::default()
        };
        let words = Words::of(&voice);
        assert!(words.len() < WORDS, "{} words", words.len());
        assert_eq!(VoiceParams::get(&mut Words::from_array(words.into_array())), voice);

        let mut output = OutputParams { on: true, preamp: -4., balance: 0.2, ..OutputParams::default() };
        output.eq[3] = Band::new(Shape::Notch, 50., 0., 9.);
        let words = Words::of(&output);
        assert!(words.len() < WORDS, "{} words", words.len());
        assert_eq!(OutputParams::get(&mut Words::from_array(words.into_array())), output);
    }

    #[test]
    fn corrupt_memory_gives_usable_settings() {
        for word in [0, u32::MAX, 0x7fc0_0000, 0xff80_0000, 0x1234_5678] {
            let voice = VoiceParams::get(&mut Words::from_array([word; WORDS])).sanitized();
            let output = OutputParams::get(&mut Words::from_array([word; WORDS])).sanitized();
            for value in [
                voice.gain,
                voice.low_cut,
                voice.gate.depth,
                voice.compressor.ratio,
                voice.eq[5].hz,
                output.preamp,
                output.balance,
            ] {
                assert!(value.is_finite());
            }
        }
    }
}
