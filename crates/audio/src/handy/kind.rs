//! What sort of microphone this is. The recorder library does not say, so a Mac is
//! asked through the identifier and Windows through the device's properties. The
//! name is used only where those do not answer.

#[cfg(windows)]
mod properties;

/// The Windows form factor of a plain microphone, not a headset or a line input.
const MICROPHONE: u32 = 4;

/// The jack types of a microphone array, plain and processing. A plain microphone may be
/// nothing but an empty socket, so only an array is surely part of the computer.
const ARRAYS: [&str; 2] = [
    "{dff21be5-f70f-11d0-b917-00a0c9223196}",
    "{dff21be6-f70f-11d0-b917-00a0c9223196}",
];

#[derive(Debug, PartialEq, Eq)]
pub struct Kind {
    pub bluetooth: bool,
    pub built_in: bool,
}

pub fn of(id: &str, name: &str) -> Kind {
    if let Some(uid) = id.strip_prefix("coreaudio:") {
        return Kind {
            // Bluetooth devices are identified by their hardware address.
            bluetooth: is_address(uid.split(':').next().unwrap_or_default()),
            built_in: uid.starts_with("BuiltIn"),
        };
    }
    #[cfg(windows)]
    let (bus, form, jack) = properties::read(id);
    #[cfg(not(windows))]
    let (bus, form, jack) = (None::<String>, None, None::<String>);
    on_windows(bus.as_deref(), form, jack.as_deref(), name)
}

/// `bus` is the enumerator that found the device.
fn on_windows(bus: Option<&str>, form: Option<u32>, jack: Option<&str>, name: &str) -> Kind {
    let by_name = by_name(name);
    let array = jack.map(|jack| ARRAYS.iter().any(|array| jack.eq_ignore_ascii_case(array)));
    match bus.map(str::to_uppercase).as_deref() {
        Some(bus) if bus.starts_with("BTH") => Kind {
            bluetooth: true,
            built_in: false,
        },
        Some("USB") => Kind {
            bluetooth: false,
            built_in: false,
        },
        // The computer's own sound chip. Some also carry Bluetooth audio, as a headset.
        Some("HDAUDIO" | "INTELAUDIO") if form.is_some() => Kind {
            bluetooth: form != Some(MICROPHONE) && by_name.bluetooth,
            built_in: array == Some(true),
        },
        _ => Kind {
            built_in: !by_name.bluetooth && array.unwrap_or(by_name.built_in),
            ..by_name
        },
    }
}

fn by_name(name: &str) -> Kind {
    // Windows does not translate the adapter's name.
    let name = name.to_lowercase();
    let has = |marks: &[&str]| marks.iter().any(|mark| name.contains(mark));
    let bluetooth = has(&["hands-free", "ag audio", "bluetooth"]);
    Kind {
        bluetooth,
        built_in: !bluetooth && !has(&["usb"]) && has(&["microphone array"]),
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

    const HEADSET: u32 = 5;
    const ARRAY: Option<&str> = Some("{DFF21BE5-F70F-11D0-B917-00A0C9223196}");
    const JACK: Option<&str> = Some("{DFF21BE1-F70F-11D0-B917-00A0C9223196}");

    fn kind(bluetooth: bool, built_in: bool) -> Kind {
        Kind {
            bluetooth,
            built_in,
        }
    }

    #[test]
    fn reads_a_mac_identifier() {
        let cases = [
            ("coreaudio:BuiltInMicrophoneDevice", kind(false, true)),
            ("coreaudio:AC-1F-0F-12-34-56:input", kind(true, false)),
            ("coreaudio:AppleUSBAudioEngine:1", kind(false, false)),
        ];
        for (id, expected) in cases {
            assert_eq!(of(id, "Microphone"), expected, "{id}");
        }
    }

    #[test]
    fn windows_properties_come_before_the_name() {
        let cases = [
            (
                "BTHHFENUM",
                HEADSET,
                None,
                "Headset (Buds)",
                kind(true, false),
            ),
            (
                "BTHENUM",
                HEADSET,
                None,
                "Microphone Array",
                kind(true, false),
            ),
            (
                "USB",
                MICROPHONE,
                ARRAY,
                "Microphone (Realtek)",
                kind(false, false),
            ),
            ("HDAUDIO", MICROPHONE, ARRAY, "Mikrofon", kind(false, true)),
            (
                "HDAUDIO",
                HEADSET,
                None,
                "Microphone (Realtek)",
                kind(false, false),
            ),
            (
                "INTELAUDIO",
                HEADSET,
                None,
                "Headset (Bluetooth)",
                kind(true, false),
            ),
        ];
        for (bus, form, jack, name, expected) in cases {
            assert_eq!(
                on_windows(Some(bus), Some(form), jack, name),
                expected,
                "{bus} {name}"
            );
        }
    }

    #[test]
    fn a_microphone_jack_is_not_built_in() {
        let name = "Microphone (Realtek(R) Audio)";
        for (bus, jack) in [
            (Some("HDAUDIO"), JACK),
            (Some("HDAUDIO"), None),
            (None, None),
        ] {
            let found = on_windows(bus, Some(MICROPHONE), jack, name);
            assert_eq!(found, kind(false, false), "{bus:?} {jack:?}");
        }
    }

    #[test]
    fn the_name_answers_when_windows_does_not() {
        let cases = [
            ("Microphone Array (Realtek(R) Audio)", kind(false, true)),
            ("Headset (WH-1000 Hands-Free AG Audio)", kind(true, false)),
            ("Microphone Array (USB Audio Device)", kind(false, false)),
            (
                "Microphone (High Definition Audio Device)",
                kind(false, false),
            ),
            ("Microphone (Yeti Nano)", kind(false, false)),
        ];
        for (name, expected) in cases {
            assert_eq!(on_windows(None, None, None, name), expected, "{name}");
        }
    }
}
