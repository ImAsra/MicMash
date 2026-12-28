// Third-party code runs in a separate process, never in the capture callback.
use crate::rack::Slot;
use serde_json::{Value, json};
use std::{
    io::{BufRead, Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::Duration,
};
use tauri_plugin_dialog::DialogExt;
const N: usize = 256;
fn child() -> Result<Child, String> {
    Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
        .arg("--vst3-worker")
        .creation_flags(0x08000000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())
}
fn valid(p: &Path) -> bool {
    p.is_absolute()
        && p.extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("vst3"))
        && p.exists()
}
pub fn worker() -> Result<(), Box<dyn std::error::Error>> {
    use vst3_host::{AudioBuffers, simple::load_plugin_with_settings};
    let mut input = std::io::stdin().lock();
    let mut out = std::io::stdout().lock();
    let mut line = String::new();
    input.read_line(&mut line)?;
    let (rate, slots, scan): (u32, Vec<Slot>, Option<PathBuf>) = serde_json::from_str(&line)?;
    let load = |path: &Path| load_plugin_with_settings(path, rate as f64, N);
    if let Some(path) = scan {
        if !valid(&path) {
            return Err("Select an installed .vst3 effect".into());
        }
        let plugin = load(&path)?;
        let params: Vec<_> = plugin
            .get_parameters()?
            .into_iter()
            .filter(|p| !p.is_read_only)
            .map(|p| json!({"id":p.id,"name":p.name,"value":p.value,"steps":p.step_count}))
            .collect();
        serde_json::to_writer(&mut out, &params)?;
        out.flush()?;
        return Ok(());
    }
    let mut chain = Vec::new();
    for slot in slots {
        if !valid(&slot.path) {
            return Err("Missing VST3 effect".into());
        }
        let mut plugin = load(&slot.path)?;
        plugin.start_processing()?;
        for param in slot.params {
            if let (Some(id), Some(value)) = (param["id"].as_u64(), param["value"].as_f64()) {
                plugin.set_parameter(id as u32, value.clamp(0., 1.))?;
            }
        }
        chain.push((plugin, slot.mix.min(100) as f32 / 100.));
    }
    let mut buffers = AudioBuffers::new(2, 2, N, rate as f64);
    let mut bytes = [0u8; N * 4];
    while input.read_exact(&mut bytes).is_ok() {
        for (plugin, mix) in &mut chain {
            for (i, b) in bytes.chunks_exact(4).enumerate() {
                let v = f32::from_le_bytes(b.try_into()?);
                buffers.inputs[0][i] = v;
                buffers.inputs[1][i] = v;
                buffers.outputs[0][i] = 0.;
                buffers.outputs[1][i] = 0.;
            }
            plugin.process_audio(&mut buffers)?;
            for (i, b) in bytes.chunks_exact_mut(4).enumerate() {
                let wet = (buffers.outputs[0][i] + buffers.outputs[1][i]) * 0.5;
                let x = buffers.inputs[0][i] * (1. - *mix) + wet * *mix;
                b.copy_from_slice(&if x.is_finite() { x } else { 0. }.to_le_bytes());
            }
        }
        out.write_all(&bytes)?;
        out.flush()?;
    }
    Ok(())
}

pub fn pick(app: tauri::AppHandle, bundle: bool) -> Result<Option<Value>, String> {
    let picker = app
        .dialog()
        .file()
        .set_title("Choose a trusted x64 VST3 effect");
    let choice = if bundle {
        picker.blocking_pick_folder()
    } else {
        picker
            .add_filter("Windows VST3", &["vst3"])
            .blocking_pick_file()
    };
    let Some(file) = choice else { return Ok(None) };
    let path = file.into_path().map_err(|e| e.to_string())?;
    if !valid(&path) {
        return Err("Choose a .vst3 file or a folder ending in .vst3".into());
    }
    let mut process = child()?;
    writeln!(
        process.stdin.take().unwrap(),
        "{}",
        json!([48000, [], path])
    )
    .map_err(|e| e.to_string())?;
    let pipe = process.stdout.take().unwrap();
    let reader =
        thread::spawn(move || serde_json::from_reader::<_, Vec<Value>>(pipe.take(8 * 1024 * 1024)));
    for _ in 0..600 {
        if let Ok(Some(status)) = process.try_wait() {
            if !status.success() {
                return Err(
                    "Cannot load this VST3. Check that it is an installed Windows x64 effect."
                        .into(),
                );
            }
            let params = reader
                .join()
                .map_err(|_| "Plugin scan failed")?
                .map_err(|e| e.to_string())?;
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            return Ok(Some(
                json!({"path":path,"name":name,"label":name,"uid":0,"maker":"","params":params,"mix":100,"bypass":false}),
            ));
        }
        thread::sleep(Duration::from_millis(50));
    }
    let _ = process.kill();
    let _ = process.wait();
    Err("Plugin scan timed out".into())
}

pub struct Rack {
    tx: rtrb::Producer<[f32; N]>,
    rx: rtrb::Consumer<[f32; N]>,
    input: [f32; N],
    output: [f32; N],
    pos: usize,
    child: Child,
}
impl Rack {
    pub fn new(slots: &[Slot], rate: u32) -> Option<Self> {
        let slots: Vec<_> = slots.iter().filter(|s| !s.bypass && s.mix > 0).collect();
        if slots.is_empty() {
            return None;
        }
        let mut child = child().map_err(|e| log::error!("VST3 worker: {e}")).ok()?;
        let mut writer = child.stdin.take()?;
        let mut reader = child.stdout.take()?;
        let config = json!([rate, slots, null]);
        let (tx, mut incoming) = rtrb::RingBuffer::<[f32; N]>::new(4);
        let (mut outgoing, rx) = rtrb::RingBuffer::new(4);
        thread::spawn(move || {
            if writeln!(writer, "{config}").is_err() {
                return;
            }
            let mut bytes = [0u8; 4 * N];
            while !incoming.is_abandoned() {
                let Ok(mut block) = incoming.pop() else {
                    thread::sleep(Duration::from_millis(1));
                    continue;
                };
                for (b, x) in bytes.chunks_exact_mut(4).zip(block) {
                    b.copy_from_slice(&x.to_le_bytes())
                }
                if writer
                    .write_all(&bytes)
                    .and_then(|_| reader.read_exact(&mut bytes))
                    .is_err()
                {
                    if !incoming.is_abandoned() {
                        log::error!("VST3 worker stopped. Bypass the rack to restore dry audio.");
                    }
                    break;
                }
                for (b, x) in bytes.chunks_exact(4).zip(&mut block) {
                    *x = f32::from_le_bytes(b.try_into().unwrap())
                }
                let _ = outgoing.push(block);
            }
        });
        Some(Self {
            tx,
            rx,
            input: [0.; N],
            output: [0.; N],
            pos: 0,
            child,
        })
    }
    pub fn tick(&mut self, x: f32) -> f32 {
        let y = self.output[self.pos];
        self.input[self.pos] = x;
        self.pos += 1;
        if self.pos == N {
            self.pos = 0;
            let _ = self.tx.push(self.input);
            self.output = self.rx.pop().unwrap_or([0.; N]);
        }
        if y.is_finite() { y.clamp(-8., 8.) } else { 0. }
    }
}
impl Drop for Rack {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
