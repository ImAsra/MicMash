use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use std::{cell::RefCell, collections::BTreeMap};
use tauri::{AppHandle, Emitter};

thread_local! {
    static ACTIVE:RefCell<Option<(GlobalHotKeyManager,Vec<HotKey>)>>=const{RefCell::new(None)};
}
// The hidden window receiving WM_HOTKEY must be owned by the UI thread.
pub fn install(
    app: AppHandle,
    bindings: BTreeMap<String, serde_json::Value>,
) -> Result<(), String> {
    let handle = app.clone();
    app.run_on_main_thread(move || {
        ACTIVE.with(|active| {
            if let Some((old, keys)) = active.take() {
                let _ = old.unregister_all(&keys);
            }
            let Ok(manager) = GlobalHotKeyManager::new() else {
                let _ = handle.emit(
                    "desktop-shortcut",
                    serde_json::json!({"status":"Windows shortcut registration unavailable."}),
                );
                return;
            };
            let mut lookup = BTreeMap::new();
            let mut keys = vec![];
            let mut failed = vec![];
            for (path, binding) in bindings {
                let mut parts = vec![];
                for (key, modifier) in [
                    ("ctrl", "Ctrl"),
                    ("alt", "Alt"),
                    ("shift", "Shift"),
                    ("meta", "Super"),
                ] {
                    if binding[key] == true {
                        parts.push(modifier)
                    }
                }
                parts.push(binding["code"].as_str().unwrap_or(""));
                let name = parts.join("+");
                match name.parse::<HotKey>() {
                    Ok(key) if manager.register(key).is_ok() => {
                        lookup.insert(key.id(), path);
                        keys.push(key);
                    }
                    _ => failed.push(name),
                }
            }
            let status = if failed.is_empty() {
                format!("{} Windows shortcuts registered", keys.len())
            } else {
                format!("Unavailable system shortcuts: {}", failed.join(", "))
            };
            let _ = handle.emit("desktop-shortcut", serde_json::json!({"status":status}));
            active.replace(Some((manager, keys)));
            BINDINGS
                .get_or_init(Default::default)
                .lock()
                .unwrap()
                .clone_from(&lookup);
            static INIT: std::sync::Once = std::sync::Once::new();
            INIT.call_once(|| {
                GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
                    if event.state() == HotKeyState::Pressed {
                        let clip = BINDINGS
                            .get()
                            .and_then(|b| b.lock().ok()?.get(&event.id()).cloned());
                        if let Some(clip) = clip {
                            let _ =
                                handle.emit("desktop-shortcut", serde_json::json!({"clip":clip}));
                        }
                    }
                }))
            });
        });
    })
    .map_err(|e| e.to_string())
}
static BINDINGS: std::sync::OnceLock<std::sync::Mutex<BTreeMap<u32, String>>> =
    std::sync::OnceLock::new();
