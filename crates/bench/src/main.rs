//! Measures the real sound of a computer: levels, delays, interruptions and processor time. One line
//! of JSON per result.
//!
//! The loop measurement needs an output connected to an input, by a cable or by a virtual one. Every
//! level is in dBFS and every device is found by a part of its name.

#![cfg(windows)]

mod agent;
mod live;
mod measure;
mod render;
mod usage;

use measure::{Tone, amplitude, db, find, rms};
use rustudio_audio::com::Com;
use rustudio_audio::policy::{Policy, Routes};
use rustudio_audio::session::Sessions;
use rustudio_audio::stream::{Options, Player, Priority, Recorder};
use rustudio_audio::{Devices, Flow, GUID, Level};
use rustudio_dsp::{Band, OutputParams, Shape, VoiceParams};
use rustudio_link::{Link, Tap};
use rustudio_system::process;
use std::f64::consts::TAU;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

const HELP: &str = "\
Sound
  bench list
  bench loop <output> <input> [hz] [level] [seconds] [fast] [raw] [call]
  bench play <output>|default [hz] [level] [seconds] [fast]
  bench listen <input> [seconds] [fast] [raw] [call]
  bench decode <file>
  bench render <file> <result.wav> [style=<name>] [voice=<file without noise>] [<field=value>\u{2026}]
Effect
  bench state output|input <device>
  bench set output|input <device> <field=value>\u{2026}
  bench inject <input> [raw] [call]
Windows
  bench sessions [seconds]
  bench volume <process> <volume>
  bench route <process> <output>|none
  bench visible output|input <device>
  bench usage <program.exe>|<process> [seconds]
Rustudio
  bench ask [--session <n>] [--listen <seconds>] [<json request>\u{2026}]
  bench live <output> <input> <agent.exe> [<scenario>\u{2026}]";

struct Arguments(Vec<String>);

impl Arguments {
    fn text(&self, i: usize) -> &str {
        self.0.get(i).map_or_else(
            || {
                eprintln!("{HELP}");
                std::process::exit(2)
            },
            String::as_str,
        )
    }
    fn number(&self, i: usize, default: f64) -> f64 {
        self.0.get(i).and_then(|s| s.parse().ok()).unwrap_or(default)
    }
    fn has(&self, name: &str) -> bool {
        self.0.iter().any(|a| a == name)
    }
    fn options(&self) -> Options {
        Options { fast: self.has("fast"), raw: self.has("raw"), calls: self.has("call") }
    }
}

fn flow(name: &str) -> Flow {
    if name == "output" { Flow::Output } else { Flow::Input }
}

fn main() {
    let mut args = Arguments(std::env::args().skip(1).collect());
    let _com = Com::new();
    let devices = Devices::new().expect("devices");
    match args.text(0) {
        "list" => {
            for flow in [Flow::Output, Flow::Input] {
                for d in devices.list(flow).unwrap() {
                    println!(
                        "{{\"flow\":\"{flow:?}\",\"id\":\"{}\",\"name\":\"{}\",\"adapter\":\"{}\",\"form\":\"{:?}\",\"default\":{},\"virtual\":{}}}",
                        d.id, d.name, d.adapter, d.form, d.default, d.virtual_cable
                    );
                }
            }
        }
        "loop" => {
            let out = find(&devices, Flow::Output, args.text(1));
            let input = find(&devices, Flow::Input, args.text(2));
            let tone = (args.number(3, 1_000.), args.number(4, -20.));
            let r = measure::round_trip(&devices, &out, &input, tone, args.number(5, 3.), args.options());
            println!(
                "{{\"hz\":{},\"sent_db\":{},\"received_db\":{:.2},\"peak_db\":{:.2},\"rms_db\":{:.2},\"cuts\":{},\"arrival_ms\":{},\"output_period\":{},\"input_period\":{},\"input_rate\":{}}}",
                tone.0,
                r.sent,
                r.received,
                r.peak,
                r.rms,
                r.cuts,
                r.arrival.map_or("null".into(), |ms| format!("{ms:.1}")),
                r.output_period,
                r.input_period,
                r.rate
            );
        }
        "play" => play(&devices, &args),
        "render" => render::run(args.text(1), args.text(2), &args.0[3..]),
        "usage" => {
            let name = args.text(1);
            let process = name.parse().ok().or_else(|| usage::find(name)).expect("a running program");
            let u = usage::of(process, Duration::from_secs_f64(args.number(2, 10.)));
            println!(
                "{{\"process\":{process},\"load_pct\":{:.3},\"private_mb\":{:.1},\"working_set_mb\":{:.1},\"handles\":{}}}",
                u.load, u.private, u.working_set, u.handles
            );
        }
        "ask" => {
            let mut rest = args.0.split_off(1);
            let mut option = |name: &str| {
                let at = rest.iter().position(|a| a == name)?;
                rest.drain(at..(at + 2).min(rest.len())).nth(1)
            };
            let session = option("--session").and_then(|n| n.parse().ok());
            let seconds = option("--listen").and_then(|n| n.parse().ok()).unwrap_or(0.3);
            agent::ask(session.unwrap_or_else(|| process::session(std::process::id())), seconds, &rest);
        }
        "live" => std::process::exit(live::run(args.text(1), args.text(2), args.text(3), &args.0[4..])),
        "window" => live::window(args.number(1, 5.)),
        "listen" => listen(&devices, &args),
        "inject" => inject(&devices, &args),
        "state" => state(&link(&devices, args.text(1), args.text(2))),
        "set" => set(&link(&devices, args.text(1), args.text(2)), &args.0[3..]),
        "sessions" => {
            let changes = std::sync::Arc::new(AtomicUsize::new(0));
            let seen = changes.clone();
            let mut sessions = Sessions::new(GUID::from_u128(1), move || {
                seen.fetch_add(1, Relaxed);
            });
            let end = Instant::now() + Duration::from_secs_f64(args.number(1, 0.));
            loop {
                sessions.refresh(&devices, &devices.list(Flow::Output).unwrap());
                std::thread::sleep(Duration::from_millis(200));
                if Instant::now() >= end {
                    break;
                }
            }
            for s in sessions.iter() {
                println!(
                    "{{\"process\":{},\"output\":\"{}\",\"active\":{},\"volume\":{:.3},\"muted\":{},\"peak\":{:.4}}}",
                    s.process,
                    s.output,
                    s.active,
                    s.level.volume,
                    s.level.muted,
                    s.peak()
                );
            }
            println!("{{\"changes\":{}}}", changes.load(Relaxed));
        }
        "volume" => {
            let mut sessions = Sessions::new(GUID::from_u128(1), || {});
            sessions.refresh(&devices, &devices.list(Flow::Output).unwrap());
            let volume = args.number(2, 1.) as f32;
            for s in sessions.iter_mut().filter(|s| f64::from(s.process) == args.number(1, -1.)) {
                println!("{:?}", s.set(Level { volume, muted: false }));
            }
        }
        "route" => {
            let routes = Routes::new().expect("routes");
            let process = args.number(1, 0.) as u32;
            if let Some(name) = args.0.get(2) {
                let id = (name != "none").then(|| find(&devices, Flow::Output, name).id);
                println!("{:?}", routes.set(process, Flow::Output, id.as_deref()));
            }
            println!("{:?}", routes.get(process, Flow::Output));
        }
        "decode" => {
            let begin = Instant::now();
            let sound = rustudio_audio::decode::decode(args.text(1).as_ref(), usize::MAX);
            println!("{:?} {} ms", sound.map(|s| s.len()), begin.elapsed().as_millis());
        }
        "visible" => {
            // Disables then enables a device, like the Sound panel.
            let device = find(&devices, flow(args.text(1)), args.text(2));
            let policy = Policy::new().expect("settings of Windows");
            for value in [false, true] {
                let begin = Instant::now();
                let done = policy.set_visible(&device.id, value);
                println!("{value}: {done:?} {} ms", begin.elapsed().as_millis());
            }
        }
        _ => println!("{HELP}"),
    }
}

fn play(devices: &Devices, args: &Arguments) {
    let mut tone = Tone::new(args.number(2, 1_000.), args.number(3, -20.));
    let seconds = args.number(4, 3.);
    if args.text(1) == "default" {
        return measure::play_on_default(devices, &mut tone, seconds, args.options());
    }
    let out = find(devices, Flow::Output, args.text(1));
    let player = Player::open(devices, Some(&out.id), args.options()).expect("output");
    let _priority = Priority::new();
    let end = Instant::now() + Duration::from_secs_f64(seconds);
    player.start().expect("start");
    while Instant::now() < end {
        tone.fill(&player, player.room().expect("output")).expect("writing");
        player.wait(200);
    }
    let (period, rate, channels) = (player.period(), player.rate(), player.channels());
    println!("{{\"period\":{period},\"rate\":{rate},\"channels\":{channels}}}");
}

fn listen(devices: &Devices, args: &Arguments) {
    let input = find(devices, Flow::Input, args.text(1));
    let recorder = Recorder::open(devices, Some(&input.id), args.options()).expect("input");
    let end = Instant::now() + Duration::from_secs_f64(args.number(2, 3.));
    let (mut total, mut cuts) = (0, 0);
    recorder.start().expect("start");
    while Instant::now() < end {
        recorder.wait(200);
        total += recorder.read(|_, cut| cuts += usize::from(cut)).expect("reading");
    }
    let (period, rate) = (recorder.period(), recorder.rate());
    println!("{{\"frames\":{total},\"cuts\":{cuts},\"period\":{period},\"rate\":{rate}}}");
}

/// Adds a chord to a microphone and measures what a program receives.
fn inject(devices: &Devices, args: &Arguments) {
    let input = find(devices, Flow::Input, args.text(1));
    let link = link(devices, "input", args.text(1));
    let recorder = Recorder::open(devices, Some(&input.id), args.options()).expect("input");
    let (rate, tones) = (f64::from(recorder.rate()), [440., 554.4, 659.3]);
    let (mut heard, mut n, end) = (Vec::new(), 0u64, Instant::now() + Duration::from_secs(5));
    recorder.start().expect("start");
    std::thread::sleep(Duration::from_millis(300));
    link.begin_sounds(rate as usize / 50);
    while Instant::now() < end {
        recorder.wait(200);
        recorder
            .read(|b, _| heard.extend(b.chunks_exact(recorder.channels()).map(|f| f[0])))
            .expect("reading");
        while link.pending_sounds() < rate as usize / 20 {
            let note = |i: u64, hz: f64| 0.1 * (TAU * hz * (n + i) as f64 / rate).sin();
            let block: Vec<f32> =
                (0..160).map(|i| tones.iter().map(|hz| note(i, *hz)).sum::<f64>() as f32).collect();
            n += link.add_sounds(&block) as u64;
        }
    }
    link.stop_sounds();
    let second =
        |i: usize| &heard[(i * rate as usize).min(heard.len())..((i + 1) * rate as usize).min(heard.len())];
    let level = |i: usize| tones.map(|hz| format!("{:.1}", db(amplitude(second(i), hz, rate)))).join(",");
    println!("{{\"sent\":-20.0,\"after_1_s\":[{}],\"after_3_s\":[{}]}}", level(1), level(3));
}

fn link(devices: &Devices, direction: &str, name: &str) -> Link {
    let device = find(devices, flow(direction), name);
    Link::open(&rustudio_link::path_of(&rustudio_link::folder(), &device.guid).unwrap()).expect("shared file")
}

fn state(link: &Link) {
    link.watch(3_000, true);
    std::thread::sleep(Duration::from_millis(100));
    let (before, mut at) = (link.status().callbacks, [link.heard(); 2]);
    let mut sound = [Vec::new(), Vec::new()];
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(100));
        for (i, tap) in [Tap::Before, Tap::After].into_iter().enumerate() {
            at[i] = link.listen(tap, at[i], &mut sound[i]);
        }
    }
    let s = link.status();
    println!(
        "{{\"calls_per_s\":{},\"process\":{},\"rate\":{},\"channels\":{},\"block\":{},\"latency\":{},\"faults\":{},\"mean_us\":{:.1},\"worst_us\":{:.1},\"load_pct\":{:.3},\"before_db\":{:.2},\"after_db\":{:.2}}}",
        s.callbacks.wrapping_sub(before),
        s.process,
        s.rate,
        s.channels,
        s.block,
        s.latency,
        s.faults,
        s.mean,
        s.worst,
        s.load() * 100.,
        db(rms(&sound[0])),
        db(rms(&sound[1])),
    );
}

/// Changes a setting of a voice. False: there is none of that name.
fn set_voice(voice: &mut VoiceParams, name: &str, x: f32) -> bool {
    match name {
        "on" => voice.on = x != 0.,
        "gain" => voice.gain = x,
        "denoise" => voice.denoise = x,
        "quick" => voice.denoise_quick = x != 0.,
        "low_cut" => voice.low_cut = x,
        "gate" => voice.gate.on = x != 0.,
        "muted" => voice.muted = x != 0.,
        _ => return false,
    }
    true
}

fn set(link: &Link, changes: &[String]) {
    let mut voice = VoiceParams { on: true, ..VoiceParams::default() };
    let mut output = OutputParams { on: true, ..OutputParams::default() };
    for change in changes {
        let (name, value) = change.split_once('=').expect("field=value");
        let x: f32 = value.parse().expect("number");
        let known = set_voice(&mut voice, name, x);
        match name {
            "on" => output.on = x != 0.,
            "gain" => output.preamp = x,
            "leveling" => output.leveling = x,
            "bell" => {
                // Bell of `x` dB at 1 kHz.
                voice.eq[2] = Band::new(Shape::Bell, 1_000., x, 1.);
                output.eq[2] = Band { on: true, ..Band::new(Shape::Bell, 1_000., x, 1.) };
            }
            _ => assert!(known, "unknown field: {name}"),
        }
    }
    match link.flow().unwrap() {
        Flow::Input => link.publish(&voice),
        Flow::Output => link.publish(&output),
    }
}
