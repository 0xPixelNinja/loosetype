//! Splitting text into words without losing anything.

use std::ops::Range;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Punctuation that sits around a word. Signs such as `#` and `+` belong to the word.
const PUNCTUATION: &str = ",.;:!?…\"'()[]{}«»“”‘’„‹›¿¡،؛؟。、！？，：；（）「」『』-–—";

pub(crate) fn is_gap(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

/// A run of text without spaces or line breaks, and where it stands.
pub(crate) fn words(text: &str) -> impl Iterator<Item = (Range<usize>, &str)> {
    text.split(is_gap)
        .filter(|word| !word.is_empty())
        .map(move |word| {
            let start = word.as_ptr() as usize - text.as_ptr() as usize;
            (start..start + word.len(), word)
        })
}

/// The punctuation before, the word itself and the punctuation after.
pub(crate) fn parts(word: &str) -> (&str, &str, &str) {
    let punctuation = |c| PUNCTUATION.contains(c);
    let rest = word.trim_start_matches(punctuation);
    let core = rest.trim_end_matches(punctuation);
    (&word[..word.len() - rest.len()], core, &rest[core.len()..])
}

/// The form in which two spellings of one word are equal.
pub(crate) fn fold(word: &str) -> String {
    word.nfc()
        .collect::<String>()
        .to_lowercase()
        .nfc()
        .collect()
}

/// Letters, their marks, apostrophes and hyphens: nothing that looks like code or a number.
pub(crate) fn is_plain(core: &str) -> bool {
    !core.is_empty()
        && core
            .chars()
            .all(|c| c.is_alphabetic() || is_combining_mark(c) || matches!(c, '\'' | '’' | '-'))
}
