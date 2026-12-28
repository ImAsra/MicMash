// RNNoise operates on 10 ms frames at 48 kHz, in signed 16-bit PCM units.
use crate::{
    mic::{Cleanup, Effects},
    windows_dsp,
};
use nnnoiseless::DenoiseState;

pub struct Processor {
    cleanup: Option<Box<Suppressor>>,
    effects: windows_dsp::Processor,
}
impl Processor {
    pub fn new(fx: &Effects, rate: u32, noise: bool) -> Self {
        Self {
            cleanup: (noise && !fx.bypass && fx.cleanup.dry < 100)
                .then(|| Box::new(Suppressor::new(rate, &fx.cleanup))),
            effects: windows_dsp::Processor::new(fx, rate),
        }
    }
    pub fn process(&mut self, sample: f32) -> f32 {
        let input = match &mut self.cleanup {
            Some(s) => s.tick(sample),
            None => sample,
        };
        self.effects.process(input)
    }
}
const N: usize = 480;
struct Suppressor {
    model: Box<DenoiseState<'static>>,
    opts: Cleanup,
    input: Vec<f32>,
    output: Vec<f32>,
    previous: [f32; N],
    index: usize,
    // Delay the samples, not voice detection. Hold the gate long enough to
    // release all buffered speech, including the final syllable.
    delayed: Vec<(f32, f32)>,
    pos: usize,
    remaining: usize,
    gate: f32,
}
fn interpolate(data: &[f32], i: usize, len: usize) -> f32 {
    let t = i * data.len();
    let j = t / len;
    data[j] + (data[(j + 1).min(data.len() - 1)] - data[j]) * (t % len) as f32 / len as f32
}
impl Suppressor {
    fn new(rate: u32, opts: &Cleanup) -> Self {
        let size = ((rate + 50) / 100).max(1) as usize;
        Self {
            model: DenoiseState::new(),
            opts: opts.clone(),
            input: vec![0.; size],
            output: vec![0.; size],
            previous: [0.; N],
            index: 0,
            delayed: vec![(0., 0.); opts.retro.min(200) as usize * 48],
            pos: 0,
            remaining: 0,
            gate: 0.,
        }
    }
    fn tick(&mut self, x: f32) -> f32 {
        let y = self.output[self.index];
        self.input[self.index] = if x.is_finite() {
            x.clamp(-1., 1.) * 32768.
        } else {
            0.
        };
        self.index += 1;
        if self.index == self.input.len() {
            self.index = 0;
            let frame = std::array::from_fn(|i| interpolate(&self.input, i, N));
            let mut wet = [0.; N];
            let prob = self.model.process_frame(&mut wet, &frame);
            if prob * 100. >= self.opts.sensitivity.min(99) as f32 {
                self.remaining = N + self.delayed.len() + 48 * self.opts.grace.min(1000) as usize;
            }
            let dry = self.opts.dry as f32 * 0.01;
            for (i, sample) in wet.iter_mut().enumerate() {
                let mut pair = (*sample, self.previous[i]);
                if !self.delayed.is_empty() {
                    std::mem::swap(&mut pair, &mut self.delayed[self.pos]);
                    self.pos = (self.pos + 1) % self.delayed.len();
                }
                self.gate += (if self.remaining > 0 { 1. } else { 0. } - self.gate) * 0.01;
                self.remaining = self.remaining.saturating_sub(1);
                *sample = (pair.0 * self.gate * (1. - dry) + pair.1 * dry) / 32768.;
            }
            self.previous = frame;
            let len = self.output.len();
            for (i, y) in self.output.iter_mut().enumerate() {
                *y = interpolate(&wet, i, len)
            }
        }
        y
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dry_and_bypass_never_buffer() {
        let mut f = Effects::default();
        for (on, dry, bypass) in [(false, 0, false), (true, 100, false), (true, 0, true)] {
            f.bypass = bypass;
            f.cleanup.dry = dry;
            assert_eq!(Processor::new(&f, 44100, on).process(0.123), 0.123);
        }
    }
    #[test]
    fn suppresses_stationary_noise_at_common_rates() {
        for rate in [44100, 48000, 96000] {
            let mut f = Effects::default();
            f.cleanup.retro = 5;
            let mut p = Processor::new(&f, rate, true);
            let mut seed = 123u32;
            let mut power = 0.;
            for _ in 0..rate / 4 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let x = (seed as i32 as f32 / i32::MAX as f32) * 0.04;
                let y = p.process(x);
                assert!(y.is_finite());
                power += y * y;
            }
            assert!(power / (rate as f32 / 4.) < 0.00025);
        }
    }
}
