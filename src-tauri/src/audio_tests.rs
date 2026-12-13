use super::*;

#[test]
fn preview_never_targets_voice_chat() {
    assert_eq!(
        targets(Playback::Preview, true, Some("headphones")).unwrap(),
        ["headphones"]
    );
    assert_eq!(
        targets(Playback::Preview, false, Some("headphones")).unwrap(),
        ["headphones"]
    );
    assert!(targets(Playback::Preview, true, Some(MIX)).is_err());
    assert!(targets(Playback::Preview, true, None).is_err());
}

#[test]
fn send_always_targets_the_mix_and_monitoring_is_optional() {
    assert_eq!(
        targets(Playback::Send, false, Some("headphones")).unwrap(),
        [MIX]
    );
    assert_eq!(
        targets(Playback::Send, true, Some("headphones")).unwrap(),
        [MIX, "headphones"]
    );
    assert_eq!(targets(Playback::Send, true, Some(MIX)).unwrap(), [MIX]);
}

#[test]
fn windows_requires_a_cable_for_send_and_keeps_preview_off_the_cable() {
    assert!(cable_targets(Playback::Send, true, Some("headphones"), "").is_err());
    assert!(cable_targets(Playback::Preview, true, Some("cable"), "cable").is_err());
    assert_eq!(
        cable_targets(Playback::Send, true, Some("headphones"), "cable").unwrap(),
        ["cable", "headphones"]
    );
    assert_eq!(
        cable_targets(Playback::Preview, true, Some("headphones"), "cable").unwrap(),
        ["headphones"]
    );
}
