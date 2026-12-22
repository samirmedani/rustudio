//! Repeatable benchmark: computing time and delay of the chains, outside Windows.
//!
//! `cargo run --release -p rustudio-dsp --example measure`
//!
//! Sixty seconds of signal at 48 kHz, in blocks of 10 ms like the audio engine of Windows. The
//! percentage is the computing time relative to the duration of the signal, on a single core.

use rustudio_dsp::FlushDenormals;
use rustudio_dsp::dynamics::{CompressorParams, GateParams, LevelerParams};
use rustudio_dsp::eq::Band;
use rustudio_dsp::output::Output;
use rustudio_dsp::params::{OutputParams, VoiceParams};
use rustudio_dsp::svf::Shape;
use rustudio_dsp::voice::Voice;
use std::time::{Duration, Instant};

const RATE: u32 = 48_000;
const BLOCK: usize = 480;
const SECONDS: usize = 60;

/// Synthetic voice and hiss, on two channels.
fn signal() -> Vec<f32> {
    let mut seed = 0x9e37_79b9u32;
    (0..RATE as usize * SECONDS)
        .flat_map(|i| {
            let t = i as f32 / RATE as f32;
            let syllable = (std::f32::consts::TAU * 3.1 * t).sin().max(0.);
            let voice: f32 =
                (1..14).map(|h| (std::f32::consts::TAU * 130. * h as f32 * t).sin() / h as f32).sum::<f32>()
                    * syllable
                    * 0.1;
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let hiss = (seed as f32 / u32::MAX as f32 * 2. - 1.) * 0.002;
            [voice + hiss, voice - hiss]
        })
        .collect()
}

fn report(name: &str, latency: usize, source: &[f32], mut run: impl FnMut(&mut [f32])) {
    let _flush = FlushDenormals::new();
    let mut buffer = source.to_vec();
    let mut times: Vec<Duration> = Vec::with_capacity(buffer.len() / (2 * BLOCK));
    for block in buffer.as_chunks_mut::<{ 2 * BLOCK }>().0 {
        let start = Instant::now();
        run(block);
        times.push(start.elapsed());
    }
    std::hint::black_box(&buffer);
    let total: Duration = times.iter().sum();
    times.sort();
    println!(
        "| {name} | {:.2} ms | {:.3} % | {:.1} µs | {:.1} µs |",
        latency as f32 * 1_000. / RATE as f32,
        total.as_secs_f64() / SECONDS as f64 * 100.,
        times[times.len() / 2].as_secs_f64() * 1e6,
        times[times.len() * 99 / 100].as_secs_f64() * 1e6,
    );
}

fn main() {
    let source = signal();
    println!("| Chain (stereo, 48 kHz) | Added delay | One core | Median block | 99th percentile |");
    println!("| --- | ---: | ---: | ---: | ---: |");

    let mut idle = Voice::new(RATE, 2, VoiceParams::default()).unwrap();
    report("Microphone, chain off", idle.latency(), &source, |b| idle.process(b, &[]));

    let mut p = VoiceParams {
        on: true,
        gain: 6.,
        low_cut: 80.,
        gate: GateParams { on: true, ..GateParams::default() },
        deesser: 40.,
        compressor: CompressorParams { on: true, makeup: 4., ..CompressorParams::default() },
        leveler: LevelerParams { on: true, ..LevelerParams::default() },
        ..VoiceParams::default()
    };
    p.eq.iter_mut().enumerate().for_each(|(i, b)| b.db = if i % 2 == 0 { 3. } else { -2. });
    let mut full = Voice::new(RATE, 2, p).unwrap();
    report("Microphone, all but noise reduction", full.latency(), &source, |b| full.process(b, &[]));
    let mut quiet = Voice::new(RATE, 2, VoiceParams { denoise: 80., ..p }).unwrap();
    report("Microphone, full chain", quiet.latency(), &source, |b| quiet.process(b, &[]));

    let mut out = OutputParams { on: true, preamp: -6., ..OutputParams::default() };
    for (i, band) in out.eq.iter_mut().enumerate() {
        *band = Band::new(Shape::Bell, 40. * 1.9f32.powi(i as i32), if i % 2 == 0 { 4. } else { -3. }, 1.2);
    }
    let mut eq = Output::new(RATE, 2, out).unwrap();
    report("Output, 10-band equalizer", eq.latency(), &source, |b| eq.process(b));
    out.correction = out.eq;
    out.leveling = 60.;
    let mut everything = Output::new(RATE, 2, out).unwrap();
    report("Output, 20 bands and leveling", everything.latency(), &source, |b| everything.process(b));
}
