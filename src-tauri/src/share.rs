use serde::Serialize;

#[derive(Clone, Serialize)]
pub struct Source {
    pub id: String,
    pub label: String,
}

#[cfg(target_os = "linux")]
mod linux {
    use super::Source;
    use serde_json::Value;
    use std::{
        collections::{BTreeMap, BTreeSet},
        process::Command,
    };

    const MARKER: &str = "soundboard.share";
    fn snapshot() -> Result<Vec<Value>, String> {
        let data = Command::new("pw-dump")
            .output()
            .map_err(|error| error.to_string())?;
        if !data.status.success() {
            return Err("PipeWire could not list audio streams.".into());
        }
        serde_json::from_slice(&data.stdout).map_err(|error| error.to_string())
    }
    fn props(node: &Value) -> &Value {
        &node["info"]["props"]
    }
    fn kind(node: &Value, suffix: &str) -> bool {
        node["type"]
            .as_str()
            .is_some_and(|value| value.ends_with(suffix))
    }
    fn identity(node: &Value) -> Option<Source> {
        let p = props(node);
        if p["media.class"] != "Stream/Output/Audio" {
            return None;
        }
        let name = p["node.name"].as_str().unwrap_or_default();
        let binary = p["application.process.binary"].as_str().unwrap_or_default();
        let label = p["application.name"].as_str().unwrap_or(binary);
        let fingerprint = format!("{name} {binary} {label}").to_lowercase();
        if [
            "linux_soundboard",
            "linux soundboard",
            "micmash",
            "discord",
            "vesktop",
            "loopback",
            "easy effects",
            "easyeffects",
        ]
        .iter()
        .any(|excluded| fingerprint.contains(excluded))
        {
            return None;
        }
        let id = p["application.id"]
            .as_str()
            .filter(|name| !name.is_empty())
            .or_else(|| (!binary.is_empty()).then_some(binary))
            .or_else(|| (!label.is_empty()).then_some(label))
            .unwrap_or(name);
        if id.is_empty() {
            return None;
        }
        Some(Source {
            id: format!("app:{id}"),
            label: if label.is_empty() { name } else { label }.to_owned(),
        })
    }

    pub fn sources() -> Result<Vec<Source>, String> {
        let mut entries: BTreeMap<_, _> = snapshot()?
            .iter()
            .filter(|node| kind(node, ":Node"))
            .filter_map(identity)
            .map(|source| (source.id.clone(), source))
            .collect();
        let mut result = vec![Source {
            id: "system".into(),
            label: "Entire system".into(),
        }];
        result.extend(std::mem::take(&mut entries).into_values());
        Ok(result)
    }

    fn execute(args: &[&str]) {
        match Command::new("pw-link").args(args).output() {
            Ok(out) if !out.status.success() => {
                log::warn!("pw-link {args:?}: {}", String::from_utf8_lossy(&out.stderr))
            }
            Err(e) => log::warn!("pw-link failed: {e}"),
            _ => {}
        }
    }

    const INPUT: &str = "linux_soundboard_share_input";
    const OUTPUT: &str = "linux_soundboard_share_output";

    // wpctl exposes a cubic volume scale. The sharing slider, like clip gain,
    // expresses a percentage of the original PCM amplitude.
    fn share_gain(volume: u8) -> String {
        (f64::from(volume.min(200)) / 100.0).cbrt().to_string()
    }

    #[derive(Default)]
    pub struct Bus {
        child: Option<std::process::Child>,
        volume: Option<u8>,
    }
    impl Bus {
        pub fn stop(&mut self) {
            if let Some(mut child) = self.child.take() {
                crate::audio::stop_child(&mut child);
            }
            self.volume = None;
        }
        pub fn sync(&mut self, selection: &str, volume: u8) -> Result<(), String> {
            if selection.is_empty() {
                self.stop();
                return sync_to("", INPUT, MARKER);
            }
            if self
                .child
                .as_mut()
                .is_some_and(|c| c.try_wait().ok().flatten().is_some())
            {
                self.stop();
            }
            if self.child.is_none() {
                let child = Command::new("pw-loopback")
                    .args([
                        "-n",
                        "linux_soundboard_share",
                        "-c",
                        "2",
                        "-P",
                        crate::audio::MIX,
                        "-i",
                        &format!("node.name={INPUT} node.autoconnect=false stream.dont-remix=true"),
                        "-o",
                        &format!(
                            "node.name={OUTPUT} node.dont-fallback=true stream.dont-remix=true"
                        ),
                    ])
                    .spawn()
                    .map_err(|e| e.to_string())?;
                self.child = Some(child);
            }
            if self.volume != Some(volume) {
                let mut id = None;
                for _ in 0..15 {
                    id = snapshot()?
                        .iter()
                        .find(|n| kind(n, ":Node") && props(n)["node.name"] == OUTPUT)
                        .and_then(|n| n["id"].as_u64());
                    if id.is_some() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                let id = id.ok_or("Audio sharing stream is unavailable.")?;
                let result = Command::new("wpctl")
                    .args(["set-volume", &id.to_string(), &share_gain(volume)])
                    .output()
                    .map_err(|e| e.to_string())?;
                if !result.status.success() {
                    return Err(String::from_utf8_lossy(&result.stderr).into_owned());
                }
                self.volume = Some(volume);
            }
            sync_to(selection, INPUT, MARKER)
        }
    }
    impl Drop for Bus {
        fn drop(&mut self) {
            self.stop();
        }
    }

    fn sync_to(selection: &str, sink_name: &str, marker: &str) -> Result<(), String> {
        let objects = snapshot()?;
        let nodes: BTreeSet<_> = objects
            .iter()
            .filter(|node| kind(node, ":Node"))
            .filter(|node| {
                identity(node).is_some_and(|source| selection == "system" || selection == source.id)
            })
            .filter_map(|node| node["id"].as_u64())
            .collect();
        let sink = objects
            .iter()
            .find(|node| kind(node, ":Node") && props(node)["node.name"] == sink_name)
            .and_then(|node| node["id"].as_u64());
        let ports: Vec<_> = objects.iter().filter(|port| kind(port, ":Port")).collect();
        let mut desired = BTreeSet::new();
        for output in ports.iter().filter(|port| {
            props(port)["port.direction"] == "out"
                && props(port)["node.id"]
                    .as_u64()
                    .is_some_and(|id| nodes.contains(&id))
        }) {
            let channel = props(output)["audio.channel"].as_str().unwrap_or_default();
            if let Some(out_id) = output["id"].as_u64() {
                for input in ports.iter().filter(|port| {
                    sink.is_some()
                        && props(port)["node.id"].as_u64() == sink
                        && props(port)["port.direction"] == "in"
                        && (channel == "MONO"
                            || channel == "FC"
                            || props(port)["audio.channel"] == channel)
                }) {
                    if let Some(in_id) = input["id"].as_u64() {
                        desired.insert((out_id, in_id));
                    }
                }
            }
        }
        for link in objects.iter().filter(|node| kind(node, ":Link")) {
            let info = &link["info"];
            let Some(pair) = info["output-port-id"]
                .as_u64()
                .zip(info["input-port-id"].as_u64())
            else {
                continue;
            };
            if !desired.remove(&pair)
                && (props(link)[marker].as_bool() == Some(true)
                    || props(link)[marker].as_str() == Some("true"))
            {
                if let Some(id) = link["id"].as_u64() {
                    execute(&["-d", &id.to_string()]);
                }
            }
        }
        for (output, input) in desired {
            execute(&[
                "-L",
                "-p",
                &serde_json::json!({ marker: true }).to_string(),
                &output.to_string(),
                &input.to_string(),
            ]);
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn share_slider_uses_linear_amplitude() {
            for volume in [0, 25, 50, 75, 100, 150, 200] {
                let wire_volume: f64 = share_gain(volume).parse().unwrap();
                assert!((wire_volume.powi(3) - f64::from(volume) / 100.0).abs() < 1e-8);
            }
        }
        #[test]
        #[ignore = "requires a running Linux PipeWire session with FFmpeg"]
        fn selected_app_audio_fans_out_and_disconnects() {
            use crate::audio::{pactl, stop_child};
            use std::{
                process::{Child, Stdio},
                time::Duration,
            };
            struct Probe(Option<Child>, Vec<String>);
            impl Drop for Probe {
                fn drop(&mut self) {
                    if let Some(mut player) = self.0.take() {
                        stop_child(&mut player);
                    }
                    for module in self.1.drain(..).rev() {
                        let _ = pactl(&["unload-module", &module]);
                    }
                }
            }
            let source = format!("soundboard_share_probe_source_{}", std::process::id());
            let sink = format!("soundboard_share_probe_sink_{}", std::process::id());
            let marker = "soundboard.share-probe";
            let mut probe = Probe(None, Vec::new());
            for name in [&source, &sink] {
                probe.1.push(
                    pactl(&[
                        "load-module",
                        "module-null-sink",
                        &format!("sink_name={name}"),
                        "channels=2",
                        "sink_properties=priority.session=0",
                    ])
                    .unwrap(),
                );
            }
            let temp = tempfile::tempdir().unwrap();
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
                        "sine=frequency=997:sample_rate=48000:duration=5",
                        "-ac",
                        "2"
                    ])
                    .arg(&tone)
                    .status()
                    .unwrap()
                    .success()
            );
            probe.0 = Some(
                Command::new("paplay")
                    .arg(format!("--device={source}"))
                    .args([
                        "--client-name=SoundboardShareProbe",
                        "--stream-name=SoundboardShareProbe",
                    ])
                    .arg(tone)
                    .stdout(Stdio::null())
                    .spawn()
                    .unwrap(),
            );
            let (app, local) = (0..35)
                .find_map(|_| {
                    let objects = snapshot().unwrap();
                    let local = objects
                        .iter()
                        .find(|node| kind(node, ":Node") && props(node)["node.name"] == source)?
                        .get("id")?
                        .as_u64()?;
                    if let Some(app) = objects
                        .iter()
                        .find(|node| {
                            kind(node, ":Node")
                                && props(node)["application.name"] == "SoundboardShareProbe"
                        })
                        .and_then(identity)
                    {
                        Some((app, local))
                    } else {
                        std::thread::sleep(Duration::from_millis(100));
                        None
                    }
                })
                .expect("test playback stream");
            sync_to(&app.id, &sink, marker).unwrap();
            let playback = snapshot().unwrap();
            let test_links = |o: &&Value| {
                kind(o, ":Link")
                    && (props(o)[marker].as_bool() == Some(true)
                        || props(o)[marker].as_str() == Some("true"))
            };
            let count = playback.iter().filter(test_links).count();
            assert_eq!(count, 2, "stereo audio was not linked to the share mix");
            assert!(playback.iter().any(|o| kind(o, ":Link") && o["info"]["input-node-id"].as_u64() == Some(local)),
                    "the original playback route was lost");
            sync_to("", &sink, marker).unwrap();
            assert_eq!(snapshot().unwrap().iter().filter(test_links).count(), 0);
        }

        #[test]
        fn system_share_does_not_list_our_preview_mic_or_discord() {
            let node = |name| {
                serde_json::json!({"info":{"props":{
                    "media.class":"Stream/Output/Audio", "application.name": name
                }}})
            };
            assert!(identity(&node("Firefox")).is_some());
            for name in [
                "Discord",
                "Linux Soundboard",
                "MicMash",
                "linux_soundboard_noise_output",
            ] {
                assert!(identity(&node(name)).is_none());
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux::{Bus, sources};

#[cfg(not(any(windows, target_os = "linux")))]
pub fn sources() -> Result<Vec<Source>, String> {
    Ok(Vec::new())
}
#[cfg(not(any(windows, target_os = "linux")))]
#[derive(Default)]
pub struct Bus;
#[cfg(not(any(windows, target_os = "linux")))]
impl Bus {
    pub fn sync(&mut self, _: &str, _: u8) -> Result<(), String> {
        Ok(())
    }
    pub fn stop(&mut self) {}
}

#[cfg(windows)]
pub use crate::windows_share::{Bus, sources};
