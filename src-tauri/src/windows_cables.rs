pub fn cable_label(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.contains("vb-audio")
        || name.contains("virtual audio cable")
        || ["a", "b", "c", "d"].iter().any(|letter| {
            ["-", " ", ""].iter().any(|sep| {
                ["input", "output"]
                    .iter()
                    .any(|end| name.contains(&format!("cable{sep}{letter} {end}")))
            })
        })
        || name.contains("cable input")
        || name.contains("cable output")
}

pub fn choose(selection: &str, devices: Vec<(String, String)>) -> Option<String> {
    devices
        .into_iter()
        .find(|(id, name)| {
            if selection.is_empty() {
                let name = name.to_ascii_lowercase();
                name.starts_with("cable input")
                    && !name.contains("hi-fi")
                    && !name.contains("hifi")
                    && !name.contains("cable-c")
                    && !name.contains("cable-d")
                    && !name.contains("cable-a")
                    && !name.contains("cable-b")
            } else {
                id == selection && cable_label(name)
            }
        })
        .map(|(id, _)| id)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn devices() -> Vec<(String, String)> {
        [
            ("hp", "USB Headphones"),
            ("hi", "Hi-Fi Cable Input"),
            ("a", "CABLE-A Input"),
            ("d", "CABLE-D Input"),
            ("std", "CABLE Input (VB-Audio Virtual Cable)"),
        ]
        .into_iter()
        .map(|(id, name)| (id.into(), name.into()))
        .collect()
    }
    #[test]
    fn automatic_only_uses_standard_cable() {
        assert_eq!(choose("", devices()).as_deref(), Some("std"));
        let mut other = devices();
        other.pop();
        assert_eq!(choose("", other), None);
    }
    #[test]
    fn manual_selection_never_falls_back_to_another_cable_or_headphones() {
        for id in ["a", "d", "hi", "std"] {
            assert_eq!(choose(id, devices()).as_deref(), Some(id))
        }
        for id in ["gone", "hp"] {
            assert_eq!(choose(id, devices()), None)
        }
    }
    #[test]
    fn exclude_cable_recording_ends_from_mic_picker() {
        for name in [
            "CABLE Output",
            "CABLE-A Output",
            "CABLE B Output",
            "Cable-C Output",
            "Cable-D Output",
            "Hi-Fi Cable Output",
            "Line 1 (Virtual Audio Cable)",
        ] {
            assert!(cable_label(name), "{name}")
        }
        assert!(!cable_label("Scarlett 2i2 Input 1"));
    }
}
