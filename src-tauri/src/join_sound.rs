use crate::audio;
use serde_json::Value;

#[derive(Default)]
pub struct Detector {
    selection: String,
    source: Option<u64>,
    streams: Vec<u64>,
    failed: bool,
}

fn discord_capture(stream: &Value, source: u64) -> bool {
    if stream["source"].as_u64() != Some(source) {
        return false;
    }
    let props = &stream["properties"];
    [
        "application.process.binary",
        "application.name",
        "application.id",
    ]
    .iter()
    .filter_map(|key| props[key].as_str())
    .any(|value| {
        matches!(
            value.to_ascii_lowercase().as_str(),
            "discord"
                | "discordcanary"
                | "discordptb"
                | "vesktop"
                | "com.discordapp.discord"
                | "com.discordapp.discordcanary"
                | "dev.vencord.vesktop"
        )
    })
}

impl Detector {
    fn observe(&mut self, selection: &str, source: u64, streams: Vec<u64>) -> bool {
        let baseline = self.selection != selection || self.source != Some(source);
        let joined =
            !baseline && !streams.is_empty() && !self.streams.iter().any(|id| streams.contains(id));
        if baseline || self.streams != streams {
            log::info!(
                "Discord capture: source={source}, streams={streams:?}, previous={:?}, baseline={baseline}, trigger={joined}",
                self.streams
            );
        }
        self.selection = selection.to_owned();
        self.source = Some(source);
        self.streams = streams;
        joined
    }

    pub fn poll(&mut self, selection: &str) -> bool {
        if selection.is_empty() {
            if !self.selection.is_empty() {
                log::info!("Discord join sound disabled");
            }
            *self = Self::default();
            return false;
        }
        let snapshot = || -> Result<_, String> {
            let source = audio::list("sources")?
                .into_iter()
                .find(|entry| entry["name"] == audio::MIC)
                .and_then(|entry| entry["index"].as_u64())
                .ok_or("virtual mic unavailable")?;
            let active = audio::list("source-outputs")?
                .into_iter()
                .filter(|s| discord_capture(s, source) && s["corked"] != true)
                .filter_map(|s| s["index"].as_u64())
                .collect();
            Ok((source, active))
        };
        match snapshot() {
            Ok((source, streams)) => {
                self.failed = false;
                self.observe(selection, source, streams)
            }
            Err(error) => {
                if !self.failed {
                    log::warn!("Discord capture query failed: {error}");
                }
                self.failed = true;
                self.source = None;
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_discord_on_the_virtual_mic_counts() {
        let mut stream = json!({"source":243,"properties":{"application.process.binary":"Discord","application.name":"WEBRTC VoiceEngine"}});
        assert!(discord_capture(&stream, 243));
        assert!(!discord_capture(&stream, 244));
        stream["properties"]["application.process.binary"] = json!("firefox");
        assert!(!discord_capture(&stream, 243));
    }
    #[test]
    fn existing_calls_stay_quiet_and_new_sessions_play_once() {
        let mut detector = Detector::default();
        for (streams, expected) in [
            (vec![10], false),
            (vec![10], false),
            (vec![11], true),
            (vec![11, 12], false),
            (vec![12], false),
            (vec![], false),
            (vec![13], true),
        ] {
            assert_eq!(detector.observe("konichiwa", 243, streams), expected);
        }
        assert!(!detector.observe("different", 243, vec![13]));
        assert!(!detector.observe("different", 244, vec![14]));
    }
}
