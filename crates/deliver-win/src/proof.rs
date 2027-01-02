//! Whether what stands in the field shows that the text arrived. Everything read is compared here
//! and dropped.

use crate::text::unify_breaks;

/// The text just before the caret, or before the start of a selection.
pub struct Tail {
    pub text: String,
    /// The read reached the start of the field, so this is everything before the caret.
    pub from_start: bool,
}

impl Tail {
    /// False when the field would read the same with and without the paste. That is so when all
    /// that was read repeats the text and more of the same may stand before it.
    pub fn can_tell(&self, text: &str) -> bool {
        let tail = unify_breaks(&self.text);
        self.from_start
            || !tail
                .chars()
                .rev()
                .zip(unify_breaks(text).chars().rev().cycle())
                .all(|(a, b)| a == b)
    }

    /// Whether what stands before the caret now is the old tail followed by the text.
    pub fn is_followed(&self, now: &str, text: &str) -> bool {
        unify_breaks(now).ends_with(&unify_breaks(&format!("{}{text}", self.text)))
    }
}

/// How often `text` stands in a field that only has a value.
pub fn occurrences(field: &str, text: &str) -> usize {
    if text.is_empty() {
        return 0;
    }
    unify_breaks(field).matches(text).count()
}

/// How often `text`, one line, stands on a terminal screen. Terminals wrap long lines, and pad or
/// trim the ends of rows, so white space is not compared.
pub fn occurrences_on_screen(screen: &str, text: &str) -> usize {
    let solid = |s: &str| s.split_whitespace().collect::<String>();
    occurrences(&solid(screen), &solid(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tail(text: &str, from_start: bool) -> Tail {
        Tail {
            text: text.to_owned(),
            from_start,
        }
    }

    #[test]
    fn the_old_tail_followed_by_the_text_is_proof() {
        let before = tail("end of a line.\r\n", false);
        assert!(!before.is_followed("a line.\rone\rtwo", "one\ntwo"));
        assert!(before.is_followed("end of a line.\rone\rtwo", "one\ntwo"));
        assert!(!before.is_followed("end of a line.\r\n", "one"));
    }

    #[test]
    fn the_same_sentence_twice_is_seen_the_second_time() {
        let before = tail("Dear all. I agree. ", false);
        assert!(before.can_tell("I agree. "));
        assert!(before.is_followed("Dear all. I agree. I agree. ", "I agree. "));
        assert!(!before.is_followed("Dear all. I agree. ", "I agree. "));
    }

    #[test]
    fn a_field_of_nothing_but_repeats_proves_nothing_unless_read_to_its_start() {
        assert!(!tail("no no no ", false).can_tell("no "));
        assert!(!tail("o no ", false).can_tell("no "));
        assert!(tail("no no no ", true).can_tell("no "));
        assert!(tail("", true).can_tell("no "));
        assert!(tail("oh no ", false).can_tell("no "));
    }

    #[test]
    fn a_value_and_a_screen_are_counted() {
        assert_eq!(occurrences("a\r\nb a\rb", "a\nb"), 2);
        assert_eq!(occurrences("abc", ""), 0);
        assert_eq!(
            occurrences_on_screen("> echo\r\no   \r\nne\n", "echo one "),
            1
        );
    }
}
