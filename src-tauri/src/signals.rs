use crate::audio::{self, MIC};
use serde::Serialize;

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use serde_json::Value;
    use std::{
        collections::BTreeMap,
        io::Read,
        process::{Child, Command, Stdio},
        sync::{Arc, Mutex},
        time::{Duration, Instant},
    };

    #[derive(Default, Clone, Serialize)]
    pub struct Level {
        peak: Option<f64>,
        rms: Option<f64>,
        full_scale: bool,
    }

    fn measure(bytes: &[u8]) -> Level {
        let mut peak = 0.0_f64;
        let mut energy = 0.0;
        let mut count = 0;
        for chunk in bytes.chunks_exact(4) {
            let value = f32::from_le_bytes(chunk.try_into().unwrap()) as f64;
            if value.is_finite() {
                peak = peak.max(value.abs());
                energy += value * value;
                count += 1;
            }
        }
        let db = |v: f64| (v > 0.0).then(|| 20.0 * v.log10());
        Level {
            peak: db(peak),
            rms: db((energy / count.max(1) as f64).sqrt()),
            full_scale: peak >= 1.0,
        }
    }

    struct Reader {
        child: Child,
        level: Arc<Mutex<Option<Level>>>,
    }
    impl Drop for Reader {
        fn drop(&mut self) {
            audio::stop_child(&mut self.child);
        }
    }
    impl Reader {
        fn start(target: &str, rate: u32, channels: u32, map: &str) -> Result<Self, String> {
            let mut command = Command::new("parec");
            command
                .args([
                    "--raw",
                    "--format=float32le",
                    "--client-name=MicMash signal meter",
                    "--latency-msec=60",
                ])
                .arg(format!("--device={target}"))
                .arg(format!("--rate={rate}"))
                .arg(format!("--channels={channels}"));
            if !map.is_empty() {
                command.arg(format!("--channel-map={map}"));
            }
            let mut child =
                crate::diagnostics::spawn(command.stdout(Stdio::piped()), "signal meter")
                    .map_err(|e| e.to_string())?;
            let mut stream = child.stdout.take().unwrap();
            let level = Arc::new(Mutex::new(None));
            let out = level.clone();
            std::thread::spawn(move || {
                let mut bytes = vec![0; (rate as usize / 10) * channels as usize * 4];
                while stream.read_exact(&mut bytes).is_ok() {
                    *out.lock().unwrap() = Some(measure(&bytes));
                }
                *out.lock().unwrap() = None;
            });
            Ok(Self { child, level })
        }
    }

    #[derive(Clone, Serialize)]
    pub struct Endpoint {
        role: String,
        name: String,
        spec: String,
        map: String,
        state: String,
        gain: String,
        hardware: Option<String>,
        driver: Option<String>,
        muted: bool,
        level: Option<Level>,
        error: Option<String>,
        #[serde(skip)]
        target: String,
    }
    fn hardware_format(device: &Value, output: bool) -> Option<String> {
        let p = &device["properties"];
        let number = |key: &str| p[key].as_str()?.parse::<u32>().ok();
        let card = number("alsa.card")?;
        let pcm = number("alsa.device")?;
        let sub = number("alsa.subdevice")?;
        let direction = if output { "p" } else { "c" };
        let path = format!("/proc/asound/card{card}/pcm{pcm}{direction}/sub{sub}/hw_params");
        let text = std::fs::read_to_string(path).ok()?;
        let item = |key: &str| {
            text.lines()
                .find_map(|line| line.strip_prefix(key))?
                .split_whitespace()
                .next()
        };
        Some(format!(
            "{} Hz · {} · {} ch",
            item("rate:")?,
            item("format:")?,
            item("channels:")?
        ))
    }
    fn endpoint(role: &str, device: &Value, monitor: bool) -> Endpoint {
        let field = |key: &str| device[key].as_str().unwrap_or("").to_owned();
        let gain = device["volume"]
            .as_object()
            .map(|vol| {
                vol.iter()
                    .filter_map(|(channel, v)| {
                        v["value_percent"]
                            .as_str()
                            .map(|s| format!("{channel} {s}"))
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        Endpoint {
            role: role.into(),
            hardware: hardware_format(device, monitor),
            driver: device["properties"]["alsa.driver_name"]
                .as_str()
                .map(str::to_owned),
            name: field("description"),
            spec: field("sample_specification"),
            map: field("channel_map"),
            state: field("state"),
            muted: device["mute"].as_bool().unwrap_or(false),
            gain,
            level: None,
            error: None,
            target: if monitor {
                device["monitor_source_name"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("{}.monitor", field("name")))
            } else {
                field("name")
            },
        }
    }
    fn inventory(input: &str) -> Result<Vec<Endpoint>, String> {
        let sources = audio::list("sources")?;
        let sinks = audio::list("sinks")?;
        let default_input = if input.is_empty() {
            audio::pactl(&["get-default-source"])?
        } else {
            input.to_owned()
        };
        let default_output = audio::pactl(&["get-default-sink"])?;
        let mic =
            if input.is_empty() && (default_input == MIC || default_input.ends_with(".monitor")) {
                sources.iter().find(|d| {
                    d["name"]
                        .as_str()
                        .is_some_and(|s| s != MIC && !s.ends_with(".monitor"))
                })
            } else {
                sources.iter().find(|d| d["name"] == default_input)
            };
        let mut result = Vec::new();
        for (role, dev, monitor) in [
            ("Microphone input", mic, false),
            (
                "MicMash output",
                sources.iter().find(|d| d["name"] == MIC),
                false,
            ),
            (
                "System speakers",
                sinks.iter().find(|d| d["name"] == default_output),
                true,
            ),
        ] {
            if let Some(d) = dev {
                result.push(endpoint(role, d, monitor));
            } else {
                let mut e = endpoint(role, &Value::Null, false);
                e.error = Some("Device unavailable".into());
                result.push(e);
            }
        }
        Ok(result)
    }

    #[derive(Default)]
    pub struct Meters {
        readers: BTreeMap<String, Reader>,
        devices: Vec<Endpoint>,
        checked: Option<Instant>,
        input: String,
    }
    impl Meters {
        pub fn report(&mut self, input: &str) -> Result<Vec<Endpoint>, String> {
            if self.input != input
                || self
                    .checked
                    .is_none_or(|t| t.elapsed() > Duration::from_secs(2))
            {
                self.devices = inventory(input)?;
                self.checked = Some(Instant::now());
                self.input = input.to_owned();
            }
            let mut report = self.devices.clone();
            let mut keep = Vec::new();
            for e in &mut report {
                if e.target.is_empty() {
                    continue;
                }
                let key = format!("{}:{}:{}", e.target, e.spec, e.map);
                keep.push(key.clone());
                if !self.readers.contains_key(&key) {
                    let mut parts = e.spec.split_whitespace();
                    let _format = parts.next();
                    let channels = parts
                        .next()
                        .and_then(|v| v.strip_suffix("ch"))
                        .and_then(|v| v.parse::<u32>().ok());
                    let rate = parts
                        .next()
                        .and_then(|v| v.strip_suffix("Hz"))
                        .and_then(|v| v.parse::<u32>().ok());
                    if let (Some(c @ 1..=64), Some(r @ 8000..=768000)) = (channels, rate) {
                        match Reader::start(&e.target, r, c, &e.map) {
                            Ok(reader) => {
                                self.readers.insert(key.clone(), reader);
                            }
                            Err(err) => e.error = Some(err),
                        }
                    } else {
                        e.error = Some("Unrecognized device format".into());
                    }
                }
                if let Some(reader) = self.readers.get_mut(&key) {
                    if reader.child.try_wait().ok().flatten().is_some() {
                        self.readers.remove(&key);
                        e.error = Some("Monitor disconnected".into());
                    } else {
                        e.level = reader.level.lock().unwrap().clone();
                    }
                }
            }
            self.readers.retain(|k, _| keep.contains(k));
            Ok(report)
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        #[ignore = "requires a running MicMash virtual mic and desktop audio session"]
        fn live_signal_panel_measures_each_endpoint() {
            let mut meters = Meters::default();
            let start = Instant::now();
            loop {
                let report = meters.report("").unwrap();
                if report.len() == 3 && report.iter().all(|d| d.level.is_some()) {
                    break;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(8),
                    "missing signal readers: {:?}",
                    report
                        .iter()
                        .map(|d| (&d.role, &d.spec, &d.error))
                        .collect::<Vec<_>>()
                );
                std::thread::sleep(Duration::from_millis(150));
            }
        }
        #[test]
        fn meter_reads_each_channel_without_phase_cancellation() {
            let bytes: Vec<_> = [0.5_f32, -0.5]
                .into_iter()
                .flat_map(f32::to_le_bytes)
                .collect();
            let level = measure(&bytes);
            assert!((level.peak.unwrap() + 6.0206).abs() < 0.001);
            assert_eq!(level.peak, level.rms);
            assert!(!level.full_scale);
            assert!(measure(&1.0_f32.to_le_bytes()).full_scale);
            assert!(measure(&0.0_f32.to_le_bytes()).peak.is_none());
        }
    }
}
#[cfg(target_os = "linux")]
pub use linux::*;
