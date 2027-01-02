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

<<<<<<< HEAD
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

fn is_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// Line breaks become `\n` and trailing ones are dropped. A terminal gets one line without control
/// characters, because a line break there runs a command.
pub(crate) fn prepare(text: &str, terminal: bool) -> String {
    let mut text: String = text
        .replace("\r\n", "\n")
        .chars()
        .map(|c| if is_break(c) { '\n' } else { c })
        .filter(|&c| !c.is_control() || c == '\n' || c == '\t')
        .collect();
    let words_end = text.trim_end().len();
    if let Some(first_break) = text[words_end..].find('\n') {
        text.truncate(words_end + first_break);
    }
    if !terminal {
        return text;
    }
    let lines: Vec<_> = text.split('\n').collect();
    let last = lines.len() - 1;
    lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let line = if i > 0 { line.trim_start() } else { line };
            if i < last { line.trim_end() } else { line }
        })
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .replace('\t', " ")
}

=======
>>>>>>> 283e6c9 (refactor: share the text preparation between Windows and Mac)
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
<<<<<<< HEAD
    fn trailing_line_breaks_are_dropped_and_spaces_kept() {
        assert_eq!(prepare("one\r\ntwo\r\n\r\n", false), "one\ntwo");
        assert_eq!(prepare("one \n  \n", false), "one ");
        assert_eq!(prepare("one ", false), "one ");
        assert_eq!(prepare("one\u{2028}", false), "one");
        assert_eq!(prepare("\n\n", false), "");
    }

    #[test]
    fn nothing_can_run_a_command_in_a_terminal() {
        let hostile = "rm -rf x\r\necho\u{85}hi\u{2029}\tthere\u{3}\u{1b}[A\r";
        let line = prepare(hostile, true);
        assert_eq!(line, "rm -rf x echo hi there[A");
        assert!(!line.chars().any(char::is_control));
    }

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
=======
>>>>>>> 283e6c9 (refactor: share the text preparation between Windows and Mac)
    fn a_character_is_never_split_between_events() {
        let text = format!("{}🙂\nx", "a".repeat(UNITS_PER_EVENT - 1));
        let events = strokes(&text);
        assert_eq!(events.len(), 4);
        assert!(matches!(&events[0], Stroke::Units(u) if u.len() == UNITS_PER_EVENT - 1));
        assert!(matches!(&events[1], Stroke::Units(u) if u.len() == 2));
        assert_eq!(events[2], Stroke::LineBreak);
    }
}
