//! The engine's words as one line of text.

use tinyasr::Word;

pub fn join(words: &[Word]) -> String {
    let mut text = String::new();
    for word in words {
        let unspaced =
            text.ends_with(written_without_spaces) && word.text.starts_with(written_without_spaces);
        if !text.is_empty() && !word.join && !unspaced {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
    text
}

/// Chinese characters, kana and their punctuation. Korean puts spaces between words.
fn written_without_spaces(c: char) -> bool {
    matches!(c,
        '\u{2E80}'..='\u{312F}' | '\u{3190}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}'
        | '\u{FF00}'..='\u{FF65}' | '\u{20000}'..='\u{3FFFF}')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joined(words: &[(&str, bool)]) -> String {
        let words: Vec<Word> = words
            .iter()
            .map(|&(text, join)| Word {
                text: text.to_owned(),
                start: 0.0,
                end: 0.0,
                join,
            })
            .collect();
        join(&words)
    }

    #[test]
    fn spaces_follow_the_script() {
        let spaced = [("Hello,", false), ("world.", false)];
        assert_eq!(joined(&spaced), "Hello, world.");
        let chinese = [("你", false), ("好", true), ("。", true), ("再", false)];
        assert_eq!(joined(&chinese), "你好。再");
        let mixed = [
            ("的", false),
            ("Pamela", false),
            ("Ferguson", false),
            ("教", false),
        ];
        assert_eq!(joined(&mixed), "的 Pamela Ferguson 教");
        let korean = [("안녕", false), ("세상", false)];
        assert_eq!(joined(&korean), "안녕 세상");
    }
}
