// Session-only test signal. Never stored in mic profiles or startup settings.
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};
pub const RATE: u32 = 48000;
#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestInput {
    pub file: bool,
    pub hz: u32,
    pub cable: bool,
}
pub struct Signal {
    pub samples: Option<Arc<Vec<f32>>>,
    pub hz: Arc<AtomicU32>,
    cursor: usize,
    phase: f64,
}
impl Signal {
    pub fn new(samples: Option<Arc<Vec<f32>>>, hz: Arc<AtomicU32>) -> Self {
        Self {
            samples,
            hz,
            cursor: 0,
            phase: 0.,
        }
    }
    pub fn sample(&mut self) -> f32 {
        if let Some(data) = &self.samples {
            let x = data[self.cursor];
            self.cursor = (self.cursor + 1) % data.len();
            return x;
        }
        let sample = self.phase.sin() as f32 * 0.1;
        self.phase = (self.phase
            + std::f64::consts::TAU * self.hz.load(Ordering::Relaxed).clamp(50, 2000) as f64
                / RATE as f64)
            % std::f64::consts::TAU;
        sample
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adjustable_tone_through_mic() {
        let hz = Arc::new(AtomicU32::new(440));
        let mut signal = Signal::new(None, hz.clone());
        let mut fx = crate::mic::Effects::default();
        fx.gain = 6;
        let mut dsp = crate::windows_dsp::Processor::new(&fx, RATE);
        for frequency in [110, 440, 880, 2000] {
            hz.store(frequency, Ordering::Relaxed);
            let out: Vec<_> = (0..RATE).map(|_| dsp.process(signal.sample())).collect();
            let cycles = out.windows(2).filter(|p| p[0] <= 0. && p[1] > 0.).count();
            assert!(cycles.abs_diff(frequency as usize) <= 1);
            assert!((out.iter().copied().fold(0., f32::max) - 0.199526).abs() < 0.001);
        }
    }
    #[test]
    fn loop_repeats_independent_of_pitch() {
        let mut s = Signal::new(
            Some(Arc::new(vec![0.4, -0.1])),
            Arc::new(AtomicU32::new(300)),
        );
        assert_eq!([s.sample(), s.sample(), s.sample()], [0.4, -0.1, 0.4]);
    }
}
