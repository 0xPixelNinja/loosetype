//! Turns what an app hands over into at most so many characters, cut between whole ones.

use crate::marks::{JOINER, is_mark};

/// The end of the text, for what stands before the cursor or a cut selection.
pub(crate) fn last(units: &[u16], limit: usize) -> String {
    let chars = decode(units);
    let mut start = chars.len().saturating_sub(limit);
    if start > 0 {
        while start < chars.len() && joins(&chars, start) {
            start += 1;
        }
    }
    chars[start..].iter().collect()
}

/// The beginning of the text, for what is selected or stands after the cursor.
pub(crate) fn first(units: &[u16], limit: usize) -> String {
    let chars = decode(units);
    let mut end = chars.len().min(limit);
    if end < chars.len() {
        while end > 0 && joins(&chars, end) {
            end -= 1;
        }
    }
    chars[..end].iter().collect()
}

fn joins(chars: &[char], at: usize) -> bool {
    is_mark(chars[at]) || (at > 0 && chars[at - 1] == JOINER)
}

/// An app that counts in UTF-16 units can hand over half a pair at either end.
fn decode(mut units: &[u16]) -> Vec<char> {
    if let [0xDC00..=0xDFFF, rest @ ..] = units {
        units = rest;
    }
    if let [rest @ .., 0xD800..=0xDBFF] = units {
        units = rest;
    }
    char::decode_utf16(units.iter().copied())
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn short_text_is_kept_whole() {
        assert_eq!(last(&utf16("héllo"), 10), "héllo");
        assert_eq!(first(&utf16("héllo"), 10), "héllo");
        assert_eq!(last(&[], 10), "");
    }

    #[test]
    fn the_side_next_to_the_cursor_survives_a_cut() {
        assert_eq!(last(&utf16("abcdef"), 3), "def");
        assert_eq!(first(&utf16("abcdef"), 3), "abc");
    }

    #[test]
    fn the_limit_counts_characters_not_units() {
        assert_eq!(last(&utf16("😀😁😂"), 2), "😁😂");
        assert_eq!(first(&utf16("😀😁😂"), 2), "😀😁");
    }

    #[test]
    fn half_a_surrogate_pair_at_an_edge_is_dropped() {
        let whole = utf16("😀ab😁");
        let halved = &whole[1..whole.len() - 1];
        assert_eq!(last(halved, 10), "ab");
        assert_eq!(first(halved, 10), "ab");
    }

    #[test]
    fn a_mark_is_never_parted_from_its_letter() {
        // e and a combining acute accent, then a Hindi consonant and vowel sign.
        assert_eq!(last(&utf16("e\u{301}x"), 2), "x");
        assert_eq!(first(&utf16("xe\u{301}"), 2), "x");
        assert_eq!(last(&utf16("कीx"), 2), "x");
        assert_eq!(first(&utf16("xकी"), 2), "x");
    }

    #[test]
    fn a_joined_emoji_is_dropped_whole() {
        let family = "👩\u{200D}👧";
        assert_eq!(last(&utf16(&format!("{family}x")), 2), "x");
        assert_eq!(first(&utf16(&format!("x{family}")), 3), "x");
    }
}
