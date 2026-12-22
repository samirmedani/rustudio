//! Sound made and heard for real, and how loud it is. Every level is in dBFS.

use rustudio_audio::com::Com;
use rustudio_audio::stream::{Options, Player, Priority, Recorder};
use rustudio_audio::{Device, Devices, Flow, Role};
use std::f64::consts::{PI, TAU};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub fn db(x: f64) -> f64 {
    20. * x.max(1e-9).log10()
}

pub fn gain(db: f64) -> f64 {
    10f64.powf(db / 20.)
}

pub fn rms(signal: &[f32]) -> f64 {
    (signal.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / signal.len().max(1) as f64).sqrt()
}

/// Amplitude of a sine in a signal, by projection on its exact frequency. The window keeps the other
/// tones out.
pub fn amplitude(signal: &[f32], hz: f64, rate: f64) -> f64 {
    let (mut re, mut im, mut sum) = (0., 0., 0.);
    for (i, x) in signal.iter().enumerate() {
        let window = 0.5 - 0.5 * (TAU * (i as f64 + 0.5) / signal.len() as f64).cos();
        let a = TAU * hz * i as f64 / rate;
        re += window * f64::from(*x) * a.cos();
        im += window * f64::from(*x) * a.sin();
        sum += window;
    }
    2. * (re * re + im * im).sqrt() / f64::max(sum, 1.)
}

/// Device with this text in its name.
pub fn find(devices: &Devices, flow: Flow, name: &str) -> Device {
    let name = name.to_lowercase();
    let all = devices.list(flow).expect("list of devices");
    let found =
        all.into_iter().find(|d| format!("{} {} {}", d.name, d.adapter, d.id).to_lowercase().contains(&name));
    found.unwrap_or_else(|| panic!("no device « {name} »"))
}

/// A sine that never jumps, from one block to the next.
pub struct Tone {
    pub hz: f64,
    pub level: f64,
    n: u64,
}

impl Tone {
    pub fn new(hz: f64, level: f64) -> Self {
        Self { hz, level, n: 0 }
    }

    pub fn fill(&mut self, player: &Player, frames: usize) -> rustudio_audio::Result<()> {
        let (gain, rate) = (gain(self.level), f64::from(player.rate()));
        player.write(frames, |buffer| {
            for frame in buffer.chunks_exact_mut(player.channels()) {
                frame.fill((gain * (TAU * self.hz * self.n as f64 / rate).sin()) as f32);
                self.n += 1;
            }
        })
    }
}

/// Plays a tone like an ordinary program: on the default output Windows gives it, wherever that is.
pub fn play_on_default(devices: &Devices, tone: &mut Tone, seconds: f64, options: Options) {
    let end = Instant::now() + Duration::from_secs_f64(seconds);
    let _priority = Priority::new();
    while Instant::now() < end {
        let id = devices.default(Flow::Output, Role::Main).ok().flatten();
        let player = id.as_ref().and_then(|_| Player::open(devices, id.as_deref(), options).ok());
        let Some(player) = player else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        println!("{}", id.as_deref().unwrap_or_default());
        let mut looked = Instant::now();
        let playing = player.start();
        while playing.is_ok() && Instant::now() < end {
            if player.room().and_then(|room| tone.fill(&player, room)).is_err() {
                break;
            }
            if looked.elapsed() > Duration::from_millis(200) {
                looked = Instant::now();
                if devices.default(Flow::Output, Role::Main).ok().flatten() != id {
                    break;
                }
            }
            player.wait(100);
        }
    }
}

/// Hears an input for as long as it lives.
pub struct Ear {
    pub rate: f64,
    heard: Arc<Mutex<Vec<f32>>>,
    cuts: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Ear {
    pub fn open(input: &str) -> Self {
        let heard = Arc::new(Mutex::new(Vec::new()));
        let (cuts, stop) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
        let (tell, told) = std::sync::mpsc::channel();
        let thread = std::thread::spawn({
            let (heard, cuts, stop, input) = (heard.clone(), cuts.clone(), stop.clone(), input.to_owned());
            move || {
                let _com = Com::new();
                let _priority = Priority::new();
                let mut rate = Some(tell);
                while !stop.load(Relaxed) {
                    let _ = record(&input, &heard, &cuts, &stop, &mut rate);
                    // The device has gone, or the audio service has started again.
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        });
        let rate = told.recv_timeout(Duration::from_secs(10)).expect("the input does not answer");
        Self { rate, heard, cuts, stop, thread: Some(thread) }
    }

    /// The next sound, `ms` milliseconds of it.
    pub fn listen(&self, ms: u64) -> Vec<f32> {
        self.heard.lock().unwrap().clear();
        let wanted = (self.rate * ms as f64 / 1_000.) as usize;
        let end = Instant::now() + Duration::from_millis(ms * 3 + 2_000);
        loop {
            std::thread::sleep(Duration::from_millis(5));
            let mut heard = self.heard.lock().unwrap();
            if heard.len() >= wanted || Instant::now() > end {
                let mut sound = std::mem::take(&mut *heard);
                sound.truncate(wanted);
                return sound;
            }
        }
    }

    /// Level of a tone from now on: the middle one of three measurements, so that a cut in the sound
    /// of a virtual computer does not count.
    pub fn level(&self, hz: f64) -> f64 {
        let mut levels = [0; 3].map(|_| db(amplitude(&self.listen(150), hz, self.rate)));
        levels.sort_by(f64::total_cmp);
        levels[1]
    }

    /// Time until the level of a tone is within one decibel of `wanted`, and the level then.
    pub fn until(&self, hz: f64, wanted: f64, limit: Duration) -> Result<Duration, String> {
        let start = Instant::now();
        loop {
            let level = db(amplitude(&self.listen(60), hz, self.rate));
            if (level - wanted).abs() < 1. {
                return Ok(start.elapsed());
            }
            if start.elapsed() > limit {
                return Err(format!("{level:.1} dB at {hz} Hz instead of {wanted:.1}"));
            }
        }
    }

    /// Time until something louder than `level` arrives, within a second.
    pub fn first_sound(&self, level: f64) -> Option<Duration> {
        let threshold = gain(level) as f32;
        let at = self.listen(1_000).iter().position(|x| x.abs() > threshold)?;
        Some(Duration::from_secs_f64(at as f64 / self.rate))
    }

    pub fn cuts(&self) -> usize {
        self.cuts.swap(0, Relaxed)
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        let _ = self.thread.take().map(JoinHandle::join);
    }
}

fn record(
    input: &str,
    heard: &Mutex<Vec<f32>>,
    cuts: &AtomicUsize,
    stop: &AtomicBool,
    rate: &mut Option<std::sync::mpsc::Sender<f64>>,
) -> rustudio_audio::Result<()> {
    let recorder = Recorder::open(&Devices::new()?, Some(input), Options::default())?;
    recorder.start()?;
    if let Some(tell) = rate.take() {
        let _ = tell.send(f64::from(recorder.rate()));
    }
    let mut first = true;
    while !stop.load(Relaxed) {
        recorder.wait(100);
        recorder.read(|buffer, cut| {
            cuts.fetch_add(usize::from(cut && !first), Relaxed);
            first = false;
            let mut heard = heard.lock().unwrap();
            // Nobody is listening: keep the last seconds only.
            if heard.len() > 48_000 * 60 {
                heard.clear();
            }
            heard.extend(buffer.chunks_exact(recorder.channels()).map(|f| f[0]));
        })?;
    }
    Ok(())
}

/// What a cable, real or virtual, does to a tone.
pub struct Loop {
    pub sent: f64,
    pub received: f64,
    pub peak: f64,
    pub rms: f64,
    pub cuts: usize,
    /// Delay between the first sample written and the first one heard, in milliseconds.
    pub arrival: Option<f64>,
    pub output_period: usize,
    pub input_period: usize,
    pub rate: f64,
}

/// Sends half a second of silence then a tone to an output, and hears it on an input connected to it.
pub fn round_trip(
    devices: &Devices,
    out: &Device,
    input: &Device,
    (hz, level): (f64, f64),
    seconds: f64,
    options: Options,
) -> Loop {
    let recorder = Recorder::open(devices, Some(&input.id), options).expect("input");
    let player = Player::open(devices, Some(&out.id), Options { raw: false, ..options }).expect("output");
    let (rate, channels, output_period) = (f64::from(player.rate()), player.channels(), player.period());
    let gain = gain(level);
    let stop = AtomicBool::new(false);
    let mut heard = Vec::new();
    let mut cuts = 0;
    let started = Instant::now();
    std::thread::scope(|scope| {
        let stop = &stop;
        scope.spawn(move || {
            let _com = Com::new();
            let _priority = Priority::new();
            let mut n = 0u64;
            let mut fill = |player: &Player| {
                let frames = player.room().expect("output");
                let done = player.write(frames, |buffer| {
                    for frame in buffer.chunks_exact_mut(channels) {
                        let t = n as f64 / rate - 0.5;
                        frame.fill(if t < 0. { 0. } else { (gain * (TAU * hz * t).sin()) as f32 });
                        n += 1;
                    }
                });
                done.expect("writing");
            };
            fill(&player);
            player.start().expect("start");
            while !stop.load(Relaxed) {
                player.wait(200);
                fill(&player);
            }
        });
        let _priority = Priority::new();
        recorder.start().expect("start");
        while started.elapsed() < Duration::from_secs_f64(seconds) {
            recorder.wait(200);
            let read = recorder.read(|buffer, cut| {
                cuts += usize::from(cut && !heard.is_empty());
                heard.extend(buffer.chunks_exact(recorder.channels()).map(|f| f[0]));
            });
            // The player has to stop too, or the program would wait for it for ever.
            stop.store(read.is_err(), Relaxed);
            read.expect("reading");
        }
        stop.store(true, Relaxed);
    });
    let rate = f64::from(recorder.rate());
    let first = heard.iter().position(|x| x.abs() > gain as f32 * 0.02);
    let steady = &heard[heard.len().saturating_sub(rate as usize)..];
    Loop {
        sent: level,
        received: db(amplitude(steady, hz, rate)),
        peak: db(f64::from(steady.iter().fold(0f32, |m, x| m.max(x.abs())))),
        rms: db(rms(steady)),
        cuts,
        arrival: first.map(|i| i as f64 / rate * 1_000. - 500.),
        output_period,
        input_period: recorder.period(),
        rate,
    }
}

/// A short click, which has every frequency: handy to measure delays.
pub fn click(player: &Player) -> rustudio_audio::Result<()> {
    let length = player.rate() as usize / 500;
    player.write(length, |buffer| {
        for (i, frame) in buffer.chunks_exact_mut(player.channels()).enumerate() {
            frame.fill((0.5 * (PI * i as f64 / length as f64).sin()) as f32);
        }
    })
}
