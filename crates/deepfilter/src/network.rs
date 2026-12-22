//! The network, one frame at a time.
//!
//! Tables go by frequency, then by channel: the 64 channels of a frequency stand next to each other,
//! which makes the reorderings of the original model free.

use crate::kernels::{Cpu, Product, sigmoid};
use crate::weights::{Blocks, Gru, Matrix, Reader};

/// Channels of every convolution.
const C: usize = 64;
/// Bands which receive a gain, over the whole spectrum.
pub const BANDS: usize = 32;
/// Lowest frequencies, up to 4.8 kHz, which are rebuilt from several frames.
pub const DEEP: usize = 96;
/// Frames used to rebuild one: two before, two after.
pub const TAPS: usize = 5;

type Numbers = &'static [f32];

/// Convolution over three neighbouring frequencies, then a mix of the channels.
struct Convolution {
    taps: Numbers,
    mix: Matrix,
    bias: Numbers,
}

/// Gain and offset of each channel, for what the encoder hands directly to the decoder.
struct Path {
    scale: Numbers,
    bias: Numbers,
}

struct Weights {
    band_in: (Numbers, Numbers),
    band: [Convolution; 3],
    deep_in: Convolution,
    deep: Convolution,
    deep_join: Blocks,
    squeeze: Blocks,
    memory: Gru,
    expand: Blocks,
    snr: (Numbers, Numbers),
    gain_in: Blocks,
    gain_memory: [Gru; 2],
    gain_out: Blocks,
    gain_up: [(Path, Convolution); 3],
    gain_path: Path,
    gain_last: (Numbers, Numbers),
    filter_in: Blocks,
    filter_memory: [Gru; 2],
    filter_skip: Blocks,
    filter_path: ([Matrix; TAPS], Numbers),
    filter_out: Blocks,
}

impl Weights {
    /// The order is that of the file.
    fn read() -> Self {
        let mut file = Reader::new();
        let convolution = |file: &mut Reader, taps| Convolution {
            taps: file.numbers(taps * C),
            mix: file.matrix(C, C),
            bias: file.numbers(C),
        };
        let path = |file: &mut Reader| Path { scale: file.numbers(C), bias: file.numbers(C) };
        let weights = Self {
            band_in: (file.numbers(9 * C), file.numbers(C)),
            band: std::array::from_fn(|_| convolution(&mut file, 3)),
            deep_in: convolution(&mut file, 9),
            deep: convolution(&mut file, 3),
            deep_join: file.blocks(32, 96, 16),
            squeeze: file.blocks(16, 32, 16),
            memory: file.gru(),
            expand: file.blocks(16, 16, 32),
            snr: (file.numbers(512), file.numbers(1)),
            gain_in: {
                file.half = true;
                file.blocks(16, 32, 16)
            },
            gain_memory: [file.gru(), file.gru()],
            gain_out: file.blocks(16, 16, 32),
            gain_up: std::array::from_fn(|_| (path(&mut file), convolution(&mut file, 3))),
            gain_path: path(&mut file),
            gain_last: (file.numbers(3 * C), file.numbers(1)),
            filter_in: file.blocks(8, 64, 32),
            filter_memory: [file.gru(), file.gru()],
            filter_skip: file.blocks(16, 32, 16),
            filter_path: (std::array::from_fn(|_| file.matrix(C, 2 * TAPS)), file.numbers(2 * TAPS)),
            filter_out: file.blocks(16, 16, 60),
        };
        assert!(file.is_empty(), "the weights do not have the expected layout");
        weights
    }
}

/// What the network remembers from one frame to the next.
struct Memory {
    /// Last three frames, with a zero on both sides.
    bands: [[f32; BANDS + 2]; 3],
    /// Same, real then imaginary parts.
    bins: [[[f32; DEEP + 2]; 2]; 3],
    encoder: [f32; 256],
    gains: [[f32; 256]; 2],
    filters: [[f32; 256]; 2],
    /// Sums under way of a convolution over five frames: each slot belongs to a frame to come.
    coming: [[f32; DEEP * 16]; TAPS],
    slot: usize,
}

/// Results of the layers. Those of the encoder serve again in both decoders.
struct Layers {
    e0: [f32; 32 * C],
    e1: [f32; 16 * C],
    e2: [f32; 8 * C],
    e3: [f32; 8 * C],
    c0: [f32; DEEP * C],
    c1: [f32; DEEP / 2 * C],
    embedding: [f32; 512],
    wide: [f32; 512],
    narrow: [f32; 256],
    taps: [f32; DEEP * C],
    mixed: [f32; 32 * C],
    gates: [[f32; 768]; 2],
    path: [f32; DEEP * 16],
    /// The columns of each block are padded to 64: the last one needs room.
    filters: [f32; 15 * 60 + 64],
}

pub struct Network {
    cpu: Cpu,
    weights: Weights,
    memory: Box<Memory>,
    layers: Box<Layers>,
}

/// Memory for a table too large to be built on the stack of an audio thread.
///
/// # Safety
/// All bits at zero must be a valid `T`.
unsafe fn zeroed<T>() -> Box<T> {
    Box::<T>::new_zeroed().assume_init()
}

fn rows(x: &[f32]) -> &[[f32; C]] {
    x.as_chunks().0
}

fn rows_mut(x: &mut [f32]) -> &mut [[f32; C]] {
    x.as_chunks_mut().0
}

/// `out += scale · x`, channel by channel.
#[inline]
fn add_scaled<const N: usize>(out: &mut [f32; N], x: &[f32; N], scale: &[f32; N]) {
    for i in 0..N {
        out[i] += scale[i] * x[i];
    }
}

/// Convolution over three neighbouring frequencies, each channel on its own; keeps one frequency
/// every `stride`.
fn over_frequencies(x: &[[f32; C]], taps: Numbers, stride: usize, out: &mut [f32]) {
    for (f, out) in rows_mut(out)[..x.len().div_ceil(stride)].iter_mut().enumerate() {
        out.fill(0.);
        for (k, taps) in rows(taps).iter().take(3).enumerate() {
            if let Some(x) = (f * stride + k).checked_sub(1).and_then(|i| x.get(i)) {
                add_scaled(out, x, taps);
            }
        }
    }
}

/// The opposite: two frequencies come out for one.
fn to_twice_the_frequencies(x: &[[f32; C]], taps: Numbers, out: &mut [f32]) {
    let taps = rows(taps);
    for (i, pair) in rows_mut(out)[..2 * x.len()].as_chunks_mut::<2>().0.iter_mut().enumerate() {
        *pair = [[0.; C]; 2];
        add_scaled(&mut pair[0], &x[i], &taps[1]);
        add_scaled(&mut pair[1], &x[i], &taps[2]);
        if let Some(next) = x.get(i + 1) {
            add_scaled(&mut pair[1], next, &taps[0]);
        }
    }
}

impl Path {
    /// Adds what the encoder found.
    fn join(&self, x: &[f32], out: &mut [f32]) {
        let (scale, bias) = (&rows(self.scale)[0], &rows(self.bias)[0]);
        for (x, out) in rows(x).iter().zip(rows_mut(out)) {
            for c in 0..C {
                out[c] += (x[c] * scale[c] + bias[c]).max(0.);
            }
        }
    }
}

impl Convolution {
    fn mix(&self, cpu: Cpu, count: usize, x: &[f32], out: &mut [f32]) {
        let bias = Some(self.bias);
        cpu.multiply(
            &Product { count, lines: x, pitch: C, by: self.mix, bias, add: false, relu: true },
            out,
            C,
        );
    }
}

impl Blocks {
    /// Each block reads its own part of `x`. Results are `pitch` apart and in order: each block covers
    /// the padding of the one before.
    fn run(&self, cpu: Cpu, x: &[f32], out: &mut [f32], pitch: usize, add: bool, relu: bool) {
        for i in 0..self.count {
            let by = self.get(i);
            let lines = &x[i * by.inputs..];
            let product = Product { count: 1, lines, pitch: 0, by, bias: None, add, relu };
            cpu.multiply(&product, &mut out[i * pitch..], 0);
        }
    }
}

impl Gru {
    fn run(&self, cpu: Cpu, x: &[f32], units: &mut [f32; 256], gates: &mut [[f32; 768]; 2]) {
        let [input, memory] = gates;
        let product = |lines, by, bias| Product {
            count: 1,
            lines,
            pitch: 0,
            by,
            bias: Some(bias),
            add: false,
            relu: false,
        };
        cpu.multiply(&product(x, self.input, self.input_bias), input, 0);
        cpu.multiply(&product(units, self.memory, self.memory_bias), memory, 0);
        cpu.gates(input, memory, units);
    }
}

impl Network {
    pub fn new() -> Option<Self> {
        Some(Self {
            cpu: Cpu::detect()?,
            weights: Weights::read(),
            // SAFETY: both only hold numbers.
            memory: unsafe { zeroed() },
            layers: unsafe { zeroed() },
        })
    }

    pub fn reset(&mut self) {
        let m = &mut *self.memory;
        m.bands.as_flattened_mut().fill(0.);
        m.bins.as_flattened_mut().as_flattened_mut().fill(0.);
        m.encoder.fill(0.);
        m.gains.as_flattened_mut().fill(0.);
        m.filters.as_flattened_mut().fill(0.);
        m.coming.as_flattened_mut().fill(0.);
        m.slot = 0;
    }

    /// Listens to a frame. Returns the ratio of the voice to the noise, from -15 to 35 dB.
    pub fn encode(&mut self, energy: &[f32; BANDS], real: &[f32; DEEP], imaginary: &[f32; DEEP]) -> f32 {
        let Self { cpu, weights: w, memory: m, layers: l } = self;
        let cpu = *cpu;
        m.bands.rotate_left(1);
        m.bands[2][1..=BANDS].copy_from_slice(energy);
        m.bins.rotate_left(1);
        m.bins[2][0][1..=DEEP].copy_from_slice(real);
        m.bins[2][1][1..=DEEP].copy_from_slice(imaginary);

        // Three frames by three bands, to 64 channels.
        let (taps, bias) = w.band_in;
        for (f, out) in rows_mut(&mut l.e0).iter_mut().enumerate() {
            *out = rows(bias)[0];
            let around = m.bands.iter().flat_map(|frame| &frame[f..f + 3]);
            for (x, taps) in around.zip(rows(taps)) {
                add_scaled(out, &[*x; C], taps);
            }
            out.iter_mut().for_each(|x| *x = x.max(0.));
        }
        over_frequencies(rows(&l.e0), w.band[0].taps, 2, &mut l.taps);
        w.band[0].mix(cpu, 16, &l.taps, &mut l.e1);
        over_frequencies(rows(&l.e1), w.band[1].taps, 2, &mut l.taps);
        w.band[1].mix(cpu, 8, &l.taps, &mut l.e2);
        over_frequencies(rows(&l.e2), w.band[2].taps, 1, &mut l.taps);
        w.band[2].mix(cpu, 8, &l.taps, &mut l.e3);

        // Same for the lowest frequencies: half of the channels for the real parts, half for the
        // imaginary parts.
        for (f, out) in rows_mut(&mut l.taps).iter_mut().enumerate() {
            out.fill(0.);
            for (t, frame) in m.bins.iter().enumerate() {
                for k in 0..3 {
                    let taps = &rows(w.deep_in.taps)[t * 3 + k];
                    let x: [f32; C] = std::array::from_fn(|c| frame[c / (C / 2)][f + k]);
                    add_scaled(out, &x, taps);
                }
            }
        }
        w.deep_in.mix(cpu, DEEP, &l.taps, &mut l.c0);
        over_frequencies(rows(&l.c0), w.deep.taps, 2, &mut l.taps);
        w.deep.mix(cpu, DEEP / 2, &l.taps, &mut l.c1);

        // Both together, through the first recurrent layer.
        w.deep_join.run(cpu, &l.c1, &mut l.wide, 16, false, true);
        for i in 0..512 {
            l.embedding[i] = l.e3[i] + l.wide[i];
        }
        w.squeeze.run(cpu, &l.embedding, &mut l.narrow, 16, false, true);
        w.memory.run(cpu, &l.narrow, &mut m.encoder, &mut l.gates);
        w.expand.run(cpu, &m.encoder, &mut l.embedding, 32, false, true);

        let (scale, bias) = w.snr;
        let sum: f32 = l.embedding.iter().zip(scale).map(|(x, w)| x * w).sum();
        sigmoid(sum + bias[0]) * 50. - 15.
    }

    /// Gain of each band, from 0 to 1.
    pub fn gains(&mut self, gains: &mut [f32; BANDS]) {
        let Self { cpu, weights: w, memory: m, layers: l } = self;
        let cpu = *cpu;
        w.gain_in.run(cpu, &l.embedding, &mut l.narrow, 16, false, true);
        let [first, second] = &mut m.gains;
        w.gain_memory[0].run(cpu, &l.narrow, first, &mut l.gates);
        w.gain_memory[1].run(cpu, first, second, &mut l.gates);
        w.gain_out.run(cpu, second, &mut l.wide, 32, false, true);

        // 8, 16, then 32 bands, each time with what the encoder saw at that size.
        let [a, b, c] = &w.gain_up;
        a.0.join(&l.e3, &mut l.wide);
        over_frequencies(rows(&l.wide), a.1.taps, 1, &mut l.taps);
        a.1.mix(cpu, 8, &l.taps, &mut l.mixed);
        b.0.join(&l.e2, &mut l.mixed);
        to_twice_the_frequencies(&rows(&l.mixed)[..8], b.1.taps, &mut l.taps);
        b.1.mix(cpu, 16, &l.taps, &mut l.mixed);
        c.0.join(&l.e1, &mut l.mixed);
        to_twice_the_frequencies(&rows(&l.mixed)[..16], c.1.taps, &mut l.taps);
        c.1.mix(cpu, 32, &l.taps, &mut l.mixed);
        w.gain_path.join(&l.e0, &mut l.mixed);

        let (taps, bias) = w.gain_last;
        for (f, gain) in gains.iter_mut().enumerate() {
            let mut sum = bias[0];
            for (k, taps) in rows(taps).iter().take(3).enumerate() {
                if let Some(x) = (f + k).checked_sub(1).and_then(|i| rows(&l.mixed).get(i)) {
                    sum += x.iter().zip(taps).map(|(x, w)| x * w).sum::<f32>();
                }
            }
            *gain = sigmoid(sum);
        }
    }

    /// For each of the lowest frequencies, the complex weights of five successive frames.
    pub fn filters(&mut self, filters: &mut [[[f32; 2]; TAPS]; DEEP]) {
        let Self { cpu, weights: w, memory: m, layers: l } = self;
        let cpu = *cpu;
        w.filter_in.run(cpu, &l.embedding, &mut l.narrow, 32, false, true);
        let [first, second] = &mut m.filters;
        w.filter_memory[0].run(cpu, &l.narrow, first, &mut l.gates);
        w.filter_memory[1].run(cpu, first, second, &mut l.gates);
        l.narrow = *second;
        w.filter_skip.run(cpu, &l.embedding, &mut l.narrow, 16, true, false);

        // Convolution over five frames, carried forward: this frame adds its share to its own result
        // and to the four next ones.
        let (matrices, bias) = &w.filter_path;
        for (tap, by) in matrices.iter().enumerate() {
            let slot = &mut m.coming[(m.slot + TAPS - 1 - tap) % TAPS];
            let product =
                Product { count: DEEP, lines: &l.c0, pitch: C, by: *by, bias: None, add: true, relu: false };
            cpu.multiply(&product, slot, 16);
        }
        let ready = &mut m.coming[m.slot];
        for (i, out) in l.path.iter_mut().enumerate() {
            *out = (ready[i] + bias[i % 16]).max(0.);
        }
        ready.fill(0.);
        m.slot = (m.slot + 1) % TAPS;

        w.filter_out.run(cpu, &l.narrow, &mut l.filters, 60, false, false);
        cpu.tanh(l.filters[..2 * TAPS * DEEP].as_chunks_mut().0);
        for (f, out) in filters.iter_mut().enumerate() {
            for (i, x) in out.as_flattened_mut().iter_mut().enumerate() {
                *x = l.filters[f * 2 * TAPS + i] + l.path[f * 16 + i];
            }
        }
    }
}
