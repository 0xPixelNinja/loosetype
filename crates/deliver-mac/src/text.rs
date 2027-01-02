//! The text as the user will paste it.

/// `CGEventKeyboardSetUnicodeString` keeps no more than this many UTF-16 units of one event.
const UNITS_PER_EVENT: usize = 20;

/// What one key event types.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Stroke {
    /// UTF-16 units.
    Units(Vec<u16>),
    LineBreak,
}

/// The events for `text`, which never split a character.
pub(crate) fn strokes(text: &str) -> Vec<Stroke> {
    let mut strokes = Vec::new();
    let mut units = Vec::new();
    for c in text.chars() {
        if !units.is_empty() && (c == '\n' || units.len() + c.len_utf16() > UNITS_PER_EVENT) {
            strokes.push(Stroke::Units(std::mem::take(&mut units)));
        }
        if c == '\n' {
            strokes.push(Stroke::LineBreak);
        } else {
            units.extend_from_slice(c.encode_utf16(&mut [0; 2]));
        }
    }
    if !units.is_empty() {
        strokes.push(Stroke::Units(units));
    }
    strokes
}

/// Whether a field shows what was typed. Apps change quotes, dashes, capitals and line breaks while
/// one types, so only letters and digits are compared.
pub(crate) fn is_shown(shown: &str, typed: &str) -> bool {
    let plain = |text: &str| -> String {
        let kept = text.chars().filter(|c| c.is_alphanumeric());
        kept.flat_map(char::to_lowercase).collect()
    };
    let (shown_plain, typed_plain) = (plain(shown), plain(typed));
    if typed_plain.is_empty() {
        shown.trim() == typed.trim()
    } else {
        shown_plain == typed_plain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_text_is_recognised_after_the_app_has_changed_its_marks() {
        let typed = "it's \"here\" -- now\nnext";
        assert!(is_shown("It’s “here” — now\u{2028}next", typed));
        assert!(!is_shown("It’s “here” — now", typed));
        assert!(!is_shown("", typed));
        assert!(is_shown("?! ", "?!"));
        assert!(!is_shown("", "?!"));
    }

    #[test]
    fn a_character_is_never_split_between_events() {
        let text = format!("{}🙂\nx", "a".repeat(UNITS_PER_EVENT - 1));
        let events = strokes(&text);
        assert_eq!(events.len(), 4);
        assert!(matches!(&events[0], Stroke::Units(u) if u.len() == UNITS_PER_EVENT - 1));
        assert!(matches!(&events[1], Stroke::Units(u) if u.len() == 2));
        assert_eq!(events[2], Stroke::LineBreak);
    }
}
