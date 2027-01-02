//! What is sent to the other app.

pub use loosetype_contracts::paste::unify_breaks;

/// One key to type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
    /// A UTF-16 code unit.
    Unit(u16),
    LineBreak,
}

/// Characters typed before the window in front is checked again.
const CHUNK: usize = 20;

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
