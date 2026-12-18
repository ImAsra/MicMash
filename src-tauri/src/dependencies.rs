use serde::Serialize;

#[derive(Default, Serialize)]
pub struct Report {
    system: String,
    missing: Vec<String>,
    command: Option<String>,
}

#[cfg(target_os = "linux")]
mod linux {
    use super::Report;
    use std::{collections::BTreeSet, env, fs, os::unix::fs::PermissionsExt, path::Path};

    #[derive(Clone, Copy)]
    enum Family {
        Apt,
        Arch,
        Fedora,
    }

    struct Requirement {
        tools: &'static [&'static str],
        packages: [&'static str; 3],
    }

    const REQUIRED: &[Requirement] = &[
        Requirement {
            tools: &["LSP LV2 effects"],
            packages: ["lsp-plugins-lv2", "lsp-plugins-lv2", "lsp-plugins-lv2"],
        },
        Requirement {
            tools: &["Automatic pitch correction"],
            packages: ["x42-plugins", "x42-plugins-lv2", "x42-plugins"],
        },
        Requirement {
            tools: &["Voice pitch shifter"],
            packages: [
                "rubberband-ladspa",
                "rubberband-ladspa",
                "rubberband-ladspa",
            ],
        },
        Requirement {
            tools: &["RNNoise LADSPA"],
            packages: [
                "noise-suppression-for-voice",
                "noise-suppression-for-voice",
                "ladspa-realtime-noise-suppression-plugin",
            ],
        },
        Requirement {
            tools: &["Shortcut runtime"],
            packages: [
                "python3 python3-dbus python3-gi libxkbcommon0",
                "python python-dbus python-gobject libxkbcommon",
                "python3 python3-dbus python3-gobject libxkbcommon",
            ],
        },
        Requirement {
            tools: &["ffmpeg"],
            packages: ["ffmpeg", "ffmpeg", "ffmpeg-free"],
        },
        Requirement {
            tools: &["pipewire"],
            packages: ["pipewire", "pipewire", "pipewire"],
        },
        Requirement {
            tools: &["pipewire-pulse"],
            packages: ["pipewire-pulse", "pipewire-pulse", "pipewire-pulseaudio"],
        },
        Requirement {
            tools: &["pactl", "paplay", "parec"],
            packages: ["pulseaudio-utils", "libpulse", "pulseaudio-utils"],
        },
        Requirement {
            tools: &["pw-link", "pw-dump"],
            packages: ["pipewire-bin", "pipewire", "pipewire-utils"],
        },
        Requirement {
            tools: &["pw-record", "pw-loopback"],
            packages: ["pipewire-bin", "pipewire-audio", "pipewire-utils"],
        },
        Requirement {
            tools: &["wpctl"],
            packages: ["wireplumber"; 3],
        },
        Requirement {
            tools: &["xdg-open"],
            packages: ["xdg-utils"; 3],
        },
    ];

    fn field<'a>(release: &'a str, key: &str) -> &'a str {
        release
            .lines()
            .filter_map(|line| line.split_once('='))
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.trim().trim_matches('"').trim_matches('\''))
            .unwrap_or("")
    }
    fn family(release: &str) -> Option<Family> {
        std::iter::once(field(release, "ID"))
            .chain(field(release, "ID_LIKE").split_whitespace())
            .find_map(|id| match id {
                "debian" | "ubuntu" | "linuxmint" | "pop" => Some(Family::Apt),
                "arch" | "manjaro" | "endeavouros" => Some(Family::Arch),
                "fedora" => Some(Family::Fedora),
                _ => None,
            })
    }

    fn executable(name: &str) -> bool {
        env::var_os("PATH").is_some_and(|path| {
            env::split_paths(&path).any(|p| {
                fs::metadata(p.join(name))
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            })
        })
    }
    fn inspect(release: &str, atomic: bool, available: impl Fn(&str) -> bool) -> Report {
        let family = family(release);
        let mut packages = BTreeSet::new();
        let mut report = Report {
            system: field(release, "PRETTY_NAME").to_owned(),
            ..Default::default()
        };
        if report.system.is_empty() {
            report.system = "Linux".into();
        }
        for item in REQUIRED {
            for &tool in item.tools {
                if !available(tool) {
                    report.missing.push(tool.into());
                    if let Some(f) = family {
                        packages.insert(item.packages[f as usize]);
                    }
                }
            }
        }
        let prefix = match family {
            Some(Family::Apt) => "sudo apt install",
            Some(Family::Arch) => "sudo pacman -S --needed",
            Some(Family::Fedora) if atomic => "sudo rpm-ostree install",
            Some(Family::Fedora) => "sudo dnf install",
            None => return report,
        };
        if !packages.is_empty() {
            report.command = Some(format!(
                "{prefix} {}",
                packages.into_iter().collect::<Vec<_>>().join(" ")
            ));
        }
        report
    }

    fn plugin(variable: &str, kind: &str, file: &str) -> bool {
        let mut roots: Vec<_> = env::var_os(variable)
            .map(|p| env::split_paths(&p).collect())
            .unwrap_or_default();
        for base in [
            "/usr/lib",
            "/usr/lib64",
            "/usr/local/lib",
            "/usr/lib/x86_64-linux-gnu",
            "/usr/lib/aarch64-linux-gnu",
        ] {
            roots.push(Path::new(base).join(kind));
        }
        if let Some(home) = dirs::home_dir() {
            roots.push(home.join(format!(".{kind}")));
        }
        roots.iter().any(|root| root.join(file).is_file())
    }
    pub fn check() -> Report {
        let release = fs::read_to_string("/etc/os-release")
            .or_else(|_| fs::read_to_string("/usr/lib/os-release"))
            .unwrap_or_default();
        inspect(&release, Path::new("/run/ostree-booted").exists(), |tool| {
            match tool {
            "LSP LV2 effects" => plugin("LV2_PATH", "lv2", "lsp-plugins.lv2/manifest.ttl"),
            "Automatic pitch correction" => plugin("LV2_PATH", "lv2", "fat1.lv2/fat1.so"),
            "Voice pitch shifter" => plugin("LADSPA_PATH", "ladspa", "ladspa-rubberband.so"),
            "RNNoise LADSPA" => plugin("LADSPA_PATH", "ladspa", "librnnoise_ladspa.so"),
            "Shortcut runtime" => {
                match super::host_python().args(["-c", "import dbus, gi, ctypes; from gi.repository import GLib; ctypes.CDLL('libxkbcommon.so.0')"]).output() {
                    Ok(out) if out.status.success() => true,
                    Ok(out) => { log::warn!("Shortcut runtime probe: {}", String::from_utf8_lossy(&out.stderr)); false }
                    Err(e) => { log::warn!("Shortcut runtime probe: {e}"); false }
                }
            },
            other => executable(other)
        }
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn recommends_only_missing_packages_once() {
            for (id, expected) in [
                ("ID=linuxmint", "sudo apt install pulseaudio-utils"),
                (
                    "ID=custom\nID_LIKE=arch",
                    "sudo pacman -S --needed libpulse",
                ),
                ("ID=fedora", "sudo dnf install pulseaudio-utils"),
            ] {
                let r = inspect(id, false, |t| !["pactl", "paplay"].contains(&t));
                assert_eq!(r.command.as_deref(), Some(expected));
                assert_eq!(r.missing.len(), 2);
            }
            assert!(inspect("ID=custom", false, |_| false).command.is_none());
            assert!(inspect("ID=fedora", false, |_| true).command.is_none());
            assert_eq!(
                inspect("ID=fedora", true, |t| t != "wpctl")
                    .command
                    .as_deref(),
                Some("sudo rpm-ostree install wireplumber")
            );
        }
    }
}

#[cfg(target_os = "linux")]
pub fn host_python() -> std::process::Command {
    let mut command = std::process::Command::new("/usr/bin/python3");
    if std::env::var_os("APPDIR").is_some() {
        for name in [
            "LD_LIBRARY_PATH",
            "PYTHONHOME",
            "PYTHONPATH",
            "GI_TYPELIB_PATH",
            "GIO_MODULE_DIR",
            "GSETTINGS_SCHEMA_DIR",
        ] {
            command.env_remove(name);
        }
    }
    command
}

#[tauri::command]
pub async fn check_dependencies() -> Result<Report, String> {
    #[cfg(target_os = "linux")]
    {
        tauri::async_runtime::spawn_blocking(linux::check)
            .await
            .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(Report::default())
    }
}
