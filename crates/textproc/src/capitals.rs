//! A capital letter at the start of each sentence.

use std::collections::HashSet;
use std::ops::Range;

use crate::words::{fold, is_plain, parts, words};

/// Their full stop rarely ends a sentence.
const ABBREVIATIONS: &[&str] = &[
    "approx", "bzw", "ca", "dr", "eg", "etc", "evtl", "fig", "ggf", "ie", "inkl", "mr", "mrs",
    "ms", "nr", "prof", "sr", "sra", "st", "usw", "vol", "vs", "вул", "грн", "др", "млн", "млрд",
    "напр", "пр", "руб", "рис", "см", "стр", "тыс", "ул",
];

/// `protected` is where the dictionary decides the spelling, in the order of the text.
pub(crate) fn apply(text: &str, protected: &[Range<usize>], mut starts: bool) -> String {
    let mut result = String::with_capacity(text.len());
    let mut copied = 0;
    let mut covered = 0;
    let mut protected = protected.iter().peekable();
    for (span, word) in words(text) {
        while let Some(next) = protected.next_if(|next| next.start <= span.start) {
            covered = covered.max(next.end);
        }
        let (before, core, after) = parts(word);
        if core.is_empty() {
            continue;
        }
        let elided = before.contains(['\'', '’']);
        if starts
            && span.start >= covered
            && !elided
            && is_plain(core)
            && !core.chars().any(char::is_uppercase)
            && let Some(capital) = core.chars().next().and_then(capital)
        {
            let at = span.start + before.len();
            result.push_str(&text[copied..at]);
            result.push(capital);
            copied = at + core.chars().next().map_or(0, char::len_utf8);
        }
        starts = ends_sentence(core, after);
    }
    result.push_str(&text[copied..]);
    result
}

/// Takes the capital from the first word when it is one of the `common` words. With `titles`, a
/// capital on the next word too keeps it. German nouns have one anyway, so it says nothing there.
pub(crate) fn lower_first(
    text: &mut String,
    common: &HashSet<String>,
    protected: &[Range<usize>],
    titles: bool,
) {
    if let Some((span, lower)) = lowered(text, common, titles)
        && !protected.iter().any(|kept| kept.start == span.start)
    {
        text.replace_range(span, &lower.to_string());
    }
}

/// Where the first letter is, and its small form, when the first word may lose its capital.
fn lowered(text: &str, common: &HashSet<String>, titles: bool) -> Option<(Range<usize>, char)> {
    let mut words = words(text);
    let (span, word) = words.next()?;
    let (before, core, _) = parts(word);
    let mut letters = core.chars();
    let first = letters.next()?;
    // A capital on the next word too may be a name or a title.
    let titled = titles
        && words
            .next()
            .is_some_and(|(_, next)| parts(next).1.starts_with(char::is_uppercase));
    let mut lower = first.to_lowercase();
    let single = lower.next().filter(|_| lower.len() == 0)?;
    let fits = before.is_empty()
        && first.is_uppercase()
        && !letters.any(char::is_uppercase)
        && !titled
        && common.contains(&fold(core));
    fits.then(|| (span.start..span.start + first.len_utf8(), single))
}

fn capital(letter: char) -> Option<char> {
    // Georgian has capital forms but does not start sentences with them.
    if ('\u{10D0}'..='\u{10FF}').contains(&letter) {
        return None;
    }
    let mut upper = letter.to_uppercase();
    let capital = upper.next().filter(|_| upper.len() == 0)?;
    // Only letters that come back unchanged, so the dictionary still sees the same word.
    (capital != letter && capital.to_lowercase().eq([letter])).then_some(capital)
}

pub(crate) fn ends_sentence(core: &str, after: &str) -> bool {
    match after.trim_end_matches(['"', '\'', ')', ']', '»', '”', '’']) {
        "?" | "!" | "?!" | "!?" | "؟" => true,
        "." => {
            core.chars().count() > 1
                && !core.contains('.')
                && !ABBREVIATIONS.contains(&core.to_lowercase().as_str())
        }
        _ => false,
    }
}
