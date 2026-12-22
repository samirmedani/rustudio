//! Sample rate conversion, and the bridge between two devices whose clocks never quite agree.

const TAPS: usize = 32;
const PHASES: usize = 128;
/// Steps of the clock per sample: a rate can be corrected by a few parts per million.
const FINE: u64 = 1 << 20;

/// Converts one channel, sample by sample, with a windowed sinc. The clock only holds integers: the
/// number of samples stays exact, even after days.
pub struct Resampler {
    input: u64,
    output: u64,
    step: u64,
    phase: u64,
    table: Box<[[f32; TAPS]]>,
    /// History written twice: a continuous window is always there.
    ring: [f32; 2 * TAPS],
    pos: usize,
}

impl Resampler {
    pub fn new(input: u32, output: u32) -> Self {
        let cutoff = 0.94 * (f64::from(output) / f64::from(input)).min(1.);
        // One more phase than needed: the last one is always followed by another.
        let table = (0..=PHASES)
            .map(|phase| {
                let mut kernel: [f32; TAPS] = std::array::from_fn(|tap| {
                    let x = tap as f64 - 15. - phase as f64 / PHASES as f64;
                    let a = std::f64::consts::PI * x;
                    let window = 0.42 + 0.5 * (a / 16.).cos() + 0.08 * (a / 8.).cos();
                    let sinc = if a.abs() < 1e-9 { cutoff } else { (a * cutoff).sin() / a };
                    (window * sinc) as f32
                });
                let sum: f32 = kernel.iter().sum();
                kernel.iter_mut().for_each(|k| *k /= sum);
                // The window is read from the oldest sample to the newest.
                kernel.reverse();
                kernel
            })
            .collect();
        let output = u64::from(output) * FINE;
        Self {
            input: u64::from(input) * FINE,
            output,
            step: output,
            phase: 0,
            table,
            ring: [0.; 2 * TAPS],
            pos: 0,
        }
    }

    /// Delay in input samples.
    pub const DELAY: usize = 15;

    /// Produces slightly more or fewer samples than the rates say: `ratio` is close to 1.
    pub fn adjust(&mut self, ratio: f64) {
        self.step = (self.output as f64 * ratio) as u64;
    }

    /// Adds a sample and hands over those that become ready.
    #[inline]
    pub fn push(&mut self, sample: f32, mut emit: impl FnMut(f32)) {
        self.ring[self.pos] = sample;
        self.ring[self.pos + TAPS] = sample;
        self.pos = (self.pos + 1) % TAPS;
        self.phase += self.step;
        while self.phase >= self.input {
            self.phase -= self.input;
            // Part of an input sample left behind the output, between two phases of the table.
            let place = (self.phase as f64 / self.step as f64 * PHASES as f64).min(PHASES as f64 - 1e-6);
            let (at, between) = (place as usize, place.fract() as f32);
            let (a, b) = (&self.table[at], &self.table[at + 1]);
            let window = &self.ring[self.pos..self.pos + TAPS];
            let (mut x, mut y) = (0., 0.);
            for i in 0..TAPS {
                x += a[i] * window[i];
                y += b[i] * window[i];
            }
            emit(x + (y - x) * between);
        }
    }
}

/// Carries sound from one device to another. Each has its own clock: the bridge slowly corrects the
/// speed, by less than anyone can hear, to keep the smallest reserve that never runs out.
///
/// Times are in seconds, from any origin.
pub struct Bridge {
    resampler: Resampler,
    queue: Box<[f32]>,
    read: usize,
    len: usize,
    rate: f64,
    /// Time between two arrivals, and reserve wanted, in seconds.
    period: f64,
    target: f64,
    arrived: f64,
    left: f64,
    /// Smoothed difference with the target, and its sum over time.
    error: f64,
    sum: f64,
    running: bool,
    gain: f32,
    last: f32,
}

/// Room for the small delays of Windows, in seconds.
const MARGIN: f64 = 0.002;
/// Reserve in excess, in seconds, that is dropped at once instead of being caught up slowly.
const LATE: f64 = 0.02;

impl Bridge {
    /// `input_period` is the number of samples that arrive at a time.
    pub fn new(input: u32, input_period: usize, output: u32) -> Self {
        let period = input_period as f64 / f64::from(input);
        let target = period + MARGIN;
        Self {
            resampler: Resampler::new(input, output),
            queue: vec![0.; ((target * 8. + 0.1) * f64::from(output)) as usize].into(),
            read: 0,
            len: 0,
            rate: f64::from(output),
            period,
            target,
            arrived: 0.,
            left: 0.,
            error: 0.,
            sum: 0.,
            running: false,
            gain: 0.,
            last: 0.,
        }
    }

    /// Adds the sound that has just arrived.
    pub fn push(&mut self, samples: &[f32], now: f64) {
        let Self { resampler, queue, read, len, .. } = self;
        for x in samples {
            resampler.push(*x, |y| {
                if *len == queue.len() {
                    // Nobody takes the sound any more: the oldest goes.
                    *read = (*read + 1) % queue.len();
                    *len -= 1;
                }
                queue[(*read + *len) % queue.len()] = y;
                *len += 1;
            });
        }
        self.arrived = now;
    }

    /// Reserve if the sound came in continuously instead of by blocks, in seconds.
    fn reserve(&self, now: f64) -> f64 {
        self.len as f64 / self.rate + (now - self.arrived).clamp(0., 1.5 * self.period)
    }

    /// Fills a block. Silence until the reserve is there, and after an interruption.
    pub fn pull(&mut self, out: &mut [f32], now: f64) {
        let block = out.len() as f64 / self.rate;
        let extra = ((self.reserve(now) - block - self.target) * self.rate) as isize;
        if !self.running && extra >= 0 && self.len >= out.len() + extra as usize {
            // Starts with the exact reserve: whatever came before only adds delay.
            self.read = (self.read + extra as usize) % self.queue.len();
            self.len -= extra as usize;
            (self.running, self.error, self.gain, self.left) = (true, 0., 0., now);
        }
        // Too late after an interruption: one block of silence is heard less than an echo.
        if self.running && (self.len < out.len() || self.error > LATE) {
            self.running = false;
        }
        if !self.running {
            // The end of the sound, or its last value once nothing is left, faded rather than cut.
            for x in out {
                if self.len > 0 && self.gain > 0. {
                    self.last = self.next();
                }
                self.gain = (self.gain - 1. / 128.).max(0.);
                *x = self.last * self.gain;
            }
            return;
        }
        for x in out {
            self.gain = (self.gain + 1. / 256.).min(1.);
            self.last = self.next();
            *x = self.last * self.gain;
        }
        self.correct(now);
    }

    fn next(&mut self) -> f32 {
        let x = self.queue[self.read];
        self.read = (self.read + 1) % self.queue.len();
        self.len -= 1;
        x
    }

    /// Adapts the speed after a block. A second-order loop: it finds the difference between the two
    /// clocks in half a minute, and never wobbles.
    fn correct(&mut self, now: f64) {
        let elapsed = (now - self.left).clamp(0., 0.1);
        self.left = now;
        self.error += (self.reserve(now) - self.target - self.error) * (elapsed / 1.).min(1.);
        self.sum = (self.sum + self.error * elapsed * 0.01).clamp(-0.002, 0.002);
        self.resampler.adjust(1. - (self.error * 0.4 + self.sum).clamp(-0.004, 0.004));
    }

    /// Delay added by the bridge, in milliseconds.
    pub fn delay_ms(&self) -> f32 {
        ((self.target + self.error) * 1_000.) as f32
    }

    pub fn is_running(&self) -> bool {
        self.running
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn sine(hz: f64, rate: f64, n: usize) -> Vec<f32> {
        (0..n).map(|i| (TAU * hz * i as f64 / rate).sin() as f32 * 0.5).collect()
    }

    /// Level of what remains once the best sine at `hz` is removed, relative to it, in decibels.
    fn distortion(signal: &[f32], hz: f64, rate: f64) -> f64 {
        let (mut re, mut im) = (0., 0.);
        for (i, x) in signal.iter().enumerate() {
            let a = TAU * hz * i as f64 / rate;
            re += f64::from(*x) * a.cos();
            im += f64::from(*x) * a.sin();
        }
        let n = signal.len() as f64;
        let (re, im) = (2. * re / n, 2. * im / n);
        let rest: f64 = signal.iter().enumerate().fold(0., |sum, (i, x)| {
            let a = TAU * hz * i as f64 / rate;
            sum + (f64::from(*x) - re * a.cos() - im * a.sin()).powi(2)
        });
        10. * (rest / n / ((re * re + im * im) / 2.)).log10()
    }

    #[test]
    fn conversions_are_clean_and_exact() {
        for (input, output) in [(44_100, 48_000), (48_000, 44_100), (16_000, 48_000), (48_000, 96_000)] {
            let mut unit = Resampler::new(input, output);
            let mut out = Vec::new();
            for x in sine(1_000., f64::from(input), input as usize) {
                unit.push(x, |y| out.push(y));
            }
            assert_eq!(out.len(), output as usize, "{input} → {output}");
            let noise = distortion(&out[output as usize / 10..], 1_000., f64::from(output));
            assert!(noise < -80., "{input} → {output}: {noise:.1} dB");
        }
    }

    #[test]
    fn a_lower_rate_does_not_fold_high_sounds_back() {
        let mut unit = Resampler::new(48_000, 16_000);
        let mut out = Vec::new();
        for x in sine(11_000., 48_000., 48_000) {
            unit.push(x, |y| out.push(y));
        }
        let peak = out[2_000..].iter().fold(0f32, |m, x| m.max(x.abs()));
        assert!(peak < 0.002, "{peak}");
    }

    /// Two devices with their own clocks. Returns the interruptions, the delay at the end, and the
    /// last second of sound.
    fn simulate(
        ppm: f64,
        periods: (usize, usize),
        rates: (u32, u32),
        minutes: f64,
    ) -> (usize, f32, Vec<f32>) {
        let mut bridge = Bridge::new(rates.0, periods.0, rates.1);
        let real = f64::from(rates.0) * (1. + ppm * 1e-6);
        let mut seed = 7u32;
        // Windows is up to a millisecond late.
        let mut late = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            f64::from(seed >> 16) / 65_536. * 0.001
        };
        let (mut arrivals, mut departures) = (1usize, 0usize);
        let (mut arrival, mut departure) = (periods.0 as f64 / real, 0.0037);
        let (mut cuts, mut was) = (0, false);
        let mut last = Vec::new();
        let mut out = vec![0.; periods.1];
        while departure < minutes * 60. {
            if arrival <= departure {
                let hz = 440. / f64::from(rates.0);
                let first = (arrivals - 1) * periods.0;
                let block: Vec<f32> =
                    (0..periods.0).map(|i| (TAU * hz * (first + i) as f64).sin() as f32 * 0.5).collect();
                bridge.push(&block, arrival);
                arrivals += 1;
                arrival = (arrivals * periods.0) as f64 / real + late();
            } else {
                bridge.pull(&mut out, departure);
                cuts += usize::from(was && !bridge.is_running());
                was = bridge.is_running();
                departures += 1;
                departure = 0.0037 + (departures * periods.1) as f64 / f64::from(rates.1) + late();
                if departure > minutes * 60. - 1. {
                    last.extend_from_slice(&out);
                }
            }
        }
        (cuts, bridge.delay_ms(), last)
    }

    #[test]
    fn two_clocks_stay_together() {
        for ppm in [-300., 40., 300.] {
            for (periods, rates) in [
                ((480, 480), (48_000, 48_000)),
                ((336, 128), (48_000, 48_000)),
                ((160, 480), (16_000, 48_000)),
                ((441, 480), (44_100, 48_000)),
                ((480, 441), (48_000, 44_100)),
            ] {
                let (cuts, delay, last) = simulate(ppm, periods, rates, 1.5);
                assert_eq!(cuts, 0, "{ppm} ppm {periods:?} {rates:?}");
                let block = periods.0 as f32 / rates.0 as f32 * 1e3;
                assert!((delay - block - 2.).abs() < 0.5, "{ppm} ppm {periods:?}: {delay:.1} for {block:.1}");
                let noise = distortion(&last, 440. * (1. + ppm * 1e-6), f64::from(rates.1));
                // What remains is the correction itself: a few microseconds, far below anything audible.
                assert!(noise < -35., "{ppm} ppm {periods:?} {rates:?}: {noise:.1} dB");
            }
        }
    }

    #[test]
    fn an_interruption_ends_softly_and_the_sound_comes_back() {
        let mut bridge = Bridge::new(48_000, 480, 48_000);
        let (mut out, block, mut now) = (vec![0.; 480], vec![0.5; 480], 0.);
        let mut run = |bridge: &mut Bridge, blocks: usize, sound: bool| {
            let mut all = Vec::new();
            for _ in 0..blocks {
                now += 0.01;
                if sound {
                    bridge.push(&block, now);
                }
                bridge.pull(&mut out, now + 0.001);
                all.extend_from_slice(&out);
            }
            all
        };
        let first = run(&mut bridge, 50, true);
        assert!(bridge.is_running() && (first[first.len() - 1] - 0.5).abs() < 0.01);
        let end = run(&mut bridge, 6, false);
        assert!(!bridge.is_running() && end[end.len() - 480..].iter().all(|x| *x == 0.));
        let jump = end.windows(2).fold(0f32, |m, w| m.max((w[1] - w[0]).abs()));
        assert!(jump < 0.02, "{jump}");
        let again = run(&mut bridge, 50, true);
        assert!(bridge.is_running() && (again[again.len() - 1] - 0.5).abs() < 0.01);
    }

    #[test]
    fn what_an_interruption_adds_to_the_delay_leaves_within_a_second() {
        let mut bridge = Bridge::new(48_000, 480, 48_000);
        let (mut out, block, mut now) = (vec![0.; 480], vec![0.5; 480], 0.);
        let mut last = 0f32;
        for i in 0..200 {
            now += 0.01;
            bridge.push(&block, now);
            // The headphones ask for nothing during 60 ms, and the microphone goes on.
            if (50..56).contains(&i) {
                continue;
            }
            bridge.pull(&mut out, now + 0.001);
            for x in &out {
                assert!((x - last).abs() < 0.02, "{last} then {x}");
                last = *x;
            }
        }
        assert!(bridge.is_running() && bridge.delay_ms() < 13., "{}", bridge.delay_ms());
    }
}
