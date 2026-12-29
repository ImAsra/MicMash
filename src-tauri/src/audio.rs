use crate::mic::Effects;
use std::{
    io,
    path::Path,
    process::{Child, Command, Stdio},
};

pub const MIX: &str = "linux_soundboard_mix";
pub const MIC: &str = "linux_soundboard_mic";
pub const LABEL: &str = "MicMash";

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Playback {
    Send,
    Preview,
}

pub fn targets(mode: Playback, monitor: bool, output: Option<&str>) -> Result<Vec<String>, String> {
    let output = output.filter(|name| !name.is_empty() && *name != MIX);
    match mode {
        Playback::Preview => output
            .map(|name| vec![name.to_owned()])
            .ok_or_else(|| "Choose a headphone output before previewing.".to_owned()),
        Playback::Send => Ok(std::iter::once(MIX)
            .chain(output.filter(|_| monitor))
            .map(str::to_owned)
            .collect()),
    }
}

#[cfg(any(windows, test))]
pub fn cable_targets(
    mode: Playback,
    monitor: bool,
    output: Option<&str>,
    cable: &str,
) -> Result<Vec<String>, String> {
    let local = output.filter(|name| !name.is_empty() && *name != cable);
    match mode {
        Playback::Preview => local
            .map(|name| vec![name.to_owned()])
            .ok_or_else(|| "Choose headphones other than the virtual cable.".to_owned()),
        Playback::Send if cable.is_empty() => {
            Err("Choose a virtual cable output in Settings.".to_owned())
        }
        Playback::Send => Ok(std::iter::once(cable)
            .chain(local.filter(|_| monitor))
            .map(str::to_owned)
            .collect()),
    }
}

pub fn pactl(args: &[&str]) -> Result<String, String> {
    let output = Command::new("pactl")
        .args(args)
        .output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        log::warn!("pactl {args:?}: {error}");
        return Err(error.trim().to_owned());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

pub fn list(kind: &str) -> Result<Vec<serde_json::Value>, String> {
    serde_json::from_str(&pactl(&["-f", "json", "list", kind])?).map_err(|error| error.to_string())
}

pub fn stop_child(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

#[derive(Default)]
pub struct Mixer {
    #[cfg(target_os = "linux")]
    pub mirror: crate::linux_route::Route,
    pub rack: crate::rack::Rack,
    modules: Vec<String>,
    filtered: Option<Child>,
    route: Option<String>,
    rate: Option<u32>,
}

impl Mixer {
    pub fn ensure(&mut self, rate: u32) -> Result<(), String> {
        if self.rate.is_some_and(|old| old != rate) {
            self.stop();
        }
        let rate_arg = format!("rate={rate}");
        if list("sources")?.iter().any(|entry| entry["name"] == MIC) {
            if self.modules.is_empty() {
                return Err("Another soundboard process owns the virtual microphone.".to_owned());
            }
            return Ok(());
        }
        self.stop();
        let mix_name = format!("sink_name={MIX}");
        let mic_name = format!("source_name={MIC}");
        let master = format!("master={MIX}.monitor");
        let description = format!(
            "source_properties='device.description=\"{LABEL}\" audio.rate={rate} audio.format=F32LE'"
        );
        let result = (|| {
            self.modules.push(pactl(&[
                "load-module",
                "module-null-sink",
                &mix_name,
                "sink_properties='device.description=\"MicMash Mix\"'",
                &rate_arg,
                "format=float32le",
                "channels=2",
            ])?);
            self.modules.push(pactl(&[
                "load-module",
                "module-remap-source",
                &master,
                &mic_name,
                &description,
                &rate_arg,
                "format=float32le",
                "channels=2",
            ])?);
            Ok(())
        })();
        if result.is_err() {
            self.stop();
        } else {
            self.rate = Some(rate);
        }
        result
    }

    pub fn sync(
        &mut self,
        mic: Option<&str>,
        cleanup: bool,
        effects: &Effects,
        directory: &Path,
        rate: u32,
        quality: u8,
        monitor: Option<&str>,
    ) -> Result<&'static str, String> {
        self.ensure(rate)?;
        let destination = monitor.unwrap_or(MIX);
        let desired = mic
            .map(|name| effects.configuration_at_rate(name, cleanup, rate, quality, destination));
        let slots = if mic.is_some() && !effects.bypass {
            effects.rack.as_slice()
        } else {
            &[]
        };
        if let Err(error) = self.rack.sync(slots) {
            self.stop_input();
            return Err(error);
        }
        let filter_exited = self
            .filtered
            .as_mut()
            .is_some_and(|child| child.try_wait().ok().flatten().is_some());
        if desired != self.route || filter_exited {
            self.stop_input();
            if let Some(config) = &desired {
                let path = directory.join("mic-chain.conf");
                std::fs::write(&path, config).map_err(|error| error.to_string())?;
                self.filtered = Some(
                    crate::diagnostics::spawn(
                        Command::new("pipewire")
                            .arg("-c")
                            .arg(path)
                            .stdout(Stdio::null()),
                        "mic filter",
                    )
                    .map_err(|error| error.to_string())?,
                );
            }
            self.route = desired;
        }
        if mic.is_some() {
            let links = Command::new("pw-link")
                .arg("-l")
                .output()
                .map_err(|error| error.to_string())?;
            let text = String::from_utf8_lossy(&links.stdout);
            let mut lines = text.lines().peekable();
            let ready = std::iter::from_fn(|| {
                let current = lines.next()?;
                Some(
                    current.contains("linux_soundboard_noise_output:")
                        && lines
                            .peek()
                            .is_some_and(|next| next.contains(&format!("{destination}:"))),
                )
            })
            .any(|linked| linked);
            let rack_ready = slots.is_empty()
                || (text.contains("|-> MicMash_Rack:audio-in1")
                    && text.contains("|-> linux_soundboard_rack_return:input_MONO"));
            return Ok(if !rack_ready {
                "Connecting plugin rack…"
            } else if !ready {
                "Mic effects unavailable"
            } else if monitor.is_some() {
                "Monitoring · chat mic muted"
            } else if effects.bypass && effects.gain == 0 {
                "Dry mic + clips"
            } else if effects.enabled(cleanup) {
                "Mic effects on"
            } else {
                "Mic + clips"
            });
        }
        Ok(if mic.is_some() {
            "Mic + clips"
        } else {
            "Clips only"
        })
    }

    pub fn stop_input(&mut self) {
        if let Some(mut filter) = self.filtered.take() {
            stop_child(&mut filter);
        }
        self.route = None;
    }

    pub fn stop(&mut self) {
        #[cfg(target_os = "linux")]
        self.mirror.stop();
        self.stop_input();
        self.rack.stop();
        self.rate = None;
        for module in self.modules.drain(..).rev() {
            let _ = pactl(&["unload-module", &module]);
        }
    }
}

impl Drop for Mixer {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(not(windows))]
pub fn decode(path: &Path, wave: &Path, volume: u16, rate: u32) -> io::Result<Child> {
    let mut command = Command::new("ffmpeg");

    crate::diagnostics::spawn(
        command
            .args(["-nostdin", "-v", "error", "-y", "-i"])
            .arg(path)
            .args([
                "-map",
                "0:a:0",
                "-ac",
                "2",
                "-ar",
                &rate.to_string(),
                "-c:a",
                "pcm_f32le",
                "-af",
                &format!("volume={:.2}", f32::from(volume) / 100.0),
            ])
            .arg(wave),
        "ffmpeg",
    )
}

#[cfg(not(windows))]
pub fn playback(wave: &Path, device: &str) -> io::Result<Child> {
    crate::diagnostics::spawn(
        Command::new("paplay")
            .arg("--client-name=MicMash")
            .arg("--stream-name=MicMash clip")
            .arg(format!("--device={device}"))
            .arg(wave),
        "paplay",
    )
}

#[cfg(windows)]
pub fn playback(wave: &Path, device: &str, volume: u16) -> io::Result<Child> {
    Command::new(std::env::current_exe()?)
        .arg("--play-windows")
        .arg(wave)
        .arg(device)
        .arg(volume.to_string())
        .spawn()
}

#[path = "audio_tests.rs"]
#[cfg(test)]
mod tests;
