//! Listening to one's own microphone in the headphones, with the shortest delay the devices allow.

use rustudio_audio::com::Com;
use rustudio_audio::stream::{Options, Player, Priority, Recorder, wait_any};
use rustudio_audio::{Devices, Result, device};
use rustudio_core::protocol::Failure;
use rustudio_dsp::resample::Bridge;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

pub enum News {
    /// Delay from the microphone to the headphones, in milliseconds.
    Delay(f32),
    Failed(Failure),
}

struct Shared {
    stop: AtomicBool,
    volume: AtomicU32,
}

/// Listens as long as it lives.
pub struct Monitor {
    pub guid: String,
    /// Complete identifiers of the devices in use.
    pub input: String,
    pub output: String,
    shared: Arc<Shared>,
}

impl Monitor {
    pub fn start(
        guid: String,
        input: String,
        output: String,
        volume: f32,
        tell: impl Fn(News) + Send + 'static,
    ) -> Self {
        let shared =
            Arc::new(Shared { stop: AtomicBool::new(false), volume: AtomicU32::new(volume.to_bits()) });
        std::thread::spawn({
            let (shared, input, output) = (shared.clone(), input.clone(), output.clone());
            move || {
                let _com = Com::new();
                if let Err(e) = listen(&shared, &input, &output, &tell) {
                    rustudio_system::log!("monitoring: {e}");
                    let gone = device::is_gone(&e);
                    tell(News::Failed(if gone { Failure::Unplugged } else { Failure::Other(e.message()) }));
                }
            }
        });
        Self { guid, input, output, shared }
    }

    pub fn set_volume(&self, volume: f32) {
        self.shared.volume.store(volume.to_bits(), Relaxed);
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
    }
}

fn listen(shared: &Shared, input: &str, output: &str, tell: &dyn Fn(News)) -> Result<()> {
    let devices = Devices::new()?;
    let fast = Options { fast: true, ..Options::default() };
    let recorder = Recorder::open(&devices, Some(input), fast)?;
    let player = Player::open(&devices, Some(output), fast)?;
    player.name("Rustudio");
    let mut bridge = Bridge::new(recorder.rate(), recorder.period(), player.rate());
    let (heard, played) = (recorder.channels(), player.channels());
    // Two periods: one being played, one ready.
    let wanted = player.period() * 2;
    let (mut mono, mut out) = (Vec::new(), Vec::new());
    let mut volume = 0.;
    let _priority = Priority::new();
    let start = Instant::now();
    let mut told = start - Duration::from_secs(60);
    recorder.start()?;
    player.start()?;
    while !shared.stop.load(Relaxed) {
        wait_any(&recorder, &player, 100);
        let now = start.elapsed().as_secs_f64();
        recorder.read(|buffer, _| {
            mono.clear();
            mono.extend(buffer.chunks_exact(heard).map(|f| f.iter().sum::<f32>() / heard as f32));
            bridge.push(&mono, now);
        })?;
        let queued = player.queued()?;
        let frames = wanted.saturating_sub(queued).min(player.room()?);
        out.resize(frames, 0.);
        bridge.pull(&mut out, now);
        let target = f32::from_bits(shared.volume.load(Relaxed));
        player.write(frames, |buffer| {
            for (frame, x) in buffer.chunks_exact_mut(played).zip(&out) {
                volume += (target - volume) * 0.002;
                frame.fill(x * volume);
            }
        })?;
        // The delay is only known once the reserve has settled, and hardly moves after that.
        let due = if start.elapsed() < Duration::from_secs(5) { 1 } else { 30 };
        if bridge.is_running() && start.elapsed().as_millis() > 500 && told.elapsed().as_secs() >= due {
            told = Instant::now();
            let ms = |frames: usize, rate: u32| frames as f32 * 1_000. / rate as f32;
            let arriving = ms(recorder.period(), recorder.rate());
            tell(News::Delay(arriving + bridge.delay_ms() + ms(wanted, player.rate())));
        }
    }
    Ok(())
}
