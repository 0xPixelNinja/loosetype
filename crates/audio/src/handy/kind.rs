//! What sort of microphone this is. The recorder library does not say, so this reads
//! the system's identifier (Mac) and the device name (Windows).

pub fn is_bluetooth(id: &str, name: &str) -> bool {
    match id.strip_prefix("coreaudio:") {
        // Bluetooth devices are identified by their hardware address.
        Some(uid) => is_address(uid.split(':').next().unwrap_or_default()),
        None => {
            let name = name.to_lowercase();
            ["hands-free", "ag audio", "bluetooth"]
                .iter()
                .any(|mark| name.contains(mark))
        }
    }
}

pub fn is_built_in(id: &str, name: &str) -> bool {
    match id.strip_prefix("coreaudio:") {
        Some(uid) => uid.starts_with("BuiltIn"),
        None => {
            // The adapter's name, which Windows does not translate.
            let name = name.to_lowercase();
            !name.contains("usb")
                && !is_bluetooth(id, &name)
                && [
                    "microphone array",
                    "realtek",
                    "smart sound",
                    "high definition audio",
                ]
                .iter()
                .any(|mark| name.contains(mark))
        }
    }
}

/// `AA-BB-CC-DD-EE-FF`.
fn is_address(text: &str) -> bool {
    text.split('-').count() == 6
        && text
            .split('-')
            .all(|part| part.len() == 2 && part.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_built_in_from_bluetooth_and_usb() {
        let cases = [
            (
                "coreaudio:BuiltInMicrophoneDevice",
                "MacBook Pro Microphone",
                false,
                true,
            ),
            ("coreaudio:AC-1F-0F-12-34-56:input", "AirPods", true, false),
            (
                "coreaudio:AppleUSBAudioEngine:1",
                "USB Microphone",
                false,
                false,
            ),
            (
                "wasapi:{1}",
                "Microphone Array (Realtek(R) Audio)",
                false,
                true,
            ),
            (
                "wasapi:{2}",
                "Headset (WH-1000 Hands-Free AG Audio)",
                true,
                false,
            ),
            (
                "wasapi:{3}",
                "Microphone (USB High Definition Audio Device)",
                false,
                false,
            ),
            ("wasapi:{4}", "Microphone (Yeti Nano)", false, false),
        ];
        for (id, name, bluetooth, built_in) in cases {
            assert_eq!(is_bluetooth(id, name), bluetooth, "{id} {name}");
            assert_eq!(is_built_in(id, name), built_in, "{id} {name}");
        }
    }
}
