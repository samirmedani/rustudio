//! Soundboard: plays sounds in the headphones and adds them to the microphone.
//!
//! The output gives the pace. The microphone has its own clock, so the speed of what goes there is
//! corrected by less than anyone can hear. Nothing runs, and no stream is open, when nothing plays.

use rustudio_audio::com::Com;
use rustudio_audio::stream::{Options, Player, Priority};
use rustudio_audio::{Devices, Result};
use rustudio_core::protocol::{Failure, Playing};
use rustudio_core::settings::Pad;
use rustudio_core::wav;
use rustudio_dsp::db_to_gain;
use rustudio_dsp::limiter::Limiter;
use rustudio_dsp::resample::Resampler;
use rustudio_link::Link;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

const RATE: f32 = wav::RATE as f32;
/// Frames mixed at a time: one millisecond.
const BLOCK: usize = 48;
/// The stream stays open a moment after the last sound: the next one starts at once.
const LINGER: Duration = Duration::from_secs(2);
/// Sounds kept in memory, and for how long.
const CACHE: usize = 16 << 20;
const REMEMBER: Duration = Duration::from_secs(60);
/// Fade of a sound stopped before its end, in frames.
const FADE: f32 = 0.012 * RATE;
/// Sound sent to the microphone in advance, in seconds.
const LEAD: f64 = 0.03;
/// Without any move of its clock for that long, nobody listens to the microphone.
const DEAF: Duration = Duration::from_millis(300);

type Sound = Arc<[[i16; 2]]>;

pub enum News {
    Playing(Vec<Playing>),
    Failed(Failure),
}

/// Where the sounds go and how loud.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mix {
    /// Output, or the default one.
    pub output: Option<String>,
    pub volume: f32,
    /// Microphones the sounds are added to.
    pub voices: Vec<String>,
    pub voice_volume: f32,
}

enum Command {
    Press(Pad, PathBuf),
    Start(Pad, std::io::Result<Sound>),
    Stop,
    Forget(u32),
    Mix(Mix),
}

pub struct Board {
    commands: Sender<Command>,
    mix: Mix,
}

impl Board {
    pub fn new(tell: impl Fn(News) + Send + 'static) -> Self {
        let (commands, inbox) = channel();
        let back = commands.clone();
        std::thread::spawn(move || {
            let _com = Com::new();
            Deck { back, tell: Box::new(tell), mix: Mix::default(), voices: Vec::new(), cache: Vec::new() }
                .run(&inbox);
        });
        Self { commands, mix: Mix::default() }
    }

    /// A press on a pad: plays its sound, or stops it.
    pub fn press(&self, pad: Pad, folder: &Path) {
        let _ = self.commands.send(Command::Press(pad, folder.to_path_buf()));
    }

    pub fn stop(&self) {
        let _ = self.commands.send(Command::Stop);
    }

    /// The pad has been removed.
    pub fn forget(&self, pad: u32) {
        let _ = self.commands.send(Command::Forget(pad));
    }

    pub fn set(&mut self, mix: Mix) {
        if self.mix != mix {
            self.mix = mix.clone();
            let _ = self.commands.send(Command::Mix(mix));
        }
    }
}

struct Voice {
    pad: u32,
    sound: Sound,
    at: usize,
    gain: f32,
    repeat: bool,
    /// Goes from 1 to 0 once the sound has to stop.
    level: f32,
    stopping: bool,
}

struct Deck {
    back: Sender<Command>,
    tell: Box<dyn Fn(News)>,
    mix: Mix,
    voices: Vec<Voice>,
    /// By file name, the last used at the end.
    cache: Vec<(String, Sound)>,
}

impl Deck {
    fn run(&mut self, inbox: &Receiver<Command>) {
        loop {
            let command = if self.cache.is_empty() {
                inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
            } else {
                inbox.recv_timeout(REMEMBER)
            };
            match command {
                Ok(command) => self.obey(command),
                Err(RecvTimeoutError::Timeout) => self.cache.clear(),
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if !self.voices.is_empty()
                && let Err(e) = self.play(inbox)
            {
                rustudio_system::log!("soundboard: {e}");
                self.voices.clear();
                self.report();
                (self.tell)(News::Failed(Failure::Other(e.message())));
            }
        }
    }

    fn obey(&mut self, command: Command) {
        match command {
            Command::Press(pad, folder) => {
                if pad.toggle && self.voices.iter().any(|v| v.pad == pad.id && !v.stopping) {
                    self.end(|v| v.pad == pad.id);
                } else if let Some(at) = self.cache.iter().position(|(f, _)| *f == pad.file) {
                    let kept = self.cache.remove(at);
                    let sound = kept.1.clone();
                    self.cache.push(kept);
                    self.start(&pad, sound);
                } else {
                    // Long sounds take a moment to load: the others must not wait for them.
                    let back = self.back.clone();
                    std::thread::spawn(move || {
                        let sound = wav::read(&folder.join(&pad.file)).map(Sound::from);
                        let _ = back.send(Command::Start(pad, sound));
                    });
                }
            }
            Command::Start(pad, Ok(sound)) => {
                self.keep(&pad, &sound);
                self.start(&pad, sound);
            }
            Command::Start(pad, Err(e)) => {
                rustudio_system::log!("sound {}: {e}", pad.file);
                (self.tell)(News::Failed(Failure::NotASound));
            }
            Command::Stop => self.end(|_| true),
            Command::Forget(pad) => self.end(|v| v.pad == pad),
            Command::Mix(mix) => self.mix = mix,
        }
    }

    fn keep(&mut self, pad: &Pad, sound: &Sound) {
        self.cache.push((pad.file.clone(), sound.clone()));
        let size = |s: &Sound| std::mem::size_of_val(&s[..]);
        while self.cache.iter().map(|(_, s)| size(s)).sum::<usize>() > CACHE {
            self.cache.remove(0);
        }
    }

    fn start(&mut self, pad: &Pad, sound: Sound) {
        self.end(|v| v.pad == pad.id);
        if sound.is_empty() {
            return;
        }
        self.voices.push(Voice {
            pad: pad.id,
            sound,
            at: 0,
            gain: db_to_gain(pad.gain),
            repeat: pad.repeat,
            level: 1.,
            stopping: false,
        });
        self.report();
    }

    fn end(&mut self, which: impl Fn(&Voice) -> bool) {
        self.voices.iter_mut().filter(|v| which(v)).for_each(|v| v.stopping = true);
        self.report();
    }

    fn report(&self) {
        let playing = self.voices.iter().filter(|v| !v.stopping);
        let one = |v: &Voice| Playing { pad: v.pad, at: v.at as f32 / RATE };
        (self.tell)(News::Playing(playing.map(one).collect()));
    }

    /// Adds every sound to a block of silence. True when one of them has come to its end.
    fn fill(&mut self, block: &mut [[f32; 2]; BLOCK]) -> bool {
        for voice in &mut self.voices {
            for frame in block.iter_mut() {
                if voice.at == voice.sound.len() {
                    if !voice.repeat {
                        break;
                    }
                    voice.at = 0;
                }
                if voice.stopping {
                    voice.level -= 1. / FADE;
                    if voice.level <= 0. {
                        break;
                    }
                }
                let gain = voice.gain * voice.level / 32_767.;
                let [l, r] = voice.sound[voice.at];
                frame[0] += f32::from(l) * gain;
                frame[1] += f32::from(r) * gain;
                voice.at += 1;
            }
        }
        let before = self.voices.len();
        self.voices.retain(|v| v.level > 0. && (v.repeat || v.at < v.sound.len()));
        self.voices.len() != before
    }

    /// Plays until nothing is left, then a little longer.
    fn play(&mut self, inbox: &Receiver<Command>) -> Result<()> {
        let devices = Devices::new()?;
        let mut stage = Stage::open(&devices, &self.mix)?;
        let _priority = Priority::new();
        let mut silent: Option<Instant> = None;
        stage.player.start()?;
        loop {
            stage.player.wait(200);
            while let Ok(command) = inbox.try_recv() {
                self.obey(command);
            }
            if self.mix.output.as_deref().is_some_and(|id| id != stage.player.device()) {
                stage = Stage::open(&devices, &self.mix)?;
                stage.player.start()?;
            }
            let mix = self.mix.clone();
            stage.follow(&mix);
            let mut ended = false;
            stage.feed(&mix, |block| ended |= self.fill(block))?;
            if ended {
                self.report();
            }
            if !self.voices.is_empty() {
                silent = None;
            } else if silent.get_or_insert_with(Instant::now).elapsed() > LINGER {
                return Ok(());
            }
        }
    }
}

/// Streams open while something plays.
struct Stage {
    player: Player,
    limiter: Limiter,
    /// To the rate of the output, unless it is the one of the sounds.
    resamplers: Option<[Resampler; 2]>,
    ready: Vec<[f32; 2]>,
    volume: f32,
    voices: Vec<Microphone>,
}

impl Stage {
    fn open(devices: &Devices, mix: &Mix) -> Result<Self> {
        let player = Player::open(devices, mix.output.as_deref(), Options::default())?;
        player.name("Rustudio");
        let rate = player.rate();
        Ok(Self {
            player,
            limiter: Limiter::new(wav::RATE),
            resamplers: (rate != wav::RATE).then(|| [(); 2].map(|()| Resampler::new(wav::RATE, rate))),
            ready: Vec::new(),
            volume: mix.volume,
            voices: Vec::new(),
        })
    }

    /// Opens and closes the way to the microphones.
    fn follow(&mut self, mix: &Mix) {
        self.voices.retain(|v| mix.voices.contains(&v.guid));
        for guid in &mix.voices {
            if !self.voices.iter().any(|v| v.guid == *guid)
                && let Some(link) = rustudio_link::path_of(&rustudio_link::folder(), guid)
                    .and_then(|path| Link::open(&path).ok())
            {
                self.voices.push(Microphone::new(guid.clone(), link));
            }
        }
    }

    /// Fills the output with blocks given by `source`, and sends the same ones to the microphones.
    fn feed(&mut self, mix: &Mix, mut source: impl FnMut(&mut [[f32; 2]; BLOCK])) -> Result<()> {
        let frames = self.player.room()?;
        while self.ready.len() < frames {
            let mut block = [[0.; 2]; BLOCK];
            source(&mut block);
            self.limiter.run(&mut block, 0.98);
            for voice in &mut self.voices {
                voice.push(&block, mix.voice_volume);
            }
            for frame in &mut block {
                // Towards a new volume in a few milliseconds.
                self.volume += (mix.volume - self.volume) * 0.01;
                *frame = frame.map(|x| x * self.volume);
            }
            match &mut self.resamplers {
                None => self.ready.extend_from_slice(&block),
                Some([left, right]) => {
                    let start = self.ready.len();
                    for frame in &block {
                        left.push(frame[0], |x| self.ready.push([x, 0.]));
                    }
                    let mut at = start;
                    for frame in &block {
                        right.push(frame[1], |x| {
                            self.ready[at][1] = x;
                            at += 1;
                        });
                    }
                }
            }
        }
        let channels = self.player.channels();
        self.player.write(frames, |buffer| {
            buffer.fill(0.);
            for (out, frame) in buffer.chunks_exact_mut(channels).zip(&self.ready) {
                match out {
                    [mono] => *mono = (frame[0] + frame[1]) * 0.5,
                    [left, right, ..] => (*left, *right) = (frame[0], frame[1]),
                    [] => {}
                }
            }
        })?;
        self.ready.drain(..frames);
        Ok(())
    }
}

/// A microphone that receives the sounds, through its audio effect.
struct Microphone {
    guid: String,
    link: Link,
    rate: u32,
    resampler: Resampler,
    waiting: Vec<f32>,
    clock: u64,
    moved: Instant,
    live: bool,
    /// Smoothed distance to the wanted lead, in seconds.
    drift: f64,
}

impl Microphone {
    fn new(guid: String, link: Link) -> Self {
        Self {
            guid,
            rate: wav::RATE,
            resampler: Resampler::new(wav::RATE, wav::RATE),
            waiting: Vec::new(),
            clock: link.clock(),
            // Somebody may be listening: the first sound must not lose its attack.
            moved: Instant::now(),
            live: false,
            drift: 0.,
            link,
        }
    }

    fn push(&mut self, block: &[[f32; 2]; BLOCK], volume: f32) {
        let clock = self.link.clock();
        if clock != self.clock {
            (self.clock, self.moved) = (clock, Instant::now());
        } else if self.moved.elapsed() > DEAF {
            if self.live {
                self.silence();
            }
            return;
        }
        let rate = self.link.status().rate;
        if rate == 0 {
            return;
        }
        if rate != self.rate {
            (self.rate, self.resampler) = (rate, Resampler::new(wav::RATE, rate));
        }
        // The first time, or after a delay so long that the microphone ran out of sound.
        if !self.live || self.link.pending_sounds() == 0 {
            self.link.begin_sounds((f64::from(rate) * LEAD) as usize);
            (self.live, self.drift) = (true, 0.);
        }
        let ahead = self.link.pending_sounds() as f64 / f64::from(rate);
        self.drift += (ahead - LEAD - self.drift) * 0.002;
        self.resampler.adjust(1. - (self.drift * 0.2).clamp(-0.002, 0.002));
        for frame in block {
            let x = (frame[0] + frame[1]) * 0.5 * volume;
            self.resampler.push(x, |y| self.waiting.push(y));
        }
        let taken = self.link.add_sounds(&self.waiting);
        self.waiting.drain(..taken);
    }

    fn silence(&mut self) {
        self.link.stop_sounds();
        self.live = false;
        self.waiting.clear();
    }
}

impl Drop for Microphone {
    fn drop(&mut self) {
        // What has already been sent plays to its end, unless the microphone sleeps: the sound
        // would come out the next time somebody opens it.
        if self.live && self.moved.elapsed() > DEAF {
            self.silence();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck() -> (Deck, Receiver<News>) {
        let (back, _) = channel();
        let (tell, news) = channel();
        let tell = Box::new(move |n| drop(tell.send(n)));
        (Deck { back, tell, mix: Mix::default(), voices: Vec::new(), cache: Vec::new() }, news)
    }

    fn sound(frames: usize) -> Sound {
        vec![[16_384, -16_384]; frames].into()
    }

    fn pad(id: u32) -> Pad {
        Pad { id, file: format!("{id}.wav"), ..Pad::default() }
    }

    #[test]
    fn sounds_add_up_and_end_by_themselves() {
        let (mut deck, news) = deck();
        deck.start(&pad(1), sound(BLOCK));
        deck.start(&pad(2), sound(BLOCK * 2));
        let mut block = [[0.; 2]; BLOCK];
        assert!(deck.fill(&mut block), "the first one is over");
        assert!((block[10][0] - 1.).abs() < 1e-3 && (block[10][1] + 1.).abs() < 1e-3);
        let mut block = [[0.; 2]; BLOCK];
        assert!(deck.fill(&mut block) && deck.voices.is_empty());
        assert!((block[BLOCK - 1][0] - 0.5).abs() < 1e-3);
        let told = news.try_iter().filter(|n| matches!(n, News::Playing(p) if p.len() == 2)).count();
        assert_eq!(told, 1);
    }

    #[test]
    fn a_stopped_sound_fades_and_a_repeated_one_goes_on() {
        let (mut deck, _news) = deck();
        deck.start(&Pad { repeat: true, ..pad(1) }, sound(30));
        for _ in 0..100 {
            let mut block = [[0.; 2]; BLOCK];
            assert!(!deck.fill(&mut block));
            assert!(block.iter().all(|f| (f[0] - 0.5).abs() < 1e-3));
        }
        deck.end(|_| true);
        let (mut last, mut blocks) = (0.5, 0);
        while !deck.voices.is_empty() {
            let mut block = [[0.; 2]; BLOCK];
            deck.fill(&mut block);
            for frame in block {
                assert!(frame[0] <= last + 1e-6 && last - frame[0] < 0.01, "a click");
                last = frame[0];
            }
            blocks += 1;
        }
        assert!(last == 0. && (12..=13).contains(&blocks), "{last} {blocks}");
    }

    #[test]
    fn memory_stays_small() {
        let (mut deck, _news) = deck();
        for id in 1..=6 {
            deck.keep(&pad(id), &sound(1 << 20));
        }
        assert_eq!(deck.cache.len(), 4);
        assert_eq!(deck.cache.last().unwrap().0, "6.wav");
        deck.keep(&pad(7), &sound(5 << 20));
        assert!(deck.cache.is_empty(), "too long to be kept");
    }
}
