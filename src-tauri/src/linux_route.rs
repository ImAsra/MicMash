// Mirror only the final mix. The virtual microphone remains owned by Mixer.
use crate::audio::{self, MIC, MIX};
use serde_json::Value;
use std::process::{Child, Command};

pub fn eligible(sink: &Value) -> bool {
    let Some(name) = sink["name"].as_str() else {
        return false;
    };
    let props = &sink["properties"];
    !name.is_empty()
        && ![MIX, MIC].contains(&name)
        && !name.ends_with(".monitor")
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.:-".contains(&c))
        && props["device.id"].is_null()
        && (props["node.virtual"] == "true"
            || props["node.virtual"] == true
            || props["device.class"] == "abstract"
            || props["factory.name"] == "support.null-audio-sink")
}
pub fn validate(target: &str, headphones: &str) -> Result<(), String> {
    if target.is_empty() {
        return Ok(());
    }
    if target == headphones || audio::pactl(&["get-default-sink"])? == target {
        return Err(
            "Choose a separate virtual sink, different from headphones and the system default."
                .into(),
        );
    }
    if !audio::list("sinks")?
        .iter()
        .any(|sink| sink["name"] == target && eligible(sink))
    {
        return Err(
            "Virtual sink unavailable. Reconnect it or turn off manual routing in Settings.".into(),
        );
    }
    Ok(())
}

#[derive(Default)]
pub struct Route(Option<(String, Child)>);
impl Route {
    pub fn stop(&mut self) {
        if let Some((_, mut child)) = self.0.take() {
            audio::stop_child(&mut child)
        }
    }
    pub fn sync(&mut self, target: &str, headphones: &str) -> Result<(), String> {
        if target.is_empty() {
            self.stop();
            return Ok(());
        }
        if let Err(e) = validate(target, headphones) {
            self.stop();
            return Err(e);
        }
        if let Some((name, child)) = &mut self.0 {
            if name == target && matches!(child.try_wait(), Ok(None)) {
                return Ok(());
            }
        }
        self.stop();
        let props = "node.dont-fallback=true node.dont-reconnect=true node.dont-move=true";
        let child = crate::diagnostics::spawn(
            Command::new("pw-loopback").args([
                "-n",
                "MicMash-Mirror",
                "-c",
                "2",
                "-C",
                MIX,
                "-i",
                &format!("stream.capture.sink=true {props}"),
                "-P",
                target,
                "-o",
                props,
            ]),
            "MicMash route",
        )
        .map_err(|e| e.to_string())?;
        log::info!("Mirroring MicMash Mix to {target}");
        self.0 = Some((target.into(), child));
        Ok(())
    }
}
impl Drop for Route {
    fn drop(&mut self) {
        self.stop()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn route_only_allows_external_virtual_sinks() {
        let mut sink = json!({"name":"stream_mix","properties":{"node.virtual":"true"}});
        assert!(eligible(&sink));
        for name in [MIX, MIC, "foo.monitor", "-bad", ""] {
            sink["name"] = name.into();
            assert!(!eligible(&sink))
        }
        sink["name"] = "headphones".into();
        sink["properties"]["device.id"] = "12".into();
        assert!(!eligible(&sink));
        assert!(!eligible(&json!({"name":"alsa_output.usb"})));
    }

    #[test]
    #[ignore = "requires isolated virtual audio fixtures"]
    fn mirror_links_and_stops() {
        if std::env::var("MICMASH_ROUTE_FIXTURE").as_deref() != Ok("isolated") {
            return;
        }
        let links = || {
            String::from_utf8(Command::new("pw-link").arg("-l").output().unwrap().stdout).unwrap()
        };
        let mut route = Route::default();
        assert!(validate("headphones", "").is_err());
        assert!(validate("spare_sink", "spare_sink").is_err());
        route.sync("spare_sink", "headphones").unwrap();
        for _ in 0..30 {
            if links().contains("spare_sink:playback_FR") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let graph = links();
        for channel in ["FL", "FR"] {
            assert!(graph.contains(&format!("linux_soundboard_mix:monitor_{channel}")));
            assert!(graph.contains(&format!("spare_sink:playback_{channel}")));
        }
        assert!(!graph.contains("headphones:"));
        route.sync("", "headphones").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(!links().contains("MicMash-Mirror"));
        assert_eq!(audio::pactl(&["get-default-sink"]).unwrap(), "headphones");
    }
}
