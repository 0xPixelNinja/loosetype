//! Which key pastes in the keyboard layout in use.

/// The key in the place of V on a QWERTY keyboard (`kVK_ANSI_V` in HIToolbox's Events.h).
const QWERTY_V: u16 = 9;
/// Virtual key codes are below this.
const KEYS: u16 = 128;

/// What one layout types for a key while Cmd is held. Cmd matters: some layouts, such as
/// "Dvorak - QWERTY ⌘" and the Cyrillic ones, move or change letters while it is down.
pub(crate) trait Layout {
    fn with_command(&self, key: u16) -> Option<char>;
}

fn v_in(layout: &impl Layout) -> Option<u16> {
    std::iter::once(QWERTY_V)
        .chain(0..KEYS)
        .find(|&key| matches!(layout.with_command(key), Some('v' | 'V')))
}

/// `ascii` is the layout the system falls back on for shortcuts when the current one cannot type
/// Latin letters.
pub(crate) fn paste_key(current: Option<&impl Layout>, ascii: Option<&impl Layout>) -> u16 {
    current
        .and_then(v_in)
        .or_else(|| ascii.and_then(v_in))
        .unwrap_or(QWERTY_V)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Keys(&'static [(u16, char)]);

    impl Layout for Keys {
        fn with_command(&self, key: u16) -> Option<char> {
            self.0.iter().find(|(k, _)| *k == key).map(|(_, c)| *c)
        }
    }

    const QWERTY: Keys = Keys(&[(9, 'v'), (47, '.')]);
    const DVORAK: Keys = Keys(&[(9, 'k'), (47, 'v')]);
    const GREEK: Keys = Keys(&[(9, 'ω')]);

    #[test]
    fn the_key_that_types_v_is_used() {
        assert_eq!(paste_key(Some(&QWERTY), None::<&Keys>), 9);
        assert_eq!(paste_key(Some(&DVORAK), Some(&QWERTY)), 47);
    }

    #[test]
    fn a_layout_without_v_falls_back_on_the_latin_one() {
        assert_eq!(paste_key(Some(&GREEK), Some(&DVORAK)), 47);
        assert_eq!(paste_key(None::<&Keys>, Some(&DVORAK)), 47);
        assert_eq!(paste_key(Some(&GREEK), None::<&Keys>), 9);
    }
}
