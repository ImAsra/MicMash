use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};
use tauri_plugin_dialog::DialogExt;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Slot {
    id: String,
    pub(crate) path: PathBuf,
    name: String,
    label: String,
    uid: i64,
    maker: String,
    pub(crate) mix: u8,
    pub(crate) bypass: bool,
    #[cfg(windows)]
    #[serde(default)]
    pub(crate) params: Vec<Value>,
}

fn prefix() -> Result<PathBuf, String> {
    let local = dirs::home_dir()
        .unwrap_or_default()
        .join(".local/opt/micmash-carla");
    [PathBuf::from("/usr"), PathBuf::from("/usr/local"), local]
        .into_iter()
        .find(|root| root.join("share/carla/carla_backend.py").is_file())
        .ok_or_else(|| "Install Carla and the PipeWire JACK provider to load plugins.".to_string())
}

#[cfg(not(target_os = "linux"))]
fn command() -> Result<Command, String> {
    Err("Plugin hosting requires Linux".into())
}

#[cfg(target_os = "linux")]
fn command() -> Result<Command, String> {
    let root = prefix()?;
    let mut cmd = crate::dependencies::host_python();
    if root.ends_with("micmash-carla") {
        let lib = root.join("lib");
        cmd.env("LD_LIBRARY_PATH", &lib);
        if let Some(site) = std::fs::read_dir(&lib)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|entry| entry.path().join("site-packages"))
            .find(|path| path.is_dir())
        {
            cmd.env("PYTHONPATH", site);
        }
    }
    cmd.args(["-u", "-c", include_str!("plugin_host.py")])
        .arg(root);
    Ok(cmd)
}

#[tauri::command]
pub async fn plugin_folder(app: tauri::AppHandle) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Choose a plugin folder or bundle")
            .blocking_pick_folder()
            .and_then(|path| path.into_path().ok())
            .map(|p| p.to_string_lossy().to_string())
    })
    .await
    .ok()
    .flatten()
}

fn bundle(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("lv2" | "vst3")
    )
}

#[tauri::command]
pub async fn plugin_bundles(folders: Vec<PathBuf>) -> Result<Vec<PathBuf>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        prefix()?;
        let mut roots = folders;
        for kind in ["lv2", "vst3"] {
            for base in [
                "/usr/lib",
                "/usr/local/lib",
                "/usr/lib64",
                "/usr/lib/x86_64-linux-gnu",
                "/usr/lib/aarch64-linux-gnu",
            ] {
                roots.push(Path::new(base).join(kind));
            }
            if let Some(home) = dirs::home_dir() {
                roots.push(home.join(format!(".{kind}")));
            }
            if let Some(paths) = std::env::var_os(format!("{}_PATH", kind.to_uppercase())) {
                roots.extend(std::env::split_paths(&paths));
            }
        }
        let mut paths = Vec::new();
        for root in roots {
            for entry in walkdir::WalkDir::new(root)
                .max_depth(5)
                .into_iter()
                .filter_entry(|e| e.depth() == 0 || !e.path().parent().is_some_and(bundle))
                .flatten()
            {
                if bundle(entry.path()) {
                    paths.push(entry.into_path());
                }
            }
        }
        paths.sort();
        paths.dedup();
        Ok(paths)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn scan_bundle(path: PathBuf) -> Result<Vec<Value>, String> {
    if !bundle(&path) || !path.is_absolute() {
        return Err("Invalid plugin bundle".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let out = command()?
            .arg("scan")
            .arg(path)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr)
                .lines()
                .last()
                .unwrap_or("Plugin scan failed")
                .into());
        }
        serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Default)]
pub struct Rack {
    child: Option<Child>,
    slots: Vec<Slot>,
    failed: bool,
}
impl Rack {
    fn send(&mut self, data: Value) -> Result<(), String> {
        let input = self
            .child
            .as_mut()
            .and_then(|c| c.stdin.as_mut())
            .ok_or("Apply or monitor this rack first.")?;
        writeln!(input, "{data}").map_err(|e| e.to_string())
    }
    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            crate::audio::stop_child(&mut child);
        }
        self.slots.clear();
        self.failed = false;
    }
    pub fn sync(&mut self, slots: &[Slot]) -> Result<(), String> {
        if slots.is_empty() {
            self.stop();
            return Ok(());
        }
        if slots.len() > 16
            || slots.iter().any(|s| {
                !bundle(&s.path)
                    || !s.path.is_absolute()
                    || s.id.len() != 36
                    || !s.id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
            })
        {
            return Err("Invalid plugin rack".into());
        }
        let same = self.slots.len() == slots.len()
            && self
                .slots
                .iter()
                .zip(slots)
                .all(|(a, b)| a.id == b.id && a.path == b.path && a.label == b.label);
        if same {
            if self.failed
                || self
                    .child
                    .as_mut()
                    .is_none_or(|c| !matches!(c.try_wait(), Ok(None)))
            {
                self.failed = true;
                return Err(
                    "Plugin host stopped. Remove the failing effect or clear the rack.".into(),
                );
            }
            if self.slots != slots {
                self.send(json!({"slots":slots}))?;
                self.slots = slots.to_vec();
            }
            return Ok(());
        }
        self.stop();
        let storage = dirs::data_local_dir()
            .ok_or("No data directory")?
            .join("micmash/plugin-states");
        self.child = Some(
            crate::diagnostics::spawn(
                command()?
                    .arg(storage)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null()),
                "plugin host",
            )
            .map_err(|e| e.to_string())?,
        );
        self.slots = slots.to_vec();
        self.send(json!(slots))
    }
    pub fn edit(&mut self, id: &str, native: bool) -> Result<(), String> {
        let index = self
            .slots
            .iter()
            .position(|s| s.id == id)
            .ok_or("Apply changes or monitor the rack first.")?;
        self.send(json!({"index":index,"native":native}))
    }
    pub fn save(&mut self) -> Result<(), String> {
        self.persist(None)
    }
    fn persist(&mut self, ids: Option<&[String]>) -> Result<(), String> {
        let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
        let reply = temp.path().join("result");
        self.send(json!({"save":true,"ids":ids,"reply":reply}))?;
        for _ in 0..250 {
            if let Ok(result) = std::fs::read_to_string(&reply) {
                return if result == "ok" { Ok(()) } else { Err(result) };
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Err("Plugin host did not confirm the save. Try again.".into())
    }
    pub fn snapshot(&mut self, slots: &[Slot], ids: &[String]) -> Result<(), String> {
        validate_copy(slots, ids)?;
        if self.slots.len() != slots.len()
            || !self.slots.iter().zip(slots).all(|(a, b)| {
                a.id == b.id && a.path == b.path && a.label == b.label && a.uid == b.uid
            })
        {
            return Err("Apply or monitor your plugin chain before saving this voice. Turn off unity bypass if enabled.".into());
        }
        self.persist(Some(ids))
    }
}
impl Drop for Rack {
    fn drop(&mut self) {
        self.stop();
    }
}

fn validate_copy(slots: &[Slot], ids: &[String]) -> Result<(), String> {
    let valid = |id: &str| id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    if slots.len() != ids.len()
        || slots.len() > 16
        || ids.iter().any(|id| !valid(id))
        || slots.iter().any(|s| !valid(&s.id))
    {
        return Err("Invalid voice plugin IDs".into());
    }
    Ok(())
}

#[tauri::command]
pub fn restore_voice_plugins(slots: Vec<Slot>, ids: Vec<String>) -> Result<(), String> {
    validate_copy(&slots, &ids)?;
    let dir = dirs::data_local_dir()
        .ok_or("No data directory")?
        .join("micmash/plugin-states");
    restore_in(&dir, &slots, &ids)
}

fn restore_in(dir: &Path, slots: &[Slot], ids: &[String]) -> Result<(), String> {
    for slot in slots {
        if !slot.path.exists() || !dir.join(format!("{}.carxs", slot.id)).is_file() {
            return Err(format!(
                "Missing plugin or saved settings for {}. Voice left unchanged.",
                slot.name
            ));
        }
    }
    for (slot, id) in slots.iter().zip(ids) {
        let mut src = std::fs::File::open(dir.join(format!("{}.carxs", slot.id)))
            .map_err(|e| e.to_string())?;
        let mut dst = std::fs::File::create_new(dir.join(format!("{id}.carxs")))
            .map_err(|e| e.to_string())?;
        std::io::copy(&mut src, &mut dst).map_err(|e| e.to_string())?;
    }
    Ok(())
}
