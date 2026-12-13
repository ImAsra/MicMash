use crate::audio;
use serde_json::Value;
use std::time::{Duration, Instant};

// Discord reopens capture asynchronously when the virtual microphone returns.
const ROUTE_SETTLE_TIME: Duration = Duration::from_secs(8);

#[derive(Default)]
pub struct Detector {
    selection: String,
    source: Option<u64>,
    streams: Vec<u64>,
    failed: bool,
    settling_until: Option<Instant>,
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
    fn observe(&mut self, selection: &str, source: u64, streams: Vec<u64>, now: Instant) -> bool {
        let baseline = self.selection != selection || self.source != Some(source);
        if baseline {
            self.settling_until = Some(now + ROUTE_SETTLE_TIME);
        } else if streams.is_empty() && !self.streams.is_empty() {
            // An observed disconnect arms the next join even during startup.
            self.settling_until = None;
        }
        let settling = self.settling_until.is_some_and(|until| now < until);
        let joined = !baseline
            && !settling
            && !streams.is_empty()
            && !self.streams.iter().any(|id| streams.contains(id));
        if baseline || self.streams != streams {
            log::info!(
                "Discord capture: source={source}, streams={streams:?}, previous={:?}, baseline={baseline}, settling={settling}, trigger={joined}",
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
                self.observe(selection, source, streams, Instant::now())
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
    fn delayed_capture_after_restart_is_quiet_then_rejoin_plays_once() {
        let start = Instant::now();
        let mut detector = Detector::default();
        for (seconds, streams, play) in [
            (0, vec![], false),
            (3, vec![41], false),
            (4, vec![42], false),
            (5, vec![], false),
            (6, vec![43], true),
            (12, vec![43], false),
        ] {
            assert_eq!(
                detector.observe("intro", 1, streams, start + Duration::from_secs(seconds)),
                play
            );
        }
    }

    #[test]
    fn first_join_after_quiet_startup_plays() {
        let start = Instant::now();
        let mut detector = Detector::default();
        assert!(!detector.observe("intro", 1, vec![], start));
        assert!(detector.observe("intro", 1, vec![41], start + ROUTE_SETTLE_TIME));
    }

    #[test]
    fn existing_calls_stay_quiet_and_new_sessions_play_once() {
        let mut detector = Detector::default();
        let start = Instant::now();
        for (step, (streams, expected)) in [
            (vec![10], false),
            (vec![10], false),
            (vec![11], true),
            (vec![11, 12], false),
            (vec![12], false),
            (vec![], false),
            (vec![13], true),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(
                detector.observe(
                    "konichiwa",
                    243,
                    streams,
                    start + ROUTE_SETTLE_TIME * step as u32
                ),
                expected
            );
        }
        assert!(!detector.observe("different", 243, vec![13], Instant::now()));
        assert!(!detector.observe("different", 244, vec![14], Instant::now()));
    }
}
