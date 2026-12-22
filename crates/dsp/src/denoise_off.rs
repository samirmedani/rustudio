//! Stands for the noise reduction where it is left out: the website does without the networks.

pub struct NoiseReduction;

impl NoiseReduction {
    pub fn new(_rate: u32, _channels: usize, _strength: f32, _quick: bool) -> Self {
        Self
    }

    pub fn begin(&mut self, _strength: f32, _quick: bool) {}

    pub fn stop(&mut self) {}

    pub fn run<const W: usize>(&mut self, _frames: &mut [[f32; W]], _strength: f32, _quick: bool) {}

    pub fn latency(&self) -> usize {
        0
    }

    pub fn speech(&self) -> Option<f32> {
        None
    }
}
