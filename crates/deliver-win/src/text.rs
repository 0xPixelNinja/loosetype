//! What is sent to the other app.

/// One key to type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
    /// A UTF-16 code unit.
    Unit(u16),
    LineBreak,
}

/// Characters typed before the window in front is checked again.
const CHUNK: usize = 20;

fn is_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

pub fn unify_breaks(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .map(|c| if is_break(c) { '\n' } else { c })
        .collect()
}

/// Line breaks become `\n` and trailing ones are dropped. A terminal gets one line without control
/// characters, because a line break there runs a command.
pub fn prepare(text: &str, terminal: bool) -> String {
    let mut text = unify_breaks(text);
    text.retain(|c| !c.is_control() || c == '\n' || c == '\t');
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

/// Zero-terminated UTF-16 with Windows line ends, as the clipboard wants it.
pub fn clipboard_units(text: &str) -> Vec<u16> {
    text.replace('\n', "\r\n")
        .encode_utf16()
        .chain([0])
        .collect()
}

/// The keys for `text`, in groups that never split a character.
pub fn strokes(text: &str) -> Vec<Vec<Stroke>> {
    let characters: Vec<_> = text.chars().collect();
    characters
        .chunks(CHUNK)
        .map(|chunk| {
            let mut strokes = Vec::new();
            for &c in chunk {
                if c == '\n' {
                    strokes.push(Stroke::LineBreak);
                } else {
                    let units = c.encode_utf16(&mut [0; 2]).to_vec();
                    strokes.extend(units.into_iter().map(Stroke::Unit));
                }
            }
            strokes
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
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
    fn the_clipboard_gets_windows_line_ends() {
        let units = clipboard_units("a\nb");
        assert_eq!(String::from_utf16_lossy(&units), "a\r\nb\0");
    }

    #[test]
    fn a_character_is_never_split_between_groups() {
        let text = format!("{}🙂\nx", "a".repeat(CHUNK - 1));
        let groups = strokes(&text);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].len(), CHUNK + 1);
        assert_eq!(groups[1][0], Stroke::LineBreak);
    }
}
