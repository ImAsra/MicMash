use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Effects {
    pub bypass: bool,
    pub gain: i16,
    pub voice: Voice,
    pub cleanup: Cleanup,
    pub low_cut: Cut,
    pub eq: Eq,
    pub gate: Gate,
    pub compressor: Compressor,
    pub deesser: Deesser,
    pub limiter: Limiter,
}

macro_rules! controls {
    ($name:ident { $($field:ident: $type:ty = $value:expr),+ $(,)? }) => {
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(default, rename_all = "camelCase")]
        pub struct $name { $(pub $field: $type),+ }
        impl Default for $name {
            fn default() -> Self { Self { $($field: $value),+ } }
        }
    };
}

controls!(Voice {
    enabled: bool = false,
    pitch: i16 = 0,
    cents: i16 = 0,
    preserve: bool = true,
    highpass: u16 = 20,
    lowpass: u16 = 18000,
    resonance: u16 = 1200,
    emphasis: i16 = 0,
    chorus: u8 = 0,
    rate: f32 = 0.8,
    depth: f32 = 5.0
});

controls!(Cleanup {
    sensitivity: u8 = 35,
    grace: u16 = 250,
    retro: u16 = 40,
    dry: u8 = 0
});
controls!(Cut {
    enabled: bool = false,
    hz: u16 = 80,
    q: f32 = 0.707
});
controls!(Band {
    hz: u16 = 1000,
    gain: i16 = 0,
    q: f32 = 0.8
});
controls!(Eq {
    enabled: bool = false,
    bands: [Band; 3] = [
        Band {
            hz: 160,
            ..Band::default()
        },
        Band::default(),
        Band {
            hz: 4200,
            ..Band::default()
        }
    ]
});
controls!(Gate {
    enabled: bool = false,
    threshold: i16 = -50,
    attack: u16 = 5,
    hold: u16 = 100,
    release: u16 = 150,
    reduction: i16 = -60,
    hysteresis: u8 = 4,
});
controls!(Compressor {
    enabled: bool = false,
    threshold: i16 = -18,
    ratio: f32 = 3.0,
    attack: u16 = 10,
    release: u16 = 120,
    knee: u8 = 6,
    makeup: i16 = 0,
    mix: u8 = 100,
});
controls!(Deesser {
    enabled: bool = false,
    hz: u16 = 5500,
    threshold: i16 = -24,
    ratio: f32 = 4.0,
    attack: u16 = 5,
    release: u16 = 60,
});
controls!(Limiter {
    enabled: bool = false,
    ceiling: i16 = -2,
    attack: f32 = 1.0,
    release: f32 = 10.0,
    lookahead: f32 = 5.0,
});

fn db(value: i16) -> f32 {
    10_f32.powf(f32::from(value) / 20.0)
}

struct Node {
    name: &'static str,
    input: &'static str,
    output: &'static str,
    body: String,
}
fn builtin(name: &'static str, label: &str, controls: &str) -> Node {
    Node {
        name,
        input: "In",
        output: "Out",
        body: format!(
            "{{ type = builtin name = {name} label = {label} control = {{ {controls} }} }}"
        ),
    }
}
fn lv2(name: &'static str, plugin: &str, controls: &str) -> Node {
    Node {
        name,
        input: "in",
        output: "out",
        body: format!(
            "{{ type = lv2 name = {name} plugin = \"http://lsp-plug.in/plugins/lv2/{plugin}\" control = {{ {controls} }} }}"
        ),
    }
}

pub const OUTPUT: &str = "linux_soundboard_noise_output";

impl Effects {
    fn nodes(&self, noise: bool) -> Vec<Node> {
        let mut nodes = Vec::new();
        if !self.bypass {
            if self.low_cut.enabled {
                nodes.push(builtin(
                    "low_cut",
                    "bq_highpass",
                    &format!(
                        "Freq = {} Q = {}",
                        self.low_cut.hz.clamp(20, 350),
                        self.low_cut.q.clamp(0.3, 3.0)
                    ),
                ));
            }
            if noise {
                let c = &self.cleanup;
                nodes.push(Node { name: "cleanup", input: "Input", output: "Output", body: format!(
                "{{ type = ladspa name = cleanup plugin = librnnoise_ladspa label = noise_suppressor_mono control = {{
                    \"VAD Threshold (%)\" = {} \"VAD Grace Period (ms)\" = {} \"Retroactive VAD Grace (ms)\" = {} \"Dry Mix\" = {}
                }} }}", c.sensitivity.min(99), c.grace.min(1000), c.retro.min(200), f32::from(c.dry.min(100))/100.0
            ) });
            }
            if self.eq.enabled {
                for (name, band) in ["eq_low", "eq_mid", "eq_high"]
                    .into_iter()
                    .zip(&self.eq.bands)
                {
                    nodes.push(builtin(
                        name,
                        "bq_peaking",
                        &format!(
                            "Freq = {} Q = {} Gain = {}",
                            band.hz.clamp(40, 16000),
                            band.q.clamp(0.2, 8.0),
                            band.gain.clamp(-18, 18)
                        ),
                    ));
                }
            }
            let v = &self.voice;
            if v.enabled {
                if v.pitch != 0 || v.cents != 0 {
                    nodes.push(Node { name: "voice_pitch", input: "Input", output: "Output", body: format!(
                        r#"{{ type = ladspa name = voice_pitch plugin = ladspa-rubberband label = rubberband-pitchshifter-mono control = {{ "Semitones" = {} "Cents" = {} "Formant Preserving" = {} "Wet-Dry Mix" = 0 }} }}"#,
                        v.pitch.clamp(-12,12), v.cents.clamp(-100,100), u8::from(v.preserve)) });
                }
                if v.highpass > 20 {
                    nodes.push(builtin(
                        "voice_highpass",
                        "bq_highpass",
                        &format!("Freq = {} Q = 0.707", v.highpass.clamp(20, 2000)),
                    ));
                }
                if v.lowpass < 18000 {
                    nodes.push(builtin(
                        "voice_lowpass",
                        "bq_lowpass",
                        &format!("Freq = {} Q = 0.707", v.lowpass.clamp(300, 18000)),
                    ));
                }
                if v.emphasis != 0 {
                    nodes.push(builtin(
                        "voice_resonance",
                        "bq_peaking",
                        &format!(
                            "Freq = {} Gain = {} Q = 1.8",
                            v.resonance.clamp(100, 5000),
                            v.emphasis.clamp(-15, 15)
                        ),
                    ));
                }
                if v.chorus > 0 {
                    nodes.push(lv2(
                        "voice_chorus",
                        "chorus_mono",
                        &format!(
                            "rate = {} depth = {} dry = 0 wet = 1 drywet = {}",
                            v.rate.clamp(0.1, 10.0),
                            v.depth.clamp(0.1, 15.0),
                            v.chorus.min(100)
                        ),
                    ));
                }
            }
            if self.deesser.enabled {
                let d = &self.deesser;
                nodes.push(lv2(
                    "deesser",
                    "deesser_mono",
                    &format!(
                        "hpf_s = 2 hpf_f = {} thresh = {} att = {} rel = {} ratio = {}",
                        d.hz.clamp(2000, 8000),
                        db(d.threshold.clamp(-60, 0)),
                        d.attack.min(200),
                        d.release.min(400),
                        d.ratio.clamp(1.0, 20.0)
                    ),
                ));
            }
            if self.gate.enabled {
                let g = &self.gate;
                let threshold = g.threshold.clamp(-80, 0);
                nodes.push(lv2(
                "gate",
                "gate_mono",
                &format!(
                    "gh = {} gt = {} ht = {} gz = 0.9 hz = 0.9 at = {} hold = {} rt = {} gr = {}",
                    u8::from(g.hysteresis > 0),
                    db(threshold),
                    db(threshold - i16::from(g.hysteresis.min(15))),
                    g.attack.min(200),
                    g.hold.min(1000),
                    g.release.min(2000),
                    db(g.reduction.clamp(-70, -6))
                ),
            ));
            }
            if self.compressor.enabled {
                let c = &self.compressor;
                nodes.push(lv2(
                    "compressor",
                    "compressor_mono",
                    &format!(
                        "al = {} cr = {} at = {} rt = {} kn = {} mk = {} cdw = {}",
                        db(c.threshold.clamp(-60, 0)),
                        c.ratio.clamp(1.0, 20.0),
                        c.attack.min(200),
                        c.release.min(2000),
                        db(-i16::from(c.knee.min(24))),
                        db(c.makeup.clamp(-12, 18)),
                        c.mix.min(100)
                    ),
                ));
            }
        }
        if self.gain != 0 {
            nodes.push(Node { name: "gain", input: "In 1", output: "Out", body: format!(
                "{{ type = builtin name = gain label = mixer control = {{ \"Gain 1\" = {} }} }}", db(self.gain.clamp(-24, 18))
            ) });
        }
        if !self.bypass && self.limiter.enabled {
            let l = &self.limiter;
            nodes.push(lv2(
                "limiter",
                "limiter_mono",
                &format!(
                    "th = {} lk = {} at = {} rt = {} boost = 0",
                    db(l.ceiling.clamp(-24, 0)),
                    l.lookahead.clamp(0.1, 20.0),
                    l.attack.clamp(0.25, 20.0),
                    l.release.clamp(0.25, 20.0)
                ),
            ));
        }
        if nodes.is_empty() {
            nodes.push(builtin("passthrough", "copy", ""));
        }
        nodes
    }

    #[cfg(test)]
    pub fn configuration(&self, source: &str, noise: bool) -> String {
        self.configuration_at_rate(source, noise, 48000, 4)
    }

    pub fn configuration_at_rate(
        &self,
        source: &str,
        noise: bool,
        output_rate: u32,
        quality: u8,
    ) -> String {
        let nodes = self.nodes(noise);
        let links = nodes
            .windows(2)
            .map(|pair| {
                format!(
                    "{{ output = \"{}:{}\" input = \"{}:{}\" }}",
                    pair[0].name, pair[0].output, pair[1].name, pair[1].input
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        let first = &nodes[0];
        let last = nodes.last().unwrap();
        let body = format!(
            "nodes = [ {} ]\nlinks = [ {links} ]\ninputs = [ \"{}:{}\" ]\noutputs = [ \"{}:{}\" ]",
            nodes
                .iter()
                .map(|node| node.body.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            first.name,
            first.input,
            last.name,
            last.output
        );
        include_str!("../mic-chain.conf")
            .replace("@GRAPH@", &body)
            .replace("@QUALITY@", &quality.min(14).to_string())
            .replace(
                "@RATE@",
                &if !self.enabled(noise) {
                    String::new()
                } else {
                    format!(
                        "audio.rate = {}",
                        if noise && !self.bypass {
                            48000
                        } else {
                            output_rate
                        }
                    )
                },
            )
            .replace(
                "@SOURCE@",
                &serde_json::to_string(source).expect("serializable source string"),
            )
    }

    pub fn enabled(&self, noise: bool) -> bool {
        self.gain != 0
            || !self.bypass
                && (noise
                    || self.voice.enabled
                    || self.low_cut.enabled
                    || self.eq.enabled
                    || self.gate.enabled
                    || self.compressor.enabled
                    || self.deesser.enabled
                    || self.limiter.enabled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dry_path_negotiates_rate_and_cleanup_keeps_48khz() {
        let mut fx = Effects::default();
        let config = fx.configuration_at_rate("mic", false, 96000, 10);
        assert!(config.contains("label = copy"));
        assert!(!config.contains("audio.rate ="));
        assert_eq!(config.matches("resample.quality = 10").count(), 2);
        fx.gain = 6;
        assert!(
            fx.configuration_at_rate("mic", false, 96000, 4)
                .contains("audio.rate = 96000")
        );
        assert!(
            fx.configuration_at_rate("mic", true, 96000, 4)
                .contains("audio.rate = 48000")
        );
    }
    #[test]
    fn processing_is_serial_and_outputs_into_the_mix() {
        let mut effects = Effects::default();
        effects.gate.enabled = true;
        effects.eq.enabled = true;
        effects.compressor.enabled = true;
        effects.limiter.enabled = true;
        let config = effects.configuration("test.mic", true);
        assert!(config.contains("target.object = \"test.mic\""));
        assert!(config.contains("target.object = \"linux_soundboard_mix\""));
        assert!(config.contains("cleanup:Output\" input = \"eq_low:In"));
        assert!(config.contains("gate:out\" input = \"compressor:in"));
        assert!(config.contains("outputs = [ \"limiter:out\" ]"));
    }
    #[test]
    fn bypass_defaults_work_without_any_plugins() {
        let effects = Effects::default();
        assert!(!effects.enabled(false));
        assert!(
            effects
                .configuration("test.mic", false)
                .contains("label = copy")
        );
    }
    #[test]
    fn bypass_omits_filters_but_keeps_output_gain_independent() {
        let mut effects = Effects {
            bypass: true,
            gain: 12,
            ..Effects::default()
        };
        effects.eq.enabled = true;
        effects.compressor.enabled = true;
        effects.gate.enabled = true;
        effects.limiter.enabled = true;
        let config = effects.configuration("test.mic", true);
        assert!(config.contains("Gain 1"));
        assert!(!config.contains("type = lv2"));
        assert!(!config.contains("type = ladspa"));
        assert!(effects.enabled(true));
        effects.gain = 0;
        assert!(
            effects
                .configuration("test.mic", true)
                .contains("label = copy")
        );
        assert!(!effects.enabled(true));
        effects.bypass = false;
        assert!(effects.enabled(true));
        assert!(
            effects
                .configuration("test.mic", true)
                .contains("noise_suppressor_mono")
        );
    }

    #[test]
    fn every_mic_slider_changes_a_graph_control() {
        let mut baseline = Effects::default();
        baseline.low_cut.enabled = true;
        baseline.eq.enabled = true;
        baseline.gate.enabled = true;
        baseline.deesser.enabled = true;
        baseline.compressor.enabled = true;
        baseline.limiter.enabled = true;
        let reference = baseline.configuration("test.mic", true);
        macro_rules! changes {
            ($($($field:ident).+ = $value:expr),+ $(,)?) => {$({
                let mut changed = baseline.clone();
                changed.$($field).+ = $value;
                assert_ne!(changed.configuration("test.mic", true), reference, stringify!($($field).+));
            })+};
        }
        changes!(
            gain = 8,
            cleanup.sensitivity = 60,
            cleanup.grace = 500,
            cleanup.retro = 90,
            cleanup.dry = 50,
            low_cut.hz = 130,
            low_cut.q = 1.2,
            gate.threshold = -30,
            gate.attack = 22,
            gate.hold = 250,
            gate.release = 300,
            gate.reduction = -20,
            gate.hysteresis = 8,
            compressor.threshold = -35,
            compressor.ratio = 7.0,
            compressor.attack = 25,
            compressor.release = 300,
            compressor.knee = 10,
            compressor.makeup = 4,
            compressor.mix = 50,
            deesser.hz = 7000,
            deesser.threshold = -35,
            deesser.ratio = 8.0,
            deesser.attack = 15,
            deesser.release = 150,
            limiter.ceiling = -8,
            limiter.attack = 4.0,
            limiter.release = 15.0,
            limiter.lookahead = 10.0,
        );
        for index in 0..3 {
            for field in 0..3 {
                let mut changed = baseline.clone();
                let band = &mut changed.eq.bands[index];
                match field {
                    0 => band.hz += 100,
                    1 => band.gain = 6,
                    _ => band.q = 1.5,
                }
                assert_ne!(
                    changed.configuration("test.mic", true),
                    reference,
                    "EQ band {index} control {field}"
                );
            }
        }
    }

    #[test]
    #[ignore = "requires a running Linux PipeWire session with optional mic plugins"]
    fn all_effects_link_between_isolated_test_devices() {
        isolated_probe(None);
    }

    #[test]
    #[ignore = "requires a running Linux PipeWire session with FFmpeg"]
    fn output_gain_changes_audio_with_limiter_off_even_in_bypass() {
        let dry = isolated_probe(Some(0));
        let boosted = isolated_probe(Some(6));
        let reduced = isolated_probe(Some(-6));
        assert!(dry > 0.02, "no test signal reached the output: {dry}");
        assert!(
            ((boosted / dry) - 1.995).abs() < 0.05,
            "+6 dB peak ratio {}",
            boosted / dry
        );
        assert!(
            ((reduced / dry) - 0.501).abs() < 0.025,
            "-6 dB peak ratio {}",
            reduced / dry
        );
    }

    fn isolated_probe(gain: Option<i16>) -> f32 {
        use std::{
            process::{Child, Command, Stdio},
            time::Duration,
        };
        struct Probe {
            modules: Vec<String>,
            filter: Option<Child>,
        }
        impl Drop for Probe {
            fn drop(&mut self) {
                if let Some(mut filter) = self.filter.take() {
                    crate::audio::stop_child(&mut filter);
                }
                for module in self.modules.drain(..).rev() {
                    let _ = crate::audio::pactl(&["unload-module", &module]);
                }
            }
        }
        let tag = format!(
            "{}_{}",
            std::process::id(),
            gain.map(|db| format!("n{}", db + 24))
                .unwrap_or_else(|| "all".into())
        );
        let source = format!("soundboard_probe_input_{tag}");
        let target = format!("soundboard_probe_output_{tag}");
        let filter_name = format!("soundboard_probe_filter_{tag}_");
        let mut probe = Probe {
            modules: Vec::new(),
            filter: None,
        };
        for sink in [&source, &target] {
            probe.modules.push(
                crate::audio::pactl(&[
                    "load-module",
                    "module-null-sink",
                    &format!("sink_name={sink}"),
                    "rate=48000",
                    "channels=2",
                    "sink_properties=priority.session=0",
                ])
                .unwrap(),
            );
        }
        let mut effects = Effects::default();
        effects.voice = Voice {
            enabled: true,
            pitch: 4,
            chorus: 35,
            ..Voice::default()
        };
        effects.gain = -3;
        effects.low_cut.enabled = true;
        effects.eq.enabled = true;
        effects.gate.enabled = true;
        effects.compressor.enabled = true;
        effects.deesser.enabled = true;
        effects.limiter.enabled = true;
        if let Some(gain) = gain {
            effects = Effects {
                bypass: true,
                gain,
                ..Effects::default()
            };
        }
        let config = effects
            .configuration(&source, gain.is_none())
            .replace(
                "capture.props = {",
                "capture.props = { stream.capture.sink = true",
            )
            .replace("linux_soundboard_mix", &target)
            .replace("linux_soundboard_noise_", &filter_name);
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("probe.conf");
        let log = temp.path().join("pipewire.log");
        std::fs::write(&path, config).unwrap();
        probe.filter = Some(
            Command::new("pipewire")
                .arg("-c")
                .arg(&path)
                .env("PIPEWIRE_DEBUG", "2")
                .stdout(Stdio::null())
                .stderr(std::fs::File::create(&log).unwrap())
                .spawn()
                .unwrap(),
        );
        for _ in 0..50 {
            let links = Command::new("pw-link").arg("-l").output().unwrap();
            let links = String::from_utf8_lossy(&links.stdout);
            if links.lines().collect::<Vec<_>>().windows(2).any(|pair| {
                pair[0].contains(&format!("{filter_name}output:")) && pair[1].contains(&target)
            }) {
                if gain.is_none() {
                    return 0.0;
                }
                let tone = temp.path().join("tone.wav");
                assert!(
                    Command::new("ffmpeg")
                        .args([
                            "-nostdin",
                            "-v",
                            "error",
                            "-f",
                            "lavfi",
                            "-i",
                            "sine=frequency=997:sample_rate=48000:duration=1",
                            "-ac",
                            "2"
                        ])
                        .arg(&tone)
                        .status()
                        .unwrap()
                        .success()
                );
                let capture = Command::new("timeout")
                    .args([
                        "2.5",
                        "parec",
                        "--format=float32le",
                        "--rate=48000",
                        "--channels=2",
                        &format!("--device={target}.monitor"),
                    ])
                    .stdout(Stdio::piped())
                    .spawn()
                    .unwrap();
                // Drain the pipe while the sample plays so the recorder cannot block on stdout.
                let recording =
                    std::thread::spawn(move || capture.wait_with_output().unwrap().stdout);
                std::thread::sleep(Duration::from_millis(250));
                assert!(
                    Command::new("paplay")
                        .arg(format!("--device={source}"))
                        .arg(&tone)
                        .status()
                        .unwrap()
                        .success()
                );
                return recording
                    .join()
                    .unwrap()
                    .chunks_exact(4)
                    .map(|bytes| f32::from_le_bytes(bytes.try_into().unwrap()).abs())
                    .fold(0.0, f32::max);
            }
            if probe.filter.as_mut().unwrap().try_wait().unwrap().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        eprintln!(
            "{}",
            String::from_utf8_lossy(&Command::new("pw-link").arg("-l").output().unwrap().stdout)
        );
        eprintln!(
            "{}",
            String::from_utf8_lossy(&Command::new("pw-link").arg("-o").output().unwrap().stdout)
        );
        panic!(
            "Mic graph did not connect: {}",
            std::fs::read_to_string(log).unwrap_or_default()
        );
    }
}
