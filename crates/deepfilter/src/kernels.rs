//! The few loops where nearly all the time goes, written for AVX2, FMA and F16C.

use crate::weights::{Matrix, Values};
use std::arch::x86_64::*;

/// Proof that the processor has the instructions used here.
#[derive(Clone, Copy)]
pub struct Cpu(());

/// Products of lines of numbers by a matrix. A line starts every `pitch` numbers of `lines`.
pub struct Product<'a> {
    /// Number of lines: 1, or a multiple of 4.
    pub count: usize,
    pub lines: &'a [f32],
    pub pitch: usize,
    pub by: Matrix,
    pub bias: Option<&'a [f32]>,
    /// Adds to the numbers already there, instead of replacing them.
    pub add: bool,
    /// Negative results become zero.
    pub relu: bool,
}

pub fn sigmoid(x: f32) -> f32 {
    1. / (1. + (-x).exp())
}

impl Cpu {
    pub fn detect() -> Option<Self> {
        (is_x86_feature_detected!("avx2")
            && is_x86_feature_detected!("fma")
            && is_x86_feature_detected!("f16c"))
        .then_some(Self(()))
    }

    /// Writes a result every `pitch` numbers of `out`. All the columns are written, padding included.
    pub fn multiply(self, p: &Product, out: &mut [f32], pitch: usize) {
        let Matrix { inputs, outputs, values } = p.by;
        let last = p.count - 1;
        assert!(last == 0 || p.count.is_multiple_of(4));
        assert!(p.lines.len() >= last * p.pitch + inputs && out.len() >= last * pitch + outputs);
        assert!(p.bias.is_none_or(|b| b.len() >= outputs));
        // SAFETY: the processor was checked by `detect`, the sizes just above. The weights are
        // aligned on 64 bytes, and so is each strip of 16 columns.
        unsafe {
            match values {
                Values::Full(w) => {
                    assert!(w.len() == inputs * outputs);
                    multiply::<false>(p, w.as_ptr().cast(), out.as_mut_ptr(), pitch);
                }
                Values::Half(w) => {
                    assert!(w.len() == inputs * outputs);
                    multiply::<true>(p, w.as_ptr().cast(), out.as_mut_ptr(), pitch);
                }
            }
        }
    }

    /// Next memory of a recurrent layer, from the two products of its gates. Each holds, for the 256
    /// units: update, reset, candidate.
    pub fn gates(self, input: &[f32; 768], memory: &[f32; 768], units: &mut [f32; 256]) {
        // SAFETY: the processor was checked by `detect`, the sizes are fixed.
        unsafe { gates(input, memory, units) }
    }

    pub fn tanh(self, x: &mut [[f32; 8]]) {
        // SAFETY: the processor was checked by `detect`.
        unsafe { tanh_all(x) }
    }
}

#[target_feature(enable = "avx2,fma,f16c")]
unsafe fn multiply<const HALF: bool>(p: &Product, weights: *const u8, out: *mut f32, pitch: usize) {
    let strips = p.by.outputs / 16;
    let strip = p.by.inputs * if HALF { 32 } else { 64 };
    if p.count == 1 {
        // Several strips at once: eight sums keep the two multipliers of the processor busy.
        let mut at = 0;
        while at + 4 <= strips {
            tile::<1, 4, HALF>(p, 0, at, weights.add(at * strip), out.add(at * 16), 0);
            at += 4;
        }
        while at + 2 <= strips {
            tile::<1, 2, HALF>(p, 0, at, weights.add(at * strip), out.add(at * 16), 0);
            at += 2;
        }
        if at < strips {
            tile::<1, 1, HALF>(p, 0, at, weights.add(at * strip), out.add(at * 16), 0);
        }
    } else {
        for at in 0..strips {
            for line in (0..p.count).step_by(4) {
                let out = out.add(line * pitch + at * 16);
                tile::<4, 1, HALF>(p, line, at, weights.add(at * strip), out, pitch);
            }
        }
    }
}

/// `LINES` lines by `STRIPS` strips of 16 columns, from line `line` and strip `strip` on.
#[inline]
#[target_feature(enable = "avx2,fma,f16c")]
unsafe fn tile<const LINES: usize, const STRIPS: usize, const HALF: bool>(
    p: &Product,
    line: usize,
    strip: usize,
    weights: *const u8,
    out: *mut f32,
    pitch: usize,
) {
    let inputs = p.by.inputs;
    let lines = p.lines.as_ptr().add(line * p.pitch);
    let mut sums = [[[_mm256_setzero_ps(); 2]; STRIPS]; LINES];
    for i in 0..inputs {
        for s in 0..STRIPS {
            let at = (s * inputs + i) * 16;
            let w = if HALF {
                let at = weights.cast::<u16>().add(at);
                [
                    _mm256_cvtph_ps(_mm_load_si128(at.cast())),
                    _mm256_cvtph_ps(_mm_load_si128(at.add(8).cast())),
                ]
            } else {
                let at = weights.cast::<f32>().add(at);
                [_mm256_load_ps(at), _mm256_load_ps(at.add(8))]
            };
            for (l, sums) in sums.iter_mut().enumerate() {
                let x = _mm256_set1_ps(*lines.add(l * p.pitch + i));
                sums[s][0] = _mm256_fmadd_ps(x, w[0], sums[s][0]);
                sums[s][1] = _mm256_fmadd_ps(x, w[1], sums[s][1]);
            }
        }
    }
    for (l, sums) in sums.iter().enumerate() {
        for (i, sum) in sums.as_flattened().iter().enumerate() {
            let out = out.add(l * pitch + i * 8);
            let mut sum = *sum;
            if let Some(bias) = p.bias {
                sum = _mm256_add_ps(sum, _mm256_loadu_ps(bias.as_ptr().add(strip * 16 + i * 8)));
            }
            if p.add {
                sum = _mm256_add_ps(sum, _mm256_loadu_ps(out));
            }
            if p.relu {
                sum = _mm256_max_ps(sum, _mm256_setzero_ps());
            }
            _mm256_storeu_ps(out, sum);
        }
    }
}

/// Exponential, by the method of the Cephes library.
#[target_feature(enable = "avx2,fma")]
fn exp(x: __m256) -> __m256 {
    let x = _mm256_min_ps(_mm256_max_ps(x, _mm256_set1_ps(-87.)), _mm256_set1_ps(88.));
    let n = _mm256_round_ps::<{ _MM_FROUND_TO_NEAREST_INT | _MM_FROUND_NO_EXC }>(_mm256_mul_ps(
        x,
        _mm256_set1_ps(std::f32::consts::LOG2_E),
    ));
    let f = _mm256_fnmadd_ps(n, _mm256_set1_ps(0.693_359_4), x);
    let f = _mm256_fnmadd_ps(n, _mm256_set1_ps(-2.121_944_4e-4), f);
    let mut p = _mm256_set1_ps(1.987_569_1e-4);
    for c in [1.398_199_9e-3, 8.333_452e-3, 4.166_579_6e-2, 1.666_666_5e-1, 0.5] {
        p = _mm256_fmadd_ps(p, f, _mm256_set1_ps(c));
    }
    let y = _mm256_fmadd_ps(p, _mm256_mul_ps(f, f), _mm256_add_ps(f, _mm256_set1_ps(1.)));
    let scale = _mm256_slli_epi32::<23>(_mm256_add_epi32(_mm256_cvtps_epi32(n), _mm256_set1_epi32(127)));
    _mm256_mul_ps(y, _mm256_castsi256_ps(scale))
}

#[target_feature(enable = "avx2,fma")]
fn sigmoid_all(x: __m256) -> __m256 {
    let one = _mm256_set1_ps(1.);
    _mm256_div_ps(one, _mm256_add_ps(one, exp(_mm256_sub_ps(_mm256_setzero_ps(), x))))
}

#[target_feature(enable = "avx2,fma")]
fn tanh(x: __m256) -> __m256 {
    let two = _mm256_set1_ps(2.);
    _mm256_fmsub_ps(two, sigmoid_all(_mm256_mul_ps(two, x)), _mm256_set1_ps(1.))
}

#[target_feature(enable = "avx2,fma")]
unsafe fn gates(input: &[f32; 768], memory: &[f32; 768], units: &mut [f32; 256]) {
    for (i, unit) in units.as_chunks_mut::<8>().0.iter_mut().enumerate() {
        let gate = |from: &[f32; 768], gate: usize| _mm256_loadu_ps(from.as_ptr().add(gate * 256 + i * 8));
        let update = sigmoid_all(_mm256_add_ps(gate(input, 0), gate(memory, 0)));
        let reset = sigmoid_all(_mm256_add_ps(gate(input, 1), gate(memory, 1)));
        let new = tanh(_mm256_fmadd_ps(reset, gate(memory, 2), gate(input, 2)));
        let old = _mm256_loadu_ps(unit.as_ptr());
        _mm256_storeu_ps(unit.as_mut_ptr(), _mm256_fmadd_ps(update, _mm256_sub_ps(old, new), new));
    }
}

#[target_feature(enable = "avx2,fma")]
unsafe fn tanh_all(x: &mut [[f32; 8]]) {
    for x in x {
        _mm256_storeu_ps(x.as_mut_ptr(), tanh(_mm256_loadu_ps(x.as_ptr())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers without any pattern, between -1 and 1.
    fn numbers(n: usize) -> Vec<f32> {
        let mut seed = 0x2545_f491_u32;
        (0..n)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                seed as f32 / u32::MAX as f32 * 2. - 1.
            })
            .collect()
    }

    #[test]
    fn products_match_the_plain_formula() {
        let Some(cpu) = Cpu::detect() else { return };
        let (inputs, outputs) = (24, 112);
        // The weights of the file are aligned: so are these.
        #[repr(C, align(64))]
        struct Aligned([f32; 24 * 112]);
        let weights = Box::leak(Box::new(Aligned([0.; _])));
        weights.0.copy_from_slice(&numbers(inputs * outputs));
        let by = Matrix { inputs, outputs, values: Values::Full(&weights.0) };
        let (lines, bias) = (numbers(8 * 30), numbers(outputs));
        for count in [1, 4, 8] {
            for (add, relu) in [(false, false), (false, true), (true, false), (true, true)] {
                let before = numbers(count * 120);
                let mut out = before.clone();
                let p = Product { count, lines: &lines, pitch: 30, by, bias: Some(&bias), add, relu };
                cpu.multiply(&p, &mut out, 120);
                for line in 0..count {
                    for col in 0..outputs {
                        let mut sum = bias[col] + if add { before[line * 120 + col] } else { 0. };
                        for i in 0..inputs {
                            sum += lines[line * 30 + i] * weights.0[(col / 16 * inputs + i) * 16 + col % 16];
                        }
                        let wanted = if relu { sum.max(0.) } else { sum };
                        let got = out[line * 120 + col];
                        assert!((got - wanted).abs() < 1e-5, "{count} {line} {col}: {got}, not {wanted}");
                    }
                }
            }
        }
    }

    #[test]
    fn curves_match_those_of_the_standard_library() {
        let Some(cpu) = Cpu::detect() else { return };
        let mut x = [std::array::from_fn(|i| i as f32 - 3.5), [-90., -20., -1e-3, 0., 1e-3, 0.7, 20., 90.]];
        let wanted = x.map(|x| x.map(f32::tanh));
        cpu.tanh(&mut x);
        for (got, wanted) in x.as_flattened().iter().zip(wanted.as_flattened()) {
            assert!((got - wanted).abs() < 1e-6, "{got}, not {wanted}");
        }

        let (input, memory) = (numbers(768), numbers(768 * 2)[768..].to_vec());
        let old = numbers(256);
        let mut units: [f32; 256] = old.clone().try_into().unwrap();
        cpu.gates(input[..].try_into().unwrap(), memory[..].try_into().unwrap(), &mut units);
        for i in 0..256 {
            let update = sigmoid(input[i] + memory[i]);
            let reset = sigmoid(input[256 + i] + memory[256 + i]);
            let new = (input[512 + i] + reset * memory[512 + i]).tanh();
            let wanted = new + update * (old[i] - new);
            assert!((units[i] - wanted).abs() < 1e-6, "{i}: {}, not {wanted}", units[i]);
        }
    }
}
