use crate::audio;
use serde_json::Value;
use std::time::{Duration, Instant};

// Discord reopens capture asynchronously when the virtual microphone returns.
const DEVICE_SETTLE_TIME: Duration = Duration::from_secs(20);
const ROUTE_SETTLE_TIME: Duration = Duration::from_secs(8);

#[derive(Default)]
pub struct Detector {
    selection: String,
    source: Option<u64>,
    devices: Option<Vec<(String, u64)>>,
    streams: Vec<u64>,
    failed: bool,
    idle_polls: u8,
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
            self.settling_until = self.settling_until.max(Some(now + ROUTE_SETTLE_TIME));
            self.idle_polls = 0;
        }
        let settling = self.settling_until.is_some_and(|until| now < until);
        // Discord can replace every stream ID mid-call or disappear for one
        // poll during a device switch. Only sustained silence in the capture
        // list rearms playback. Never infer a new call from IDs or elapsed time.
        let was_idle = self.idle_polls >= 2;
        let joined = !baseline && !settling && was_idle && !streams.is_empty();
        self.idle_polls = if streams.is_empty() {
            self.idle_polls.saturating_add(1).min(2)
        } else {
            0
        };
        if baseline || self.streams != streams || (!was_idle && self.idle_polls == 2) {
            log::info!(
                "Discord capture: source={source}, streams={streams:?}, previous={:?}, idle_polls={}, baseline={baseline}, settling={settling}, trigger={joined}",
                self.streams,
                self.idle_polls
            );
        }
        self.selection = selection.to_owned();
        self.source = Some(source);
        self.streams = streams;
        joined
    }

    fn observe_devices(&mut self, sources: &[Value], now: Instant) {
        // Pulse exposes outputs via monitor sources too. Compare stable identities,
        // ignoring list order, volume and running/suspended transitions.
        let mut devices: Vec<_> = sources
            .iter()
            .filter_map(|s| {
                let name = s["name"].as_str()?;
                if name == audio::MIC || name == format!("{}.monitor", audio::MIX) {
                    return None;
                }
                Some((name.to_owned(), s["index"].as_u64()?))
            })
            .collect();
        devices.sort_unstable();
        if self.devices.as_ref().is_some_and(|old| *old != devices) {
            log::info!(
                "Audio devices changed. Suppressing Discord join sounds during reconnection."
            );
            self.idle_polls = 0;
            self.settling_until = Some(now + DEVICE_SETTLE_TIME);
        }
        self.devices = Some(devices);
    }

    pub fn poll(&mut self, selection: &str) -> bool {
        if selection.is_empty() {
            if !self.selection.is_empty() {
                log::info!("Discord join sound disabled");
            }
            *self = Self::default();
            return false;
        }
        #[cfg(windows)]
        let snapshot = crate::windows_share::discord_state;
        #[cfg(not(windows))]
        let snapshot = || -> Result<_, String> {
            let sources = audio::list("sources")?;
            let source = sources
                .iter()
                .find(|entry| entry["name"] == audio::MIC)
                .and_then(|entry| entry["index"].as_u64())
                .ok_or("virtual mic unavailable")?;
            let active = audio::list("source-outputs")?
                .into_iter()
                .filter(|s| discord_capture(s, source) && s["corked"] != true)
                .filter_map(|s| s["index"].as_u64())
                .collect();
            Ok((source, active, sources))
        };
        match snapshot() {
            Ok((source, streams, sources)) => {
                self.failed = false;
                let now = Instant::now();
                self.observe_devices(&sources, now);
                self.observe(selection, source, streams, now)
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
            (6, vec![43], false),
            (12, vec![43], false),
            (15, vec![], false),
            (18, vec![], false),
            (21, vec![44], true),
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
        assert!(!detector.observe("intro", 1, vec![], start + Duration::from_secs(3)));
        assert!(detector.observe("intro", 1, vec![41], start + ROUTE_SETTLE_TIME));
    }

    #[test]
    fn stream_replacements_and_device_switches_do_not_replay_intro() {
        let start = Instant::now();
        let mut detector = Detector::default();
        for (seconds, source, streams, play) in [
            (0, 247, vec![], false),
            (3, 247, vec![], false),
            (9, 247, vec![52273], true),
            (34, 247, vec![52396], false),
            (37, 247, vec![52514], false),
            (120, 247, vec![], false),
            (123, 247, vec![53000], false),
            (126, 248, vec![], false),
            (129, 248, vec![], false),
            (132, 248, vec![54000], false),
            (150, 248, vec![], false),
            (153, 248, vec![], false),
            (156, 248, vec![55000], true),
        ] {
            assert_eq!(
                detector.observe(
                    "intro",
                    source,
                    streams,
                    start + Duration::from_secs(seconds)
                ),
                play,
                "at {seconds}s"
            );
        }
    }

    #[test]
    fn new_input_does_not_replay_intro_even_after_multiple_empty_polls() {
        let start = Instant::now();
        let mut detector = Detector::default();
        let builtin = json!({"name":"alsa_input.internal","index":12});
        let usb = json!({"name":"alsa_input.usb","index":33});
        let mut poll = |seconds, sources: &[Value], streams| {
            let now = start + Duration::from_secs(seconds);
            detector.observe_devices(sources, now);
            detector.observe("intro", 247, streams, now)
        };
        let original = std::slice::from_ref(&builtin);
        let both = [builtin.clone(), usb.clone()];
        assert!(!poll(0, original, vec![1]));
        assert!(!poll(120, &both, vec![]));
        assert!(!poll(123, &both, vec![]));
        assert!(!poll(126, &both, vec![]));
        assert!(!poll(132, &both, vec![2]));
        assert!(!poll(144, &both, vec![2]));
        assert!(!poll(147, original, vec![]));
        assert!(!poll(150, original, vec![]));
        assert!(!poll(156, original, vec![3]));
        assert!(!poll(180, original, vec![]));
        assert!(!poll(183, original, vec![]));
        assert!(poll(186, original, vec![4]));
    }

    #[test]
    fn existing_calls_stay_quiet_and_new_sessions_play_once() {
        let mut detector = Detector::default();
        let start = Instant::now();
        for (step, (streams, expected)) in [
            (vec![10], false),
            (vec![10], false),
            (vec![11], false),
            (vec![11, 12], false),
            (vec![12], false),
            (vec![], false),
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
