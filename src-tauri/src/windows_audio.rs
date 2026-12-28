use rodio::{
    Decoder, Player,
    cpal::{
        self,
        traits::{DeviceTrait, HostTrait},
    },
    stream::DeviceSinkBuilder,
};
use std::{fs::File, path::Path};

pub fn devices() -> Result<Vec<(String, String)>, String> {
    let host = cpal::default_host();
    Ok(host
        .output_devices()
        .map_err(|error| error.to_string())?
        .filter_map(|device| Some((device.id().ok()?.to_string(), label(&device))))
        .collect())
}

pub fn default_device() -> Option<String> {
    cpal::default_host()
        .default_output_device()?
        .id()
        .ok()
        .map(|id| id.to_string())
}

pub fn run_player(path: &Path, id: &str, gain: u16) -> Result<(), String> {
    let host = cpal::default_host();
    let device = host
        .output_devices()
        .map_err(|error| error.to_string())?
        .find(|device| {
            device
                .id()
                .is_ok_and(|device_id| device_id.to_string() == id)
        })
        .ok_or("The selected Windows audio output is unavailable.")?;
    let sink = DeviceSinkBuilder::from_device(device)
        .map_err(|error| error.to_string())?
        .open_stream()
        .map_err(|error| error.to_string())?;
    let player = Player::connect_new(sink.mixer());
    let file = File::open(path).map_err(|error| error.to_string())?;
    player.set_volume(f32::from(gain.min(400)) / 100.0);
    player.append(Decoder::try_from(file).map_err(|error| error.to_string())?);
    player.sleep_until_end();
    Ok(())
}

use cpal::traits::StreamTrait;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

fn label(dev: &cpal::Device) -> String {
    dev.description()
        .map(|d| {
            d.extended()
                .first()
                .cloned()
                .unwrap_or_else(|| format!("{} ({})", d.name(), d.driver().unwrap_or("Windows")))
        })
        .unwrap_or_default()
}

pub use crate::windows_cables::cable_label;
pub fn inputs() -> Result<Vec<(String, String)>, String> {
    Ok(cpal::default_host()
        .input_devices()
        .map_err(|e| e.to_string())?
        .filter_map(|dev| {
            let name = label(&dev);
            (!cable_label(&name)).then_some((dev.id().ok()?.to_string(), name))
        })
        .collect())
}

pub fn cable(selection: &str) -> Option<String> {
    crate::windows_cables::choose(selection, devices().ok()?)
}

pub fn headphones(selection: &str) -> Option<String> {
    let id = if selection.is_empty() {
        default_device()?
    } else {
        selection.to_owned()
    };
    devices()
        .ok()?
        .into_iter()
        .find(|(key, name)| key == &id && !cable_label(name))
        .map(|d| d.0)
}

use crate::test_input::{RATE, Signal, TestInput};
pub fn decode_test(path: &Path) -> Result<Vec<f32>, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let decoder = Decoder::try_from(file).map_err(|e| e.to_string())?;
    let limit = RATE as usize * 300;
    let stereo = rodio::source::UniformSourceIterator::new(
        decoder,
        rodio::ChannelCount::new(2).unwrap(),
        rodio::SampleRate::new(RATE).unwrap(),
    );
    let mut samples = Vec::new();
    let mut left = None;
    for x in stereo {
        if let Some(l) = left.take() {
            if samples.len() == limit {
                return Err("Choose a recording up to five minutes long.".into());
            }
            samples.push((l + x) * 0.5);
        } else {
            left = Some(x)
        }
    }
    if samples.is_empty() {
        return Err("No audio samples found.".into());
    }
    Ok(samples)
}

struct Simulated {
    signal: Signal,
    processor: Box<Processor>,
    incoming: rtrb::Consumer<Box<Processor>>,
    outgoing: rtrb::Producer<Box<Processor>>,
    meter: Arc<AtomicU32>,
    count: usize,
    peak: f32,
}
impl Simulated {
    fn next_sample(&mut self) -> f32 {
        if self.count == 0 && !self.outgoing.is_full() {
            if let Ok(next) = self.incoming.pop() {
                let _ = self
                    .outgoing
                    .push(std::mem::replace(&mut self.processor, next));
            }
        }
        let y = self.processor.process(self.signal.sample());
        self.peak = self.peak.max(y.abs());
        self.count += 1;
        if self.count == 240 {
            self.meter.fetch_max(self.peak.to_bits(), Ordering::Relaxed);
            self.peak = 0.;
            self.count = 0;
        }
        y
    }
}
enum Feed {
    Capture(rtrb::Consumer<f32>),
    Test(Box<Simulated>),
}
// Never block the playback callback while waiting for the capture clock.
struct LiveInput {
    feed: Feed,
    rate: rodio::SampleRate,
}
impl Iterator for LiveInput {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        Some(match &mut self.feed {
            Feed::Capture(rx) => rx.pop().unwrap_or(0.),
            Feed::Test(s) => s.next_sample(),
        })
    }
}
impl rodio::Source for LiveInput {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> rodio::ChannelCount {
        rodio::ChannelCount::MIN
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

use crate::{mic::Effects, windows_cleanup::Processor};
use std::sync::atomic::AtomicU32;

pub struct Bridge {
    peak: Arc<AtomicU32>,
    effects: Effects,
    noise: bool,
    rate: u32,
    changes: rtrb::Producer<Box<Processor>>,
    retired: rtrb::Consumer<Box<Processor>>,

    _capture: Option<cpal::Stream>,
    hz: Arc<AtomicU32>,
    _output: rodio::MixerDeviceSink,
    failed: Arc<AtomicBool>,
    input: String,
    output: String,
}
impl Bridge {
    pub fn level(&self) -> f32 {
        let peak = f32::from_bits(self.peak.swap(0, Ordering::Relaxed));
        (20. * peak.max(0.0001).log10()).clamp(-80., 0.)
    }
}

pub fn sync(
    bridge: &mut Option<Bridge>,
    enabled: bool,
    selection: &str,
    send: &str,
    preview: Option<&str>,
    fx: &Effects,
    noise: bool,
    test: Option<TestInput>,
    file: Option<&Arc<Vec<f32>>>,
) -> Result<&'static str, String> {
    let cable_test = test.is_some_and(|t| t.cable);
    let route = if cable_test {
        "VB-CABLE · Test mic live"
    } else if preview.is_some() {
        "Private monitor · chat mic muted"
    } else {
        "VB-CABLE · Mic and clips"
    };
    let output = if cable_test {
        cable(send).ok_or("VB-CABLE unavailable")?
    } else if let Some(id) = preview {
        headphones(id).ok_or("Select a physical headphone output first.")?
    } else if let Some(id) = cable(send) {
        id
    } else {
        *bridge = None;
        return Ok("Preview only · VB-CABLE unavailable");
    };
    if !enabled {
        *bridge = None;
        return Ok("VB-CABLE · Clips only");
    }
    let host = cpal::default_host();
    let (mic, input) = if let Some(t) = test {
        (
            None,
            if t.file { "test:file" } else { "test:tone" }.to_owned(),
        )
    } else {
        let mic = if selection.is_empty() {
            host.default_input_device()
        } else {
            host.input_devices()
                .ok()
                .and_then(|mut ds| ds.find(|d| d.id().is_ok_and(|id| id.to_string() == selection)))
        };
        let Some(mic) = mic.filter(|d| !cable_label(&label(d))) else {
            *bridge = None;
            return Err("Choose a physical microphone in Settings".into());
        };
        let input = mic.id().map_err(|e| e.to_string())?.to_string();
        (Some(mic), input)
    };
    if let Some(b) = bridge
        .as_mut()
        .filter(|b| b.input == input && b.output == output && !b.failed.load(Ordering::Relaxed))
    {
        if let Some(t) = test {
            b.hz.store(t.hz, Ordering::Relaxed);
        }
        while b.retired.pop().is_ok() {}
        if &b.effects != fx || b.noise != noise {
            b.changes
                .push(Box::new(Processor::new(fx, b.rate, noise)))
                .map_err(|_| "Audio processor is busy")?;
            b.effects = fx.clone();
            b.noise = noise;
        }
        return Ok(route);
    }
    *bridge = None;
    let target = host
        .output_devices()
        .map_err(|e| e.to_string())?
        .find(|d| d.id().is_ok_and(|id| id.to_string() == output))
        .ok_or("Cable disconnected")?;
    let config = mic
        .as_ref()
        .map(|m| m.default_input_config().map(|c| c.config()))
        .transpose()
        .map_err(|e| e.to_string())?;
    let rate = rodio::SampleRate::new(config.as_ref().map_or(RATE, |c| c.sample_rate))
        .ok_or("Invalid sample rate")?;
    let hz = Arc::new(AtomicU32::new(test.map_or(440, |t| t.hz)));
    let failed = Arc::new(AtomicBool::new(false));
    let on_error = || {
        let flag = failed.clone();
        move |e: cpal::StreamError| {
            flag.store(true, Ordering::Relaxed);
            log::warn!("Windows audio stream: {e}");
        }
    };
    let peak = Arc::new(AtomicU32::new(0));
    let meter = peak.clone();
    let mut processor = Box::new(Processor::new(fx, rate.get(), noise));
    let (changes, mut incoming) = rtrb::RingBuffer::new(4);
    let (mut outgoing, retired) = rtrb::RingBuffer::new(4);
    let (capture, feed) = if let (Some(mic), Some(config)) = (mic, config) {
        let channels = usize::from(config.channels);
        let (mut tx, rx) = rtrb::RingBuffer::new(rate.get() as usize / 10);
        let capture = mic
            .build_input_stream(
                &config,
                move |samples: &[f32], _| {
                    // Retire old processors off the audio thread, including their delay buffers.
                    if !outgoing.is_full() {
                        if let Ok(next) = incoming.pop() {
                            let _ = outgoing.push(std::mem::replace(&mut processor, next));
                        }
                    }
                    let mut max = 0f32;
                    for frame in samples.chunks_exact(channels) {
                        let sample = processor.process(frame.iter().sum::<f32>() / channels as f32);
                        max = max.max(sample.abs());
                        let _ = tx.push(sample);
                    }
                    meter.fetch_max(max.to_bits(), Ordering::Relaxed);
                },
                on_error(),
                None,
            )
            .map_err(|e| {
                format!("Cannot open microphone. Check Windows microphone permissions. {e}")
            })?;
        (Some(capture), Feed::Capture(rx))
    } else {
        let samples = if test.is_some_and(|t| t.file) {
            Some(file.ok_or("Choose a recording first")?.clone())
        } else {
            None
        };
        let signal = Signal::new(samples, hz.clone());
        (
            None,
            Feed::Test(Box::new(Simulated {
                signal,
                processor,
                incoming,
                outgoing,
                meter,
                count: 0,
                peak: 0.,
            })),
        )
    };
    let sink = DeviceSinkBuilder::from_device(target)
        .map_err(|e| e.to_string())?
        .with_error_callback(on_error())
        .open_stream()
        .map_err(|e| e.to_string())?;
    if let Some(stream) = &capture {
        stream.play().map_err(|e| e.to_string())?
    }
    sink.mixer().add(LiveInput { feed, rate });
    *bridge = Some(Bridge {
        peak,
        effects: fx.clone(),
        noise,
        rate: rate.get(),
        changes,
        retired,
        _capture: capture,
        hz,
        _output: sink,
        failed,
        input,
        output,
    });
    Ok(route)
}

// A normal app exit runs our existing audio and tray cleanup.
pub fn listen_for_setup(app: tauri::AppHandle) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateEventW(
            attr: *const std::ffi::c_void,
            manual: i32,
            initial: i32,
            name: *const u16,
        ) -> *mut std::ffi::c_void;
        fn WaitForSingleObject(event: *mut std::ffi::c_void, ms: u32) -> u32;
        fn CloseHandle(event: *mut std::ffi::c_void) -> i32;
    }
    std::thread::spawn(move || {
        let name: Vec<u16> = r"Local\MicMash.Setup.Quit.v1"
            .encode_utf16()
            .chain([0])
            .collect();
        // Name remains alive through CreateEventW and the handle belongs to this thread.
        unsafe {
            let event = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
            if event.is_null() {
                log::warn!("Installer quit event unavailable");
                return;
            }
            let requested = WaitForSingleObject(event, u32::MAX) == 0;
            CloseHandle(event);
            if requested {
                app.exit(0);
            }
        }
    });
}
