// Windows capture only. No allocations, locks or UI calls in process().
use crate::mic::{Effects, Voice};
use std::f32::consts::TAU;

fn amp(db: f32) -> f32 {
    10f32.powf(db / 20.)
}
fn blend(a: f32, b: f32, p: u8) -> f32 {
    a + (b - a) * p.min(100) as f32 * 0.01
}
fn smooth(rate: f32, ms: f32) -> f32 {
    1. - (-1000. / (rate * ms.max(0.01))).exp()
}
fn follow(value: &mut f32, target: f32, up: f32, down: f32) -> f32 {
    *value += (target - *value) * if target > *value { up } else { down };
    *value
}

#[derive(Default)]
struct Filter {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}
enum Kind {
    Low,
    High,
    Peak(i16),
}
impl Filter {
    fn new(rate: f32, hz: u16, q: f32, kind: Kind) -> Self {
        let (s, c) = (TAU * (hz as f32 / rate).clamp(0.00001, 0.48)).sin_cos();
        let alpha = s / (2. * q.clamp(0.1, 20.));
        let (b, d) = match kind {
            Kind::High => ([(1. + c) / 2., -1. - c, (1. + c) / 2.], alpha),
            Kind::Low => ([(1. - c) / 2., 1. - c, (1. - c) / 2.], alpha),
            Kind::Peak(g) => {
                let a = amp(g.clamp(-18, 18) as f32 / 2.);
                ([1. + alpha * a, -2. * c, 1. - alpha * a], alpha / a)
            }
        };
        Self {
            b: b.map(|v| v / (1. + d)),
            a: [-2. * c / (1. + d), (1. - d) / (1. + d)],
            z: [0.; 2],
        }
    }
    fn tick(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z = [
            self.b[1] * x - self.a[0] * y + self.z[1],
            self.b[2] * x - self.a[1] * y,
        ];
        y
    }
}
struct Delay {
    buf: Vec<f32>,
    i: usize,
}
impl Delay {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.; len + 3],
            i: 0,
        }
    }
    fn push(&mut self, x: f32) {
        self.buf[self.i] = x;
        self.i = (self.i + 1) % self.buf.len()
    }
    fn read(&self, n: f32) -> f32 {
        let len = self.buf.len();
        let n = n.clamp(1., (len - 2) as f32);
        let i = (self.i + len - n as usize) % len;
        self.buf[i] + n.fract() * (self.buf[(i + len - 1) % len] - self.buf[i])
    }
}

// Normalized autocorrelation at ~6 kHz, evaluated every 10 ms for voiced frames.
struct Tuner {
    history: Delay,
    step: usize,
    count: usize,
    sum: f32,
    target: f32,
    shift: f32,
}
impl Tuner {
    fn tick(&mut self, x: f32, rate: f32, v: &Voice) -> f32 {
        self.sum += x;
        self.count += 1;
        if self.count == self.step {
            self.history.push(self.sum / self.step as f32);
            self.count = 0;
            self.sum = 0.;
            if self.history.i % 60 == 0 {
                let sr = rate / self.step as f32;
                let mut scores = [0f32; 128];
                for lag in 9..128 {
                    let (mut a, mut b, mut dot) = (0., 0., 0.);
                    for j in 1..=144 {
                        let p = self.history.read(j as f32);
                        let q = self.history.read((j + lag) as f32);
                        a += p * p;
                        b += q * q;
                        dot += p * q;
                    }
                    scores[lag] = dot / (a * b).sqrt().max(1e-5);
                }
                self.target = 0.;
                let best = scores.iter().copied().fold(0f32, f32::max);
                if let Some(i) = (10..127).find(|&i| {
                    scores[i] > 0.75
                        && scores[i] >= best * 0.96
                        && scores[i] > scores[i - 1]
                        && scores[i] >= scores[i + 1]
                }) {
                    let (a, b, c) = (scores[i - 1], scores[i], scores[i + 1]);
                    let freq = sr / (i as f32 + 0.5 * (a - c) / (a - 2. * b + c));
                    let note = 69. + 12. * (freq / v.reference.clamp(400, 480) as f32).log2();
                    let n = note.round() as i32;
                    let closest = (n - 2..=n + 2)
                        .filter(|k| {
                            let key = (k - v.root as i32).rem_euclid(12);
                            match v.scale {
                                1 => [0, 2, 4, 5, 7, 9, 11].contains(&key),
                                2 => [0, 2, 3, 5, 7, 8, 10].contains(&key),
                                _ => true,
                            }
                        })
                        .min_by(|a, b| {
                            (*a as f32 - note)
                                .abs()
                                .total_cmp(&(*b as f32 - note).abs())
                        })
                        .unwrap_or(n);
                    self.target = blend(0., closest as f32 - note, v.tune);
                }
            }
        }
        self.shift += (self.target - self.shift) * smooth(rate, v.speed as f32);
        self.shift
    }
}
struct Space {
    line: Delay,
    delay: f32,
    feedback: f32,
    lp: f32,
}
pub struct Processor {
    #[cfg(windows)]
    rack: Option<crate::windows_vst::Rack>,
    f: Effects,
    rate: f32,
    gain: f32,
    filters: Vec<Filter>,
    de: Filter,
    env: [f32; 4],
    hold: usize,
    gate: f64,
    open: bool,
    lim: Delay,
    phase: [f32; 4],
    pitch: Delay,
    chorus: Delay,
    echo: Delay,
    rooms: [Space; 4],
    tuner: Tuner,
}
impl Processor {
    pub fn new(f: &Effects, rate: u32) -> Self {
        let r = rate as f32;
        let v = &f.voice;
        let mut filters = Vec::new();
        if f.low_cut.enabled {
            filters.push(Filter::new(r, f.low_cut.hz, f.low_cut.q, Kind::High))
        }
        if f.eq.enabled {
            for b in &f.eq.bands {
                if b.gain != 0 {
                    filters.push(Filter::new(r, b.hz, b.q, Kind::Peak(b.gain)))
                }
            }
        }
        if v.enabled {
            if v.highpass > 20 {
                filters.push(Filter::new(r, v.highpass, 0.707, Kind::High))
            }
            if v.lowpass < 18000 {
                filters.push(Filter::new(r, v.lowpass, 0.707, Kind::Low))
            }
            if v.emphasis != 0 {
                filters.push(Filter::new(r, v.resonance, 1., Kind::Peak(v.emphasis)))
            }
        }
        let rooms = [0.0297, 0.0371, 0.0411, 0.0437].map(|s| {
            let time = s * (0.6 + v.room.min(100) as f32 * 0.014);
            Space {
                line: Delay::new((r * time) as usize),
                delay: r * time,
                feedback: amp(-60. * time / v.decay.clamp(0.2, 5.)),
                lp: 0.,
            }
        });
        Self {
            #[cfg(windows)]
            rack: if f.bypass {
                None
            } else {
                crate::windows_vst::Rack::new(&f.rack, rate)
            },
            f: f.clone(),
            rate: r,
            gain: amp(f.gain.clamp(-24, 18) as f32),
            filters,
            de: Filter::new(r, f.deesser.hz, 0.707, Kind::High),
            env: [0.; 4],
            hold: 0,
            gate: 0.,
            open: false,
            lim: Delay::new(rate as usize / 10),
            phase: [0.; 4],
            pitch: Delay::new(rate as usize / 16),
            chorus: Delay::new(rate as usize / 20),
            echo: Delay::new(rate as usize),
            rooms,
            tuner: Tuner {
                history: Delay::new(357),
                step: (r / 6000.).round().max(1.) as usize,
                count: 0,
                sum: 0.,
                target: 0.,
                shift: 0.,
            },
        }
    }
    pub fn process(&mut self, mut x: f32) -> f32 {
        if !x.is_finite() {
            x = 0.
        }
        let f = &self.f;
        let r = self.rate;
        if f.bypass {
            return x * self.gain;
        }
        for filter in &mut self.filters {
            x = filter.tick(x)
        }
        let g = &f.gate;
        if g.enabled {
            let threshold = amp(g.threshold as f32);
            if x.abs() >= threshold
                || (self.open && x.abs() > threshold * amp(-(g.hysteresis as f32)))
            {
                self.open = true;
                self.hold = (r * g.hold as f32 / 1000.) as usize;
            } else if self.hold > 0 {
                self.hold -= 1
            } else {
                self.open = false
            }
            // The controls specify the whole ramp, not an exponential time constant.
            let ms = if self.open {
                g.attack as f64
            } else {
                g.release as f64
            };
            let step = 1. / (self.rate as f64 * ms / 1000.).round().max(1.);
            self.gate = (self.gate + if self.open { step } else { -step }).clamp(0., 1.);
            let t = self.gate as f32;
            let floor = amp(g.reduction.clamp(-96, 0) as f32);
            x *= floor + (1. - floor) * t * t * (3. - 2. * t);
        }
        let d = &f.deesser;
        if d.enabled {
            let high = self.de.tick(x);
            let peak = follow(
                &mut self.env[0],
                high.abs(),
                smooth(r, d.attack as f32),
                smooth(r, d.release as f32),
            );
            let over = (20. * peak.max(1e-7).log10() - d.threshold as f32).max(0.);
            x += high * (amp(-over * (1. - 1. / d.ratio.max(1.))) - 1.);
        }
        let c = &f.compressor;
        if c.enabled {
            let peak = follow(
                &mut self.env[1],
                x.abs(),
                smooth(r, c.attack as f32),
                smooth(r, c.release as f32),
            );
            let over = 20. * peak.max(1e-7).log10() - c.threshold as f32;
            let k = c.knee as f32;
            let excess = if over.abs() < k / 2. {
                (over + k / 2.).powi(2) / (2. * k)
            } else {
                over.max(0.)
            };
            x = blend(
                x,
                x * amp(c.makeup.clamp(-24, 24) as f32 - excess * (1. - 1. / c.ratio.max(1.))),
                c.mix,
            );
        }
        let v = &f.voice;
        if v.enabled {
            let mut shift = v.pitch as f32 + v.cents as f32 / 100.;
            if v.tune > 0 {
                shift += self.tuner.tick(x, r, v)
            }
            // Two delay taps half a cycle apart, with complementary Hann windows.
            if shift != 0. || v.tune > 0 {
                self.pitch.push(x);
                let span = r * 0.04;
                let p = (self.phase[0] + (1. - 2f32.powf(shift.clamp(-13., 13.) / 12.)) / span)
                    .rem_euclid(1.);
                self.phase[0] = p;
                let w = 0.5 - 0.5 * (TAU * p).cos();
                x = self.pitch.read(1. + span * p) * w
                    + self.pitch.read(1. + span * (p + 0.5).fract()) * (1. - w);
            }
            let mut osc = |i: usize, hz: f32| {
                self.phase[i] = (self.phase[i] + hz / r).fract();
                (TAU * self.phase[i]).sin()
            };
            if v.robot > 0 {
                x = blend(x, x * osc(1, v.carrier as f32), v.robot)
            }
            if v.tremolo > 0 {
                x = blend(x, x * (0.5 + 0.5 * osc(2, v.pulse)), v.tremolo)
            }
            if v.chorus > 0 {
                let delay = r * 0.001 * (17. + v.depth * osc(3, v.rate));
                self.chorus.push(x);
                x = blend(x, (x + self.chorus.read(delay)) * 0.5, v.chorus)
            }
            if v.echo > 0 {
                let tap = self.echo.read(r * v.delay as f32 / 1000.);
                self.echo.push(x + tap * v.feedback.min(80) as f32 / 100.);
                x = blend(x, tap, v.echo)
            }
            if v.reverb > 0 {
                let mut wet = 0.;
                for s in &mut self.rooms {
                    let y = s.line.read(s.delay);
                    s.lp += (y - s.lp) * (1. - (-TAU * v.damping as f32 / r).exp());
                    s.line.push(x + s.lp * s.feedback);
                    wet += y * 0.25;
                }
                x = blend(x, wet, v.reverb)
            }
        }
        #[cfg(windows)]
        if let Some(rack) = &mut self.rack {
            x = rack.tick(x)
        }
        x *= self.gain;
        let l = &f.limiter;
        if l.enabled {
            let cap = amp(l.ceiling.clamp(-60, 0) as f32);
            let n = (r * l.lookahead.clamp(0., 100.) / 1000.).round();
            let desired = (1. - cap / x.abs().max(1e-9)).max(0.);
            if n > 0. {
                let delayed = self.lim.read(n);
                self.lim.push(x);
                x = delayed
            }
            let reduction = follow(
                &mut self.env[2],
                desired,
                smooth(r, l.attack),
                smooth(r, l.release),
            );
            x = (x * (1. - reduction)).clamp(-cap, cap);
        }
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tone(f: &Effects, hz: f32, rate: u32) -> Vec<f32> {
        let mut dsp = Processor::new(f, rate);
        (0..rate)
            .map(|i| dsp.process(0.2 * (TAU * hz * i as f32 / rate as f32).sin()))
            .collect()
    }
    fn rms(data: &[f32]) -> f32 {
        let tail = &data[data.len() / 2..];
        (tail.iter().map(|x| x * x).sum::<f32>() / tail.len() as f32).sqrt()
    }
    #[test]
    fn neutral_and_bypass_are_exact() {
        let mut f = Effects::default();
        for on in [false, true] {
            f.voice.enabled = on;
            let mut p = Processor::new(&f, 48000);
            for x in [-0.37, 0., 0.87] {
                assert_eq!(p.process(x), x)
            }
        }
        f.bypass = true;
        f.limiter.enabled = true;
        f.voice.robot = 100;
        f.gate.enabled = true;
        assert_eq!(Processor::new(&f, 44100).process(0.8), 0.8);
        f.gain = 6;
        assert!((Processor::new(&f, 44100).process(0.1) - 0.199526).abs() < 0.00001);
    }
    #[test]
    fn gate_closes_on_time_and_preserves_attenuation() {
        for rate in [44100, 48000, 96000] {
            let mut f = Effects::default();
            let g = &mut f.gate;
            g.enabled = true;
            g.threshold = -30;
            g.attack = 0;
            g.hold = 100;
            g.release = 150;
            g.reduction = -60;
            let mut p = Processor::new(&f, rate);
            assert_eq!(p.process(0.5), 0.5);
            let mut last = 0.001;
            for _ in 0..rate / 10 {
                assert_eq!(p.process(last), last);
            }
            for _ in 0..rate * 150 / 1000 {
                let next = p.process(0.001);
                assert!(next <= last);
                last = next;
            }
            assert!((last - 0.000001).abs() < 1e-10);
            assert_eq!(p.process(0.5), 0.5);
            f.gate.release = 0;
            f.gate.hold = 0;
            let mut p = Processor::new(&f, rate);
            p.process(0.5);
            assert!((p.process(0.001) - 0.000001).abs() < 1e-10);
        }
    }
    #[test]
    fn mic_controls_change_samples() {
        let mut f = Effects::default();
        f.low_cut.enabled = true;
        f.low_cut.hz = 400;
        assert!(rms(&tone(&f, 50., 48000)) < 0.005);
        f.low_cut.enabled = false;
        f.eq.enabled = true;
        f.eq.bands[0].gain = 12;
        assert!(rms(&tone(&f, 160., 44100)) > 0.5);
        f.eq.enabled = false;
        f.gate.enabled = true;
        f.gate.threshold = -10;
        assert!(rms(&tone(&f, 300., 48000)) < 0.001);
        f.gate.enabled = false;
        f.compressor.enabled = true;
        f.compressor.threshold = -35;
        assert!(rms(&tone(&f, 300., 48000)) < 0.06);
        f.compressor.enabled = false;
        f.deesser.enabled = true;
        f.deesser.threshold = -38;
        assert!(rms(&tone(&f, 13000., 48000)) < 0.1);
        f.deesser.enabled = false;
        f.limiter.enabled = true;
        f.gain = 18;
        assert!(tone(&f, 300., 48000).iter().all(|x| x.abs() <= amp(-2.)));
    }
    #[test]
    fn pitch_and_correction_move_frequency() {
        let mut f = Effects::default();
        f.voice.enabled = true;
        for (pitch, tune, hz, expected) in [
            (12, 0, 200., 400.),
            (-12, 0, 200., 100.),
            (0, 100, 430., 440.),
        ] {
            f.voice.pitch = pitch;
            f.voice.tune = tune;
            f.voice.speed = 20;
            let samples = tone(&f, hz, 48000);
            let freq = samples[24000..]
                .windows(2)
                .filter(|p| p[0] <= 0. && p[1] > 0.)
                .count() as f32
                * 2.;
            assert!((freq - expected).abs() < 5., "{freq} vs {expected}");
        }
    }
    #[test]
    fn modulation_and_delay_paths() {
        let mut f = Effects::default();
        f.voice.enabled = true;
        let dry = tone(&f, 233., 48000);
        for i in 0..5 {
            let mut v = f.clone();
            match i {
                0 => v.voice.robot = 100,
                1 => v.voice.chorus = 80,
                2 => v.voice.echo = 70,
                3 => v.voice.reverb = 75,
                _ => v.voice.tremolo = 100,
            }
            let out = tone(&v, 233., 48000);
            assert!(out.iter().all(|x| x.is_finite()));
            assert!(out.iter().zip(&dry).any(|(x, y)| (x - y).abs() > 0.05));
        }
    }
}
