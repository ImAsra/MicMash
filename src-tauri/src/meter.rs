use std::{
    io::Read,
    process::{Child, Command, Stdio},
};
use tauri::{AppHandle, Emitter};

use crate::{audio::stop_child, mic::OUTPUT};

const INPUT: &str = "linux_soundboard_mic_meter:input_MONO";

#[derive(Default)]
pub struct Meter {
    child: Option<Child>,
    enabled: bool,
}

impl Meter {
    pub fn enable(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.stop();
        }
    }

    pub fn sync(&mut self, app: &AppHandle, mic_on: bool) {
        if !self.enabled || !mic_on {
            self.stop();
            return;
        }
        let exited = self
            .child
            .as_mut()
            .is_some_and(|child| child.try_wait().ok().flatten().is_some());
        if self.child.is_none() || exited {
            self.stop();
            let Ok(mut child) = Command::new("pw-record")
                .args([
                    "--target",
                    "0",
                    "--properties",
                    "{ node.name = linux_soundboard_mic_meter node.dont-fallback = true }",
                    "--format",
                    "f32",
                    "--rate",
                    "48000",
                    "--channels",
                    "1",
                    "--channel-map",
                    "MONO",
                    "--latency",
                    "30ms",
                    "--raw",
                    "-",
                ])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            else {
                return;
            };
            let Some(mut stdout) = child.stdout.take() else {
                stop_child(&mut child);
                return;
            };
            let app = app.clone();
            std::thread::spawn(move || {
                let mut samples = [0; 9600];
                while stdout.read_exact(&mut samples).is_ok() {
                    let peak = samples
                        .chunks_exact(4)
                        .map(|bytes| f32::from_ne_bytes(bytes.try_into().unwrap()).abs())
                        .fold(0.0, f32::max);
                    let level = (20.0 * peak.max(0.0001).log10()).clamp(-80.0, 0.0);
                    let _ = app.emit("mic-peak", level);
                }
                let _ = app.emit("mic-peak", -80.0);
            });
            self.child = Some(child);
        }
        let Ok(links) = Command::new("pw-link").arg("-l").output() else {
            return;
        };
        let text = String::from_utf8_lossy(&links.stdout);
        if text.contains(&format!("|-> {INPUT}")) {
            return;
        }
        let Ok(ports) = Command::new("pw-link").arg("-o").output() else {
            return;
        };
        if let Some(port) = String::from_utf8_lossy(&ports.stdout)
            .lines()
            .find(|port| port.starts_with(&format!("{OUTPUT}:")))
        {
            let _ = Command::new("pw-link").args([port, INPUT]).output();
        }
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            stop_child(&mut child);
        }
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        self.stop();
    }
}
