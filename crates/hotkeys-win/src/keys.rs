//! W3C key names as Windows keys, and the modifier bits.

use loosetype_contracts::{Modifier, Shortcut};

/// Left and right Shift, Ctrl, Alt and Windows key. Bit `n` of a modifier set is entry `n`.
pub(crate) const MODIFIER_KEYS: [u16; 8] = [0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0x5B, 0x5C];

pub(crate) const ALL_MODIFIERS: [Modifier; 4] = [
    Modifier::Ctrl,
    Modifier::Alt,
    Modifier::Shift,
    Modifier::Meta,
];

/// Both sides of one modifier.
pub(crate) fn sides(modifier: Modifier) -> u8 {
    match modifier {
        Modifier::Shift => 0b0000_0011,
        Modifier::Ctrl => 0b0000_1100,
        Modifier::Alt => 0b0011_0000,
        Modifier::Meta => 0b1100_0000,
    }
}

pub(crate) fn modifier_bit(vk: u16) -> u8 {
    MODIFIER_KEYS
        .iter()
        .position(|k| *k == vk)
        .map_or(0, |n| 1 << n)
}

/// Keys that are only watched. Registering them would take them from every app: a modifier
/// alone cannot be registered at all, and `Escape` has to keep working everywhere.
pub(crate) fn listen_only(shortcut: &Shortcut) -> bool {
    shortcut.needs_listener()
        || (shortcut.key == "Escape" && shortcut.modifiers.is_empty())
        || matches!(lookup(&shortcut.key), Some(Code::Key(vk)) if is_mouse(vk))
}

/// The middle, back and forward buttons.
pub(crate) fn is_mouse(vk: u16) -> bool {
    (0x04..=0x06).contains(&vk)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Code {
    Key(u16),
    /// A place on the keyboard. Which key sits there depends on the layout.
    Scan(u16),
}

pub(crate) fn lookup(name: &str) -> Option<Code> {
    const LETTERS: [u16; 26] = [
        0x1E, 0x30, 0x2E, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18,
        0x19, 0x10, 0x13, 0x1F, 0x14, 0x16, 0x2F, 0x11, 0x2D, 0x15, 0x2C,
    ];
    if let Some(letter) = name.strip_prefix("Key") {
        return match letter.as_bytes() {
            [c @ b'A'..=b'Z'] => Some(Code::Scan(LETTERS[usize::from(c - b'A')])),
            _ => None,
        };
    }
    if let Some(digit) = name.strip_prefix("Digit") {
        return match digit.as_bytes() {
            [c @ b'0'..=b'9'] => Some(Code::Key(u16::from(*c))),
            _ => None,
        };
    }
    if let Some(digit) = name.strip_prefix("Numpad")
        && let [c @ b'0'..=b'9'] = digit.as_bytes()
    {
        return Some(Code::Key(0x60 + u16::from(c - b'0')));
    }
    if let Some(number) = name.strip_prefix('F').and_then(|n| n.parse::<u16>().ok()) {
        return (1..=24).contains(&number).then(|| Code::Key(0x6F + number));
    }
    let scan = match name {
        "Minus" => 0x0C,
        "Equal" => 0x0D,
        "BracketLeft" => 0x1A,
        "BracketRight" => 0x1B,
        "Semicolon" => 0x27,
        "Quote" => 0x28,
        "Backquote" => 0x29,
        "Backslash" => 0x2B,
        "Comma" => 0x33,
        "Period" => 0x34,
        "Slash" => 0x35,
        "IntlBackslash" => 0x56,
        _ => 0,
    };
    if scan != 0 {
        return Some(Code::Scan(scan));
    }
    let key = match name {
        "MouseMiddle" => 0x04,
        "MouseBack" => 0x05,
        "MouseForward" => 0x06,
        "Backspace" => 0x08,
        "Tab" => 0x09,
        "Enter" => 0x0D,
        "Escape" => 0x1B,
        "Space" => 0x20,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        "End" => 0x23,
        "Home" => 0x24,
        "ArrowLeft" => 0x25,
        "ArrowUp" => 0x26,
        "ArrowRight" => 0x27,
        "ArrowDown" => 0x28,
        "Insert" => 0x2D,
        "Delete" => 0x2E,
        "MetaLeft" => 0x5B,
        "MetaRight" => 0x5C,
        "ContextMenu" => 0x5D,
        "NumpadMultiply" => 0x6A,
        "NumpadAdd" => 0x6B,
        "NumpadSubtract" => 0x6D,
        "NumpadDecimal" => 0x6E,
        "NumpadDivide" => 0x6F,
        "NumLock" => 0x90,
        "ScrollLock" => 0x91,
        "ShiftLeft" => 0xA0,
        "ShiftRight" => 0xA1,
        "ControlLeft" => 0xA2,
        "ControlRight" => 0xA3,
        "AltLeft" => 0xA4,
        "AltRight" => 0xA5,
        _ => return None,
    };
    Some(Code::Key(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_map_to_windows_keys() {
        assert_eq!(lookup("ControlRight"), Some(Code::Key(0xA3)));
        assert_eq!(lookup("F1"), Some(Code::Key(0x70)));
        assert_eq!(lookup("F24"), Some(Code::Key(0x87)));
        assert_eq!(lookup("Numpad9"), Some(Code::Key(0x69)));
        assert_eq!(lookup("NumpadAdd"), Some(Code::Key(0x6B)));
        assert_eq!(lookup("KeyA"), Some(Code::Scan(0x1E)));
        assert_eq!(lookup("KeyZ"), Some(Code::Scan(0x2C)));
        assert_eq!(lookup("Slash"), Some(Code::Scan(0x35)));
    }

    #[test]
    fn mouse_buttons_are_watched_and_never_registered() {
        for (name, vk) in [("MouseMiddle", 4), ("MouseBack", 5), ("MouseForward", 6)] {
            assert_eq!(lookup(name), Some(Code::Key(vk)));
            assert!(listen_only(&Shortcut::new([Modifier::Ctrl], name)));
            assert!(!Shortcut::new([], name).is_modifiers_only());
        }
        assert_eq!(lookup("MouseLeft"), None);
        assert_eq!(lookup("MouseRight"), None);
    }

    #[test]
    fn two_modifiers_are_watched_and_never_registered() {
        let pair = Shortcut::new([Modifier::Ctrl, Modifier::Meta], "");
        assert!(listen_only(&pair));
        assert_eq!(lookup(&pair.key), None);
    }

    #[test]
    fn the_copilot_key_is_a_registered_shortcut() {
        let copilot = Shortcut::new([Modifier::Shift, Modifier::Meta], "F23");
        assert_eq!(lookup(&copilot.key), Some(Code::Key(0x86)));
        assert!(!listen_only(&copilot));
    }

    #[test]
    fn unsupported_names_have_no_key() {
        for name in [
            "Fn",
            "CapsLock",
            "PrintScreen",
            "Pause",
            "NumpadEnter",
            "F25",
            "F0",
            "Key1",
            "",
        ] {
            assert_eq!(lookup(name), None, "{name}");
        }
    }

    #[test]
    fn modifiers_and_bare_escape_are_not_registered() {
        assert!(listen_only(&Shortcut::new([], "ControlRight")));
        assert!(listen_only(&Shortcut::new([], "Escape")));
        assert!(!listen_only(&Shortcut::new([Modifier::Ctrl], "Escape")));
        assert!(!listen_only(&Shortcut::new([], "F9")));
    }
}
