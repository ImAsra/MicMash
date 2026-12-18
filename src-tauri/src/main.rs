#![cfg_attr(windows, windows_subsystem = "windows")]

mod audio;
mod dependencies;
mod diagnostics;
#[cfg(target_os = "linux")]
mod join_sound;
mod meter;
mod mic;
mod rack;
mod share;
#[cfg(target_os = "linux")]
mod signals;
#[cfg(windows)]
mod windows_audio;

use audio::{Mixer, Playback};
#[cfg(not(windows))]
use audio::{MIC, MIX};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Child,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, State, WindowEvent,
};
use tauri_plugin_dialog::DialogExt;
use walkdir::WalkDir;

const APP_ID: &str = "org.linuxsoundboard.app";
const EXTENSIONS: &[&str] = &[
    "mp3", "wav", "flac", "ogg", "opus", "m4a", "aac", "aiff", "aif", "wma",
];

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct MicProfile {
    input: String,
    passthrough: bool,
    noise: bool,
    effects: mic::Effects,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
struct Settings {
    folder: String,
    input: String,
    output: String,
    send_output: String,
    passthrough: bool,
    noise: bool,
    monitor: bool,
    startup: bool,
    start_in_tray: Option<bool>,
    join_clip: String,
    output_rate: u32,
    resample_quality: u8,
    close_to_tray: bool,
    volume: u8,
    shortcuts: BTreeMap<String, serde_json::Value>,
    clip_volumes: BTreeMap<String, u8>,
    effects: mic::Effects,
    mic_profiles: BTreeMap<String, MicProfile>,
}

impl Default for Settings {
    fn default() -> Self {
        let folder = dirs::audio_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_default()
            .join("Soundboard");
        Self {
            folder: folder.to_string_lossy().into(),
            input: String::new(),
            output: String::new(),
            send_output: String::new(),
            passthrough: true,
            noise: false,
            monitor: true,
            startup: false,
            start_in_tray: None,
            join_clip: String::new(),
            output_rate: 48000,
            resample_quality: 4,
            close_to_tray: true,
            volume: 100,
            shortcuts: BTreeMap::new(),
            clip_volumes: BTreeMap::new(),
            effects: mic::Effects::default(),
            mic_profiles: BTreeMap::new(),
        }
    }
}

#[derive(Serialize)]
struct Clip {
    path: String,
    title: String,
}
#[derive(Serialize)]
struct Device {
    id: String,
    label: String,
}
#[derive(Serialize)]
struct Devices {
    inputs: Vec<Device>,
    outputs: Vec<Device>,
}
#[derive(Serialize)]
struct BoardData {
    platform: &'static str,
    settings: Settings,
    clips: Vec<Clip>,
    route: String,
}

struct ClipJob {
    children: Vec<Child>,
    path: String,
    mode: &'static str,
    status: String,
}
impl Drop for ClipJob {
    fn drop(&mut self) {
        for child in &mut self.children {
            audio::stop_child(child);
        }
    }
}

struct Engine {
    preview: Option<(MicProfile, String)>,
    settings: Settings,
    settings_path: PathBuf,
    work: tempfile::TempDir,
    mixer: Mixer,
    meter: meter::Meter,
    #[cfg(target_os = "linux")]
    shortcut_session: Option<Child>,
    share_selection: String,
    share_bus: share::Bus,
    share_volume: u8,
    route: String,
    jobs: BTreeMap<u64, ClipJob>,
    next_id: u64,
}

impl Engine {
    fn stop(&mut self) {
        self.jobs.clear();
    }

    fn playback_status(&self, app: &AppHandle, error: Option<&str>) {
        let active: BTreeMap<_, _> = self
            .jobs
            .values()
            .map(|job| (&job.path, job.mode))
            .collect();
        let _ = app.emit("active-clips", active);
        let status = error
            .or_else(|| {
                self.jobs
                    .values()
                    .next_back()
                    .map(|job| job.status.as_str())
            })
            .unwrap_or("Ready");
        let _ = app.emit("playback-status", status);
    }

    #[cfg(not(windows))]
    fn sync_audio(&mut self) {
        let result = (|| {
            let preview = self.preview.as_ref();
            let (source, noise, effects) = match preview {
                Some((draft, _)) => (&draft.input, draft.noise, &draft.effects),
                None => (
                    &self.settings.input,
                    self.settings.noise,
                    &self.settings.effects,
                ),
            };
            let inputs = audio::list("sources")?;
            let acceptable = |name: &str| name != MIC && !name.ends_with(".monitor");
            let default = audio::pactl(&["get-default-source"])?;
            let selected = if source.is_empty() && !acceptable(&default) {
                inputs
                    .iter()
                    .filter_map(|entry| entry["name"].as_str())
                    .find(|name| acceptable(name))
                    .unwrap_or_default()
            } else if source.is_empty() {
                &default
            } else {
                source
            };
            let input = (preview.is_some() || self.settings.passthrough)
                .then_some(selected)
                .filter(|name| {
                    acceptable(name) && inputs.iter().any(|entry| entry["name"] == *name)
                });
            let status = self.mixer.sync(
                input,
                noise,
                effects,
                self.work.path(),
                self.settings.output_rate,
                self.settings.resample_quality,
                preview.map(|(_, sink)| sink.as_str()),
            )?;
            Ok::<_, String>(
                if (preview.is_some() || self.settings.passthrough) && input.is_none() {
                    "Mic unavailable".to_owned()
                } else {
                    status.to_owned()
                },
            )
        })();
        self.route = result.unwrap_or_else(|error| format!("Audio unavailable: {error}"));
    }
    #[cfg(windows)]
    fn sync_audio(&mut self) {
        self.route = if self.settings.send_output.is_empty() {
            "Windows · Preview only".into()
        } else {
            "Windows · Cable output".into()
        };
    }
}

type Shared = Mutex<Engine>;

fn clips(folder: &str) -> Vec<Clip> {
    if folder.is_empty() {
        return Vec::new();
    }
    let mut list: Vec<_> = WalkDir::new(folder)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file() && supported(entry.path()))
        .map(|entry| Clip {
            title: entry
                .path()
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .replace(['_', '-'], " "),
            path: entry.path().to_string_lossy().into_owned(),
        })
        .collect();
    list.sort_by(|first, second| {
        first
            .title
            .to_lowercase()
            .cmp(&second.title.to_lowercase())
            .then(first.path.cmp(&second.path))
    });
    list
}

fn supported(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str()))
}

#[tauri::command]
async fn signal_levels(app: AppHandle) -> Result<serde_json::Value, String> {
    #[cfg(target_os = "linux")]
    return tauri::async_runtime::spawn_blocking(move || {
        let input = app.state::<Shared>().lock().unwrap().settings.input.clone();
        let meters = app.state::<Mutex<signals::Meters>>();
        let visible = app
            .get_webview_window("main")
            .is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false));
        let mut meters = meters.lock().unwrap();
        if !visible {
            *meters = signals::Meters::default();
            return Ok(serde_json::json!([]));
        }
        let report = meters.report(&input)?;
        serde_json::to_value(report).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?;
    #[cfg(not(target_os = "linux"))]
    Ok(serde_json::json!([]))
}

#[tauri::command]
fn stop_signal_levels(app: AppHandle) {
    #[cfg(target_os = "linux")]
    {
        *app.state::<Mutex<signals::Meters>>().lock().unwrap() = signals::Meters::default();
    }
}

#[tauri::command]
fn board(state: State<'_, Shared>) -> BoardData {
    let engine = state.lock().unwrap();
    let settings = engine.settings.clone();
    let route = engine.route.clone();
    drop(engine);
    BoardData {
        platform: std::env::consts::OS,
        clips: clips(&settings.folder),
        settings,
        route,
    }
}

#[cfg(not(windows))]
#[tauri::command]
fn devices() -> Result<Devices, String> {
    fn entries(kind: &str) -> Result<Vec<Device>, String> {
        Ok(audio::list(kind)?
            .iter()
            .filter_map(|entry| {
                let id = entry["name"].as_str()?;
                if [MIC, MIX].contains(&id) || id.ends_with(".monitor") {
                    return None;
                }
                Some(Device {
                    id: id.into(),
                    label: entry["description"].as_str().unwrap_or(id).into(),
                })
            })
            .collect())
    }
    Ok(Devices {
        inputs: entries("sources")?,
        outputs: entries("sinks")?,
    })
}

#[cfg(windows)]
#[tauri::command]
fn devices() -> Result<Devices, String> {
    Ok(Devices {
        inputs: Vec::new(),
        outputs: windows_audio::devices()?
            .into_iter()
            .map(|(id, label)| Device { id, label })
            .collect(),
    })
}

#[tauri::command]
async fn choose_folder(app: AppHandle) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Choose clip folder")
            .blocking_pick_folder()
            .and_then(|path| path.into_path().ok())
            .map(|path| path.to_string_lossy().into_owned())
    })
    .await
    .ok()
    .flatten()
}

fn desktop_arg(value: &str) -> String {
    format!(
        "\"{}\"",
        value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('`', "\\`")
            .replace('$', "\\$")
            .replace('%', "%%")
    )
}

#[cfg(not(windows))]
fn configure_startup(enabled: bool) -> Result<(), String> {
    let directory = dirs::config_dir()
        .ok_or("Could not locate your configuration folder.")?
        .join("autostart");
    let path = directory.join(format!("{APP_ID}.desktop"));
    if enabled {
        let executable = match std::env::var_os("APPIMAGE") {
            Some(path) => PathBuf::from(path),
            None => std::env::current_exe().map_err(|error| error.to_string())?,
        };
        fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
        fs::write(
            path,
            format!(
                "[Desktop Entry]\nType=Application\nName=MicMash\nExec={} --tray\nIcon=micmash\n",
                desktop_arg(&executable.to_string_lossy())
            ),
        )
        .map_err(|error| error.to_string())?;
    } else if path.exists() {
        fs::remove_file(path).map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[cfg(windows)]
fn configure_startup(enabled: bool) -> Result<(), String> {
    use std::{os::windows::process::CommandExt, process::Command};
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    let name = "LinuxSoundboard";
    let mut command = Command::new("reg");
    command.creation_flags(0x08000000);
    if enabled {
        let path = std::env::current_exe().map_err(|error| error.to_string())?;
        let value = format!(r#""{}" --tray"#, path.display());
        command.args(["add", key, "/v", name, "/t", "REG_SZ", "/d", &value, "/f"]);
    } else {
        command.args(["delete", key, "/v", name, "/f"]);
    }
    let status = command.status().map_err(|error| error.to_string())?;
    if status.success() || !enabled {
        Ok(())
    } else {
        Err("Could not configure Windows startup.".into())
    }
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, Shared>,
    settings: Settings,
) -> Result<(), String> {
    let mut engine = state.lock().unwrap();
    if settings.folder != engine.settings.folder && !Path::new(&settings.folder).is_dir() {
        return Err("Choose an existing folder.".to_owned());
    }
    if settings.startup != engine.settings.startup {
        configure_startup(settings.startup)?;
    }
    if settings.resample_quality > 14 {
        return Err("Resampler quality must be between 0 and 14.".into());
    }
    if !(8000..=192000).contains(&settings.output_rate) {
        return Err("Choose a sample rate between 8000 and 192000 Hz.".into());
    }
    let bytes = serde_json::to_vec_pretty(&settings).map_err(|error| error.to_string())?;
    #[cfg(target_os = "linux")]
    let changed = settings.output_rate != engine.settings.output_rate;
    #[cfg(target_os = "linux")]
    if changed {
        engine.stop();
        engine.playback_status(&app, None);
        engine.share_bus.stop();
        if let Err(error) = engine.mixer.ensure(settings.output_rate) {
            engine.sync_audio();
            return Err(format!("Could not apply the output rate: {error}"));
        }
    }
    if let Err(error) = fs::write(&engine.settings_path, bytes) {
        #[cfg(target_os = "linux")]
        if changed {
            engine.sync_audio();
        }
        return Err(error.to_string());
    }
    log::info!(
        "Settings saved: join clip={:?}, volume={}, passthrough={}, cleanup={}, effects bypass={}",
        settings.join_clip,
        settings.volume,
        settings.passthrough,
        settings.noise,
        settings.effects.bypass
    );
    engine.settings = settings;
    engine.sync_audio();
    let _ = app.emit("audio-route", &engine.route);
    Ok(())
}

#[tauri::command]
fn connect_shortcuts(app: AppHandle, state: State<'_, Shared>) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        use std::{
            io::{BufRead, BufReader, Write},
            process::Stdio,
        };
        let mut engine = state.lock().unwrap();
        if let Some(mut old) = engine.shortcut_session.take() {
            audio::stop_child(&mut old);
        }
        if engine.settings.shortcuts.is_empty() {
            return Ok(());
        }
        let mut child = dependencies::host_python()
            .args(["-u", "-c", include_str!("shortcut_portal.py")])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let data = serde_json::to_string(&engine.settings.shortcuts).map_err(|e| e.to_string())?;
        writeln!(child.stdin.as_mut().unwrap(), "{data}").map_err(|e| e.to_string())?;
        let output = child.stdout.take().unwrap();
        engine.shortcut_session = Some(child);
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if let Ok(message) = serde_json::from_str::<serde_json::Value>(&line) {
                    log::debug!("Desktop shortcut: {message}");
                    let _ = app.emit("desktop-shortcut", message);
                }
            }
        });
    }
    Ok(())
}

#[tauri::command]
fn save_shortcuts(
    state: State<'_, Shared>,
    shortcuts: BTreeMap<String, serde_json::Value>,
) -> Result<(), String> {
    let mut engine = state.lock().unwrap();
    let mut settings = engine.settings.clone();
    settings.shortcuts = shortcuts;
    let bytes = serde_json::to_vec_pretty(&settings).map_err(|error| error.to_string())?;
    fs::write(&engine.settings_path, bytes).map_err(|error| error.to_string())?;
    engine.settings = settings;
    Ok(())
}

#[tauri::command]
fn save_clip_volume(state: State<'_, Shared>, path: String, volume: u8) -> Result<(), String> {
    let mut engine = state.lock().unwrap();
    let mut settings = engine.settings.clone();
    if volume == 100 {
        settings.clip_volumes.remove(&path);
    } else {
        settings.clip_volumes.insert(path, volume.min(200));
    }
    let bytes = serde_json::to_vec_pretty(&settings).map_err(|error| error.to_string())?;
    fs::write(&engine.settings_path, bytes).map_err(|error| error.to_string())?;
    engine.settings = settings;
    Ok(())
}

#[tauri::command]
fn save_mic_profile(
    state: State<'_, Shared>,
    name: String,
    profile: Option<MicProfile>,
) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 48 {
        return Err("Enter a profile name with 1 to 48 characters.".to_owned());
    }
    let mut engine = state.lock().unwrap();
    let mut settings = engine.settings.clone();
    if let Some(profile) = profile {
        settings.mic_profiles.insert(name.to_owned(), profile);
    } else {
        settings.mic_profiles.remove(name);
    }
    let bytes = serde_json::to_vec_pretty(&settings).map_err(|error| error.to_string())?;
    fs::write(&engine.settings_path, bytes).map_err(|error| error.to_string())?;
    engine.settings = settings;
    Ok(())
}

#[tauri::command]
fn audio_share_sources() -> Result<Vec<share::Source>, String> {
    share::sources()
}

#[tauri::command]
fn set_audio_share(state: State<'_, Shared>, selection: String, volume: u8) -> Result<(), String> {
    let mut engine = state.lock().unwrap();
    log::info!("Sharing selection={selection:?}, volume={volume}");
    engine.share_bus.sync(&selection, volume.min(200))?;
    engine.share_volume = volume.min(200);
    engine.share_selection = selection;
    Ok(())
}

#[tauri::command]
fn rack_editor(state: State<'_, Shared>, id: String, native: bool) -> Result<(), String> {
    state.lock().unwrap().mixer.rack.edit(&id, native)
}
#[tauri::command]
fn snapshot_voice_plugins(
    state: State<'_, Shared>,
    slots: Vec<rack::Slot>,
    ids: Vec<String>,
) -> Result<(), String> {
    state.lock().unwrap().mixer.rack.snapshot(&slots, &ids)
}
#[tauri::command]
fn save_rack_state(state: State<'_, Shared>) -> Result<(), String> {
    state.lock().unwrap().mixer.rack.save()
}

#[tauri::command]
fn preview_voice(
    app: AppHandle,
    state: State<'_, Shared>,
    draft: Option<MicProfile>,
    destination: Option<String>,
    start: bool,
) -> Result<(), String> {
    let mut engine = state.lock().unwrap();
    match draft {
        Some(profile) if start => {
            let output = destination.unwrap_or_default();
            if output == audio::MIX
                || !audio::list("sinks")?.iter().any(|sink| {
                    sink["name"] == output
                        && sink["properties"]["device.id"].is_string()
                        && sink["properties"]["node.virtual"] != "true"
                })
            {
                return Err("Select a physical headphone output first.".into());
            }
            engine.mixer.stop_input();
            engine.preview = Some((profile, output));
        }
        Some(profile) => {
            let Some((draft, _)) = &mut engine.preview else {
                return Ok(());
            };
            *draft = profile;
        }
        None => {
            if engine.preview.take().is_none() {
                return Ok(());
            }
            engine.mixer.stop_input();
        }
    }
    engine.sync_audio();
    let _ = app.emit("audio-route", &engine.route);
    Ok(())
}

#[tauri::command]
fn monitor_mic(app: AppHandle, state: State<'_, Shared>, enabled: bool) {
    if cfg!(windows) {
        return;
    }
    let mut engine = state.lock().unwrap();
    let mic_on = engine.preview.is_some() || engine.settings.passthrough;
    engine.meter.enable(enabled);
    engine.meter.sync(&app, mic_on);
}

#[tauri::command]
fn stop(app: AppHandle, state: State<'_, Shared>) {
    log::debug!("Stop playback requested");
    let mut engine = state.lock().unwrap();
    engine.stop();
    engine.playback_status(&app, None);
}

#[tauri::command]
fn play(
    app: AppHandle,
    state: State<'_, Shared>,
    path: String,
    mode: Playback,
    volume: u8,
    monitor: bool,
) -> Result<(), String> {
    let mut engine = state.lock().unwrap();
    let clip_volume = engine
        .settings
        .clip_volumes
        .get(&path)
        .copied()
        .unwrap_or(100);
    let volume = (u16::from(volume.min(200)) * u16::from(clip_volume.min(200)) + 50) / 100;
    let path = PathBuf::from(path)
        .canonicalize()
        .map_err(|error| error.to_string())?;
    let folder = Path::new(&engine.settings.folder)
        .canonicalize()
        .map_err(|error| error.to_string())?;
    if !path.starts_with(folder) || !path.is_file() || !supported(&path) {
        return Err("That audio file is outside the clip folder.".to_owned());
    }
    #[cfg(not(windows))]
    let output = if engine.settings.output.is_empty() {
        audio::pactl(&["get-default-sink"]).unwrap_or_default()
    } else {
        engine.settings.output.clone()
    };
    #[cfg(not(windows))]
    let destinations = audio::targets(mode, monitor, Some(&output))?;
    #[cfg(windows)]
    let destinations = {
        let output = if engine.settings.output.is_empty() {
            windows_audio::default_device()
        } else {
            Some(engine.settings.output.clone())
        };
        audio::cable_targets(
            mode,
            monitor,
            output.as_deref(),
            &engine.settings.send_output,
        )?
    };
    engine.next_id += 1;
    let id = engine.next_id;
    let wave = tempfile::Builder::new()
        .suffix(".wav")
        .tempfile_in(engine.work.path())
        .map_err(|e| e.to_string())?
        .into_temp_path();
    let title = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .replace(['_', '-'], " ");
    let child = audio::decode(&path, &wave, volume, engine.settings.output_rate)
        .map_err(|error| error.to_string())?;
    engine.jobs.insert(
        id,
        ClipJob {
            children: vec![child],
            path: path.to_string_lossy().into_owned(),
            mode: if mode == Playback::Preview {
                "preview"
            } else {
                "send"
            },
            status: format!("Preparing {title}…"),
        },
    );
    engine.playback_status(&app, None);
    drop(engine);
    log::info!("Preparing clip={title:?}, gain={volume}%, destinations={destinations:?}");
    std::thread::spawn(move || {
        let shared = app.state::<Shared>();
        let mut decoding = true;
        loop {
            let mut engine = shared.lock().unwrap();
            let Some(job) = engine.jobs.get_mut(&id) else {
                return;
            };
            let mut done = true;
            let mut failed = false;
            for child in &mut job.children {
                match child.try_wait() {
                    Ok(None) => done = false,
                    Ok(Some(status)) => failed |= !status.success(),
                    Err(_) => failed = true,
                }
            }
            if failed || (done && !decoding) {
                let error = failed.then_some(if decoding {
                    "Clip decoding failed"
                } else {
                    "Playback output unavailable"
                });
                engine.jobs.remove(&id);
                engine.playback_status(&app, error);
                log::info!("Playback ended: {title}, error={error:?}");
                return;
            }
            if done {
                decoding = false;
                job.children.clear();
                for device in &destinations {
                    match audio::playback(&wave, device) {
                        Ok(child) => job.children.push(child),
                        Err(error) => {
                            engine.jobs.remove(&id);
                            engine.playback_status(&app, Some(&error.to_string()));
                            return;
                        }
                    }
                }
                let action = if mode == Playback::Preview {
                    "Previewing privately"
                } else {
                    "Sending"
                };
                job.status = format!("{action} · {title}");
                engine.playback_status(&app, None);
            }
            drop(engine);
            std::thread::sleep(Duration::from_millis(30));
        }
    });
    Ok(())
}

fn show(app: &AppHandle) {
    log::debug!("Showing window");
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn toggle_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false) {
            let _ = window.hide();
        } else {
            show(app);
        }
    }
}

#[derive(serde::Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
enum UpdateResult {
    Current,
    Unsupported,
    Available {
        version: String,
        notes: Option<String>,
    },
}

#[tauri::command]
async fn check_update(
    app: tauri::AppHandle,
    pending: State<'_, PendingUpdate>,
) -> Result<UpdateResult, String> {
    use tauri_plugin_updater::UpdaterExt;
    if !cfg!(target_os = "linux") || std::env::var_os("APPIMAGE").is_none() {
        return Ok(UpdateResult::Unsupported);
    }
    let updater = app
        .updater_builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    let update = updater.check().await.map_err(|e| e.to_string())?;
    let result = match &update {
        Some(update) => UpdateResult::Available {
            version: update.version.clone(),
            notes: update.body.clone(),
        },
        None => UpdateResult::Current,
    };
    *pending.lock().unwrap() = update;
    Ok(result)
}

type PendingUpdate = Mutex<Option<tauri_plugin_updater::Update>>;

#[tauri::command]
async fn install_update(
    app: tauri::AppHandle,
    pending: State<'_, PendingUpdate>,
    version: String,
) -> Result<(), String> {
    let update = pending
        .lock()
        .unwrap()
        .take()
        .filter(|update| update.version == version)
        .ok_or("Check for updates again before installing.")?;
    log::info!("Downloading user-approved update {version}");
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| e.to_string())?;
    log::info!("Installed signed update {version}. Restarting MicMash.");
    app.request_restart();
    Ok(())
}

fn main() {
    #[cfg(windows)]
    {
        let args: Vec<_> = std::env::args_os().collect();
        if args
            .get(1)
            .is_some_and(|argument| argument == "--play-windows")
        {
            let passed = args.get(2).zip(args.get(3)).and_then(|(path, device)| {
                windows_audio::run_player(Path::new(path), device.to_str()?).ok()
            });
            std::process::exit(i32::from(passed.is_none()));
        }
    }
    if let Err(e) = diagnostics::init() {
        eprintln!("MicMash logging unavailable: {e}");
    }
    let exiting = Arc::new(AtomicBool::new(false));
    signal_hook::flag::register(signal_hook::consts::SIGTERM, Arc::clone(&exiting))
        .expect("install SIGTERM handler");
    signal_hook::flag::register(signal_hook::consts::SIGINT, Arc::clone(&exiting))
        .expect("install SIGINT handler");
    let background_exit = Arc::clone(&exiting);
    let application = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let folder = app.path().app_config_dir()?;
            fs::create_dir_all(&folder)?;
            let settings_path = folder.join("settings.json");
            let settings = fs::read(&settings_path)
                .ok()
                .and_then(|data| serde_json::from_slice(&data).ok())
                .unwrap_or_default();
            let settings: Settings = settings;
            log::info!(
                "Settings loaded: join clip={:?}, volume={}, mic passthrough={}, shortcuts={}",
                settings.join_clip,
                settings.volume,
                settings.passthrough,
                settings.shortcuts.len()
            );
            let start_hidden = settings
                .start_in_tray
                .unwrap_or_else(|| std::env::args().any(|arg| arg == "--tray"));
            #[cfg(target_os = "linux")]
            app.manage(PendingUpdate::default());
            app.manage(Mutex::new(signals::Meters::default()));
            app.manage(Mutex::new(Engine {
                preview: None,
                settings,
                settings_path,
                work: tempfile::tempdir()?,
                mixer: Mixer::default(),
                meter: meter::Meter::default(),
                #[cfg(target_os = "linux")]
                shortcut_session: None,
                share_selection: String::new(),
                share_bus: Default::default(),
                share_volume: 100,
                jobs: BTreeMap::new(),
                next_id: 0,
                route: "Starting audio…".into(),
            }));
            let open = MenuItem::with_id(app, "open", "Show MicMash", true, None::<&str>)?;
            let stop = MenuItem::with_id(app, "stop", "Stop playback", true, None::<&str>)?;
            let restart = MenuItem::with_id(app, "restart", "Restart", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &stop, &restart, &quit])?;
            let mut tray = TrayIconBuilder::with_id("soundboard")
                .menu(&menu)
                .tooltip("MicMash · click to show or hide")
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if matches!(
                        event,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }
                    ) {
                        let app = tray.app_handle().clone();
                        let handle = app.clone();
                        let _ = app.run_on_main_thread(move || toggle_window(&handle));
                    }
                })
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" => show(app),
                    "stop" => self::stop(app.clone(), app.state()),
                    "restart" => app.request_restart(),
                    "quit" => app.exit(0),
                    _ => {}
                });
            tray = tray.icon(tauri::image::Image::new(
                include_bytes!("../icons/tray.rgba"),
                32,
                32,
            ));
            let tray_available = tray.build(app).is_ok();
            if !tray_available || !start_hidden {
                show(app.handle());
            }
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                #[cfg(target_os = "linux")]
                let mut join = join_sound::Detector::default();
                loop {
                    if background_exit.load(Ordering::Acquire) {
                        handle.exit(0);
                        break;
                    }
                    let state = handle.state::<Shared>();
                    {
                        let mut engine = state.lock().unwrap();
                        let previous = engine.route.clone();
                        engine.sync_audio();
                        let mic_on = engine.preview.is_some() || engine.settings.passthrough;
                        engine.meter.sync(&handle, mic_on);
                        if !engine.share_selection.is_empty() {
                            let selection = engine.share_selection.clone();
                            let volume = engine.share_volume;
                            let _ = engine.share_bus.sync(&selection, volume);
                        }
                        if previous != engine.route {
                            log::info!("Audio route: {previous} -> {}", engine.route);
                            let _ = handle.emit("audio-route", &engine.route);
                        }
                    }
                    #[cfg(target_os = "linux")]
                    {
                        let clip = state.lock().unwrap().settings.join_clip.clone();
                        if join.poll(&clip) {
                            let (volume, monitor) = {
                                let engine = state.lock().unwrap();
                                if engine.settings.join_clip != clip {
                                    continue;
                                }
                                (engine.settings.volume, engine.settings.monitor)
                            };
                            log::info!("Discord join sound requested: {clip:?}, volume={volume}%");
                            if let Err(error) = play(
                                handle.clone(),
                                handle.state(),
                                clip,
                                Playback::Send,
                                volume,
                                monitor,
                            ) {
                                log::error!("Discord join sound failed: {error}");
                                let _ = handle.emit("playback-status", error);
                            }
                        }
                    }
                    for _ in 0..30 {
                        if background_exit.load(Ordering::Acquire) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                let hide_on_close = window
                    .app_handle()
                    .state::<Shared>()
                    .lock()
                    .unwrap()
                    .settings
                    .close_to_tray;
                if hide_on_close && window.app_handle().tray_by_id("soundboard").is_some() {
                    api.prevent_close();
                    let _ = window.hide();
                } else {
                    window.app_handle().exit(0);
                }
            }
            WindowEvent::Focused(false) => {
                let window = window.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(150));
                    if window.app_handle().tray_by_id("soundboard").is_some()
                        && window.is_minimized().unwrap_or(false)
                    {
                        let _ = window.hide();
                    }
                });
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            check_update,
            install_update,
            dependencies::check_dependencies,
            diagnostics::frontend_log,
            diagnostics::open_debug_log,
            signal_levels,
            stop_signal_levels,
            board,
            devices,
            choose_folder,
            save_settings,
            connect_shortcuts,
            save_shortcuts,
            save_clip_volume,
            rack::plugin_folder,
            rack::plugin_bundles,
            rack::scan_bundle,
            rack_editor,
            save_rack_state,
            snapshot_voice_plugins,
            rack::restore_voice_plugins,
            preview_voice,
            monitor_mic,
            audio_share_sources,
            set_audio_share,
            save_mic_profile,
            play,
            stop,
        ])
        .build(tauri::generate_context!())
        .expect("could not initialize MicMash");
    application.run(move |app, event| {
        if matches!(event, tauri::RunEvent::Exit) {
            log::info!("MicMash shutting down");
            exiting.store(true, Ordering::Release);
            stop_signal_levels(app.clone());
            if let Some(state) = app.try_state::<Shared>() {
                let mut engine = state.lock().unwrap();
                engine.stop();
                engine.meter.stop();
                if !engine.share_selection.is_empty() {
                    engine.share_bus.stop();
                }
                engine.mixer.stop();
            }
        }
    });
}

#[cfg(test)]
mod settings_tests {
    use super::*;
    #[test]
    fn old_settings_keep_the_existing_library_and_default_to_close_to_tray() {
        let settings: Settings =
            serde_json::from_str(r#"{"folder":"/music","noise":true}"#).unwrap();
        assert_eq!(settings.folder, "/music");
        assert!(settings.noise);
        assert!(settings.close_to_tray);
        assert_eq!(settings.start_in_tray, None);
        assert!(settings.mic_profiles.is_empty());
    }
    #[test]
    fn saved_profiles_round_trip_without_changing_active_settings() {
        let mut settings = Settings::default();
        let mut effects = mic::Effects::default();
        effects.gate.enabled = true;
        effects.gate.threshold = -47;
        settings.mic_profiles.insert(
            "Late stream".to_owned(),
            MicProfile {
                input: "usb_mic".into(),
                passthrough: true,
                noise: true,
                effects,
            },
        );
        let saved: Settings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert!(!saved.effects.gate.enabled);
        assert_eq!(
            saved.mic_profiles["Late stream"].effects.gate.threshold,
            -47
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires a live PipeWire session"]
fn repeated_clip_jobs_overlap_and_stop_together() {
    struct Sink(String);
    impl Drop for Sink {
        fn drop(&mut self) {
            let _ = audio::pactl(&["unload-module", self.0.trim()]);
        }
    }
    let name = format!("micmash_overlap_{}", std::process::id());
    let _sink = Sink(
        audio::pactl(&[
            "load-module",
            "module-null-sink",
            &format!("sink_name={name}"),
        ])
        .unwrap(),
    );
    let dir = tempfile::tempdir().unwrap();
    let tone = dir.path().join("clip.wav");
    assert!(std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=4"
        ])
        .arg(&tone)
        .status()
        .unwrap()
        .success());
    let mut jobs = BTreeMap::new();
    for id in 0..2 {
        let wave = dir.path().join(format!("{id}.wav"));
        assert!(audio::decode(&tone, &wave, 100, 48000)
            .unwrap()
            .wait()
            .unwrap()
            .success());
        jobs.insert(
            id,
            ClipJob {
                children: vec![audio::playback(&wave, &name).unwrap()],
                path: tone.display().to_string(),
                mode: "send",
                status: String::new(),
            },
        );
    }
    let sinks = audio::pactl(&["list", "short", "sinks"]).unwrap();
    let index = sinks
        .lines()
        .find(|line| line.split_whitespace().nth(1) == Some(&name))
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap();
    let streams = || {
        audio::pactl(&["list", "short", "sink-inputs"])
            .unwrap()
            .lines()
            .filter(|line| line.split_whitespace().nth(1) == Some(index))
            .count()
    };
    for expected in [2, 0] {
        for _ in 0..30 {
            if streams() == expected {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(streams(), expected);
        jobs.clear();
    }
}
