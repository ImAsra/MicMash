// One Windows process-loopback stream per selected playback process tree.
// No fallback to capturing an entire output when a selected application closes.
use crate::{share::Source, windows_audio};
use rodio::cpal::{
    self,
    traits::{DeviceTrait, HostTrait},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    thread,
    time::Duration,
};
use wasapi::{DeviceEnumerator, Direction, SessionState};
use windows::Win32::{Foundation::CloseHandle, System::Diagnostics::ToolHelp::*};

struct Apartment;
impl Apartment {
    fn open() -> Result<Self, String> {
        wasapi::initialize_mta().ok().map_err(|e| e.to_string())?;
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { wasapi::deinitialize() }
    }
}

fn processes() -> Result<BTreeMap<u32, (String, u32)>, String> {
    let mut map = BTreeMap::new();
    // Snapshot owns the handle. PROCESSENTRY32W is initialized before every read.
    unsafe {
        let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map_err(|e| e.to_string())?;
        let mut item = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(handle, &mut item);
        while ok.is_ok() {
            let end = item
                .szExeFile
                .iter()
                .position(|v| *v == 0)
                .unwrap_or(item.szExeFile.len());
            let name = String::from_utf16_lossy(&item.szExeFile[..end]).to_lowercase();
            map.insert(item.th32ProcessID, (name, item.th32ParentProcessID));
            ok = Process32NextW(handle, &mut item);
        }
        let _ = CloseHandle(handle);
    }
    Ok(map)
}
fn discord(name: &str) -> bool {
    matches!(
        name,
        "discord.exe" | "discordcanary.exe" | "discordptb.exe" | "vesktop.exe"
    )
}
fn sessions(capture: bool) -> Result<(BTreeMap<String, BTreeSet<u32>>, Vec<String>), String> {
    let _com = Apartment::open()?;
    let names = processes()?;
    let mut apps = BTreeMap::<String, BTreeSet<u32>>::new();
    let mut devices = vec![];
    let enumerator = DeviceEnumerator::new().map_err(|e| e.to_string())?;
    let dir = if capture {
        Direction::Capture
    } else {
        Direction::Render
    };
    for device in (&enumerator
        .get_device_collection(dir)
        .map_err(|e| e.to_string())?)
        .into_iter()
        .flatten()
    {
        let label = device.get_friendlyname().unwrap_or_default();
        let cable = windows_audio::cable_label(&label);
        devices.push(device.get_id().unwrap_or_default());
        if capture != cable {
            continue;
        }
        let Ok(list) = device
            .get_iaudiosessionmanager()
            .and_then(|m| m.get_audiosessionenumerator())
        else {
            if capture {
                return Err("Cable sessions unavailable".into());
            }
            continue;
        };
        for ctl in (&list).into_iter().flatten() {
            if !matches!(ctl.get_state(), Ok(SessionState::Active)) {
                continue;
            }
            let Ok(mut id) = ctl.get_process_id() else {
                continue;
            };
            let Some((name, _)) = names.get(&id) else {
                continue;
            };
            if id == 0
                || id == std::process::id()
                || (!capture && discord(name))
                || matches!(
                    name.as_str(),
                    "micmash.exe" | "linux-soundboard.exe" | "msedgewebview2.exe" | "audiodg.exe"
                )
            {
                continue;
            }
            // Merge browser subprocesses without ascending into explorer or another app.
            for _ in 0..32 {
                let parent = names[&id].1;
                if !names.get(&parent).is_some_and(|(n, _)| n == name) {
                    break;
                }
                id = parent;
            }
            apps.entry(name.clone()).or_default().insert(id);
        }
    }
    devices.sort();
    Ok((apps, devices))
}
pub fn sources() -> Result<Vec<Source>, String> {
    let (apps, _) = sessions(false)?;
    let mut list = vec![Source {
        id: "system".into(),
        label: "Entire system".into(),
    }];
    list.extend(apps.keys().map(|name| Source {
        id: format!("app:{name}"),
        label: name.trim_end_matches(".exe").to_owned(),
    }));
    Ok(list)
}
pub fn discord_state() -> Result<(u64, Vec<u64>, Vec<serde_json::Value>), String> {
    let (apps, devices) = sessions(true)?;
    Ok((
        1,
        apps.iter()
            .filter(|(name, _)| discord(name))
            .flat_map(|(_, ids)| ids)
            .map(|id| *id as u64)
            .collect(),
        devices
            .into_iter()
            .map(|id| serde_json::json!({"name":id,"index":0}))
            .collect(),
    ))
}

struct Playback {
    samples: rtrb::Consumer<[f32; 2]>,
    volume: Arc<AtomicU8>,
    stop: Arc<AtomicBool>,
    right: Option<f32>,
    primed: bool,
}
impl Iterator for Playback {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.stop.load(Ordering::Acquire) {
            return None;
        }
        if let Some(y) = self.right.take() {
            return Some(y);
        }
        if !self.primed && self.samples.slots() >= 960 {
            self.primed = true
        }
        let pair = if self.primed {
            self.samples.pop().unwrap_or_else(|_| {
                self.primed = false;
                [0.; 2]
            })
        } else {
            [0.; 2]
        };
        let gain = self.volume.load(Ordering::Relaxed) as f32 / 100.;
        self.right = Some(pair[1] * gain);
        Some(pair[0] * gain)
    }
}
impl rodio::Source for Playback {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> rodio::ChannelCount {
        rodio::ChannelCount::new(2).unwrap()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        rodio::SampleRate::new(48000).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
struct Capture(Arc<AtomicBool>);
impl Drop for Capture {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release)
    }
}
fn stream(
    pid: u32,
    stop: &AtomicBool,
    mut tx: rtrb::Producer<[f32; 2]>,
    ready: &std::sync::mpsc::Sender<Result<(), String>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let _com = Apartment::open()?;
    let format = wasapi::WaveFormat::new(32, 32, wasapi::SampleType::Float, 48000, 2, None);
    let mut client = wasapi::AudioClient::new_application_loopback_client(pid, true)?;
    client.initialize_client(
        &format,
        Direction::Capture,
        wasapi::StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: 0,
        },
        None,
    )?;
    let event = client.set_get_eventhandle()?;
    let input = client.get_audiocaptureclient()?;
    let mut data = vec![0u8; 8192 * 8];
    client.start_stream()?;
    ready.send(Ok(()))?;
    while !stop.load(Ordering::Acquire) {
        if event.wait_for_event(100).is_err() {
            continue;
        }
        while input.get_next_packet_size()?.unwrap_or(0) > 0 && !stop.load(Ordering::Acquire) {
            let (frames, _) = input.read_from_device(&mut data)?;
            if frames == 0 {
                break;
            }
            for pair in data[..frames as usize * 8].chunks_exact(8) {
                let _ = tx.push([
                    f32::from_le_bytes(pair[..4].try_into()?),
                    f32::from_le_bytes(pair[4..].try_into()?),
                ]);
            }
        }
    }
    client.stop_stream()?;
    Ok(())
}
#[derive(Default)]
pub struct Bus {
    pub cable: String,
    active: BTreeMap<(String, u32), Capture>,
    volume: Arc<AtomicU8>,
    sink: Option<rodio::MixerDeviceSink>,
    output: String,
    failed: Arc<AtomicBool>,
}
impl Bus {
    pub fn volume(&self, v: u8) {
        self.volume.store(v.min(200), Ordering::Relaxed)
    }
    pub fn stop(&mut self) {
        self.active.clear();
        self.sink = None;
        self.output.clear()
    }
    pub fn sync(&mut self, selection: &str, volume: u8) -> Result<(), String> {
        self.volume.store(volume.min(200), Ordering::Relaxed);
        if selection.is_empty() {
            self.stop();
            return Ok(());
        }
        let Some(output) = windows_audio::cable(&self.cable) else {
            self.stop();
            return Err("Select a working VB-CABLE output in Settings.".into());
        };
        if self.output != output || self.failed.load(Ordering::Acquire) {
            self.stop()
        }
        let apps = match sessions(false) {
            Ok((apps, _)) => apps,
            Err(e) => {
                self.stop();
                return Err(e);
            }
        };
        // Never feed a browser or other client reading our virtual mic back into the mix.
        let (readers, _) = sessions(true)?;
        if selection
            .strip_prefix("app:")
            .is_some_and(|name| readers.contains_key(name))
        {
            return Err("This app is using VB-CABLE as a microphone. Play audio in another app to avoid feedback.".into());
        }
        let wanted: BTreeSet<_> = apps
            .into_iter()
            .filter(|(name, _)| !readers.contains_key(name))
            .filter(|(name, _)| {
                selection == "system" || selection.strip_prefix("app:") == Some(name.as_str())
            })
            .flat_map(|(name, ids)| ids.into_iter().map(move |id| (name.clone(), id)))
            .collect();
        self.active
            .retain(|key, cap| wanted.contains(key) && !cap.0.load(Ordering::Acquire));
        if wanted.is_empty() {
            self.stop();
            return Ok(());
        }
        if self.sink.is_none() {
            let device = cpal::default_host()
                .output_devices()
                .map_err(|e| e.to_string())?
                .find(|d| d.id().is_ok_and(|id| id.to_string() == output))
                .ok_or("Cable disconnected")?;
            self.failed = Arc::new(AtomicBool::new(false));
            let flag = self.failed.clone();
            self.sink = Some(
                rodio::stream::DeviceSinkBuilder::from_device(device)
                    .map_err(|e| e.to_string())?
                    .with_error_callback(move |e| {
                        log::warn!("Share output failed: {e}");
                        flag.store(true, Ordering::Release)
                    })
                    .open_stream()
                    .map_err(|e| e.to_string())?,
            );
            self.output = output;
        }
        for key in wanted {
            if self.active.contains_key(&key) {
                continue;
            }
            let pid = key.1;
            let (tx, rx) = rtrb::RingBuffer::new(4800);
            let flag = Arc::new(AtomicBool::new(false));
            let guard = Capture(flag.clone());
            let running = flag.clone();
            let (ready, result) = std::sync::mpsc::channel();
            thread::spawn(move || {
                if let Err(e) = stream(pid, &running, tx, &ready) {
                    log::warn!("Audio sharing {pid}: {e}");
                    let _ = ready.send(Err(format!(
                        "App capture failed. Use Windows 11 or a compatible build. {e}"
                    )));
                }
                running.store(true, Ordering::Release);
            });
            result
                .recv_timeout(Duration::from_secs(2))
                .map_err(|_| "Windows app capture timed out")??;
            self.sink.as_ref().unwrap().mixer().add(Playback {
                samples: rx,
                volume: self.volume.clone(),
                stop: flag,
                right: None,
                primed: false,
            });
            self.active.insert(key, guard);
        }
        Ok(())
    }
}

pub fn report(input: String, output: String, send: String) -> Result<serde_json::Value, String> {
    let _com = Apartment::open()?;
    let enumerator = DeviceEnumerator::new().map_err(|e| e.to_string())?;
    let cable = windows_audio::cable(&send).unwrap_or_default();
    let mut rows = Vec::new();
    for (role, direction, id) in [
        ("Microphone", Direction::Capture, input),
        ("Headphones", Direction::Render, output),
        ("VB-CABLE mix", Direction::Render, cable),
    ] {
        let mut row = serde_json::json!({"role":role,"driver":"WASAPI","state":"Unavailable"});
        let device = if id.is_empty() {
            enumerator.get_default_device(direction)
        } else {
            enumerator.get_device(id.split_once(':').map_or(&id, |x| x.1))
        };
        if let Ok(device) = device {
            let name = device.get_friendlyname().unwrap_or_default();
            if windows_audio::cable_label(&name) == (role == "VB-CABLE mix") {
                row["name"] = name.into();
                row["state"] = "Connected".into();
                if let Ok(f) = device.get_device_format() {
                    row["spec"] = format!(
                        "{} Hz · {} bit",
                        f.get_samplespersec(),
                        f.get_validbitspersample()
                    )
                    .into();
                    row["map"] = f.get_nchannels().to_string().into();
                }
                if let Ok(value) = device
                    .get_audiometerinformation()
                    .and_then(|meter| meter.get_peak_value())
                {
                    row["level"] = serde_json::json!({"peak":if value>0.{Some(20.*value.log10())}else{None},"full_scale":value>=1.});
                }
            }
        }
        rows.push(row);
    }
    Ok(rows.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_stereo_has_independent_gain_mute_and_stop() {
        let (mut producer, samples) = rtrb::RingBuffer::new(1024);
        let mut stream = Playback {
            samples,
            volume: Arc::new(AtomicU8::new(100)),
            stop: Arc::new(AtomicBool::new(false)),
            right: None,
            primed: false,
        };
        assert_eq!([stream.next(), stream.next()], [Some(0.), Some(0.)]);
        for _ in 0..960 {
            producer.push([0.25, -0.5]).unwrap()
        }
        for (level, left, right) in [
            (100, 0.25, -0.5),
            (200, 0.5, -1.),
            (0, 0., 0.),
            (50, 0.125, -0.25),
        ] {
            stream.volume.store(level, Ordering::Relaxed);
            assert_eq!([stream.next(), stream.next()], [Some(left), Some(right)]);
        }
        stream.stop.store(true, Ordering::Release);
        assert_eq!(stream.next(), None);
    }
}
