use log::{Level, LevelFilter, Log, Metadata, Record};
use std::{
    fs::{self, OpenOptions},
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Mutex, OnceLock},
};

static PATH: OnceLock<PathBuf> = OnceLock::new();
static WRITER: Mutex<()> = Mutex::new(());
const LIMIT: u64 = 2 * 1024 * 1024;
struct Logger;

fn append(path: &Path, line: &str, limit: u64) -> io::Result<()> {
    if fs::metadata(path).is_ok_and(|m| m.len() >= limit) {
        let old = path.with_extension("log.1");
        if old.exists() {
            fs::remove_file(&old)?;
        }
        fs::rename(path, old)?;
    }
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    writeln!(options.open(path)?, "{line}")
}

impl Log for Logger {
    fn enabled(&self, m: &Metadata) -> bool {
        m.level() <= Level::Warn
            || m.target().starts_with("linux_soundboard")
            || m.target() == "webview"
    }
    fn log(&self, r: &Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        let Some(path) = PATH.get() else { return };
        let _lock = WRITER.lock().unwrap_or_else(|e| e.into_inner());
        let message = r
            .args()
            .to_string()
            .chars()
            .take(4000)
            .collect::<String>()
            .replace(['\r', '\n'], " ");
        let line = format!(
            "{} {:5} [{}] {}",
            chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            r.level(),
            r.target(),
            message
        );
        if let Err(e) = append(path, &line, LIMIT) {
            eprintln!("MicMash log write: {e}");
        }
    }
    fn flush(&self) {}
}

pub fn init() -> io::Result<()> {
    let dir = dirs::state_dir()
        .or_else(dirs::data_local_dir)
        .ok_or_else(|| io::Error::other("No application state directory"))?
        .join("micmash");
    fs::create_dir_all(&dir)?;
    let _ = PATH.set(dir.join("debug.log"));
    log::set_logger(&Logger).map_err(io::Error::other)?;
    log::set_max_level(LevelFilter::Debug);
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("panic: {info}");
        previous(info);
    }));
    log::info!(
        "MicMash {} started on {} {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    Ok(())
}

pub fn spawn(command: &mut Command, name: &'static str) -> io::Result<Child> {
    let mut child = command
        .stderr(Stdio::piped())
        .spawn()
        .inspect_err(|e| log::error!("{name} launch failed: {e}"))?;
    let stderr = child.stderr.take().unwrap();
    std::thread::spawn(move || {
        for line in io::BufReader::new(stderr).lines().map_while(Result::ok) {
            log::warn!("{name}: {line}");
        }
    });
    Ok(child)
}

#[tauri::command]
pub fn frontend_log(level: String, message: String) {
    match level.as_str() {
        "error" => log::error!(target: "webview", "{message}"),
        "warn" => log::warn!(target: "webview", "{message}"),
        _ => log::debug!(target: "webview", "{message}"),
    }
}

#[tauri::command]
pub fn open_debug_log() -> Result<(), String> {
    let path = PATH.get().ok_or("Logging unavailable")?;
    #[cfg(windows)]
    let opener = "notepad.exe";
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let opener = "xdg-open";
    Command::new(opener)
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rotates_and_bounds_archives() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("debug.log");
        for s in ["first", "second", "third"] {
            append(&path, s, 4).unwrap();
        }
        assert_eq!(
            fs::read_to_string(path.with_extension("log.1")).unwrap(),
            "second\n"
        );
        assert_eq!(fs::read_to_string(path).unwrap(), "third\n");
    }
}
