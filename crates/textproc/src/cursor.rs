//! Fitting the text to what stands on each side of the cursor. Whenever that is not clear,
//! nothing is changed.

use unicode_normalization::char::is_combining_mark;

use crate::capitals::ends_sentence;
use crate::words::{parts, words};

const QUOTES: &str = "\"'“”‘’«»‹›";
const OPENERS: &str = "([{¿¡„‚（「『《【";
const CLOSERS: &str = ")]}";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Position {
    Start,
    Middle,
    Unclear,
}

pub(crate) fn position(before: Option<&str>, after: Option<&str>) -> Position {
    let Some(before) = before else {
        return Position::Start;
    };
    if in_word(before, after) {
        return Position::Unclear;
    }
    let line = before.rsplit(['\n', '\r']).next().unwrap_or_default();
    let line = line.trim_end_matches(|c: char| c.is_whitespace() || "([{".contains(c));
    if opens_quote(line) {
        return Position::Unclear;
    }
    let text = line.trim_end_matches(|c| QUOTES.contains(c) || CLOSERS.contains(c));
    let Some(last) = text.chars().last() else {
        return Position::Start;
    };
    match last {
        '!' | '?' | '。' | '！' | '？' | '؟' | '।' | '॥' | '۔' | '։' | '።' => {
            Position::Start
        }
        '.' => {
            let (_, core, mark) = parts(words(text).last().map_or("", |word| word.1));
            if ends_sentence(core, mark) {
                Position::Start
            } else {
                Position::Unclear
            }
        }
        ',' | ';' | '،' | '؛' | '、' | '，' => Position::Middle,
        c if is_letter(c) => Position::Middle,
        // A list mark or a quote mark at the start of a line.
        _ if !text.chars().any(char::is_alphanumeric) && "-–—*•·>#".contains(last) => {
            Position::Start
        }
        _ => Position::Unclear,
    }
}

/// Whether the sentence that the text lands in continues behind the cursor.
pub(crate) fn goes_on(after: &str, position: Position) -> bool {
    let mut rest = after.trim_start_matches([' ', '\t']).chars();
    let Some(next) = rest.next() else {
        return false;
    };
    match next {
        ',' | ';' | ':' | '،' | '؛' | '、' | '，' => true,
        '.' | '!' | '?' | '…' => rest.next().is_none_or(char::is_whitespace),
        '。' => true,
        // Georgian letters count as lower case although no sentence starts with another form.
        c if c.is_lowercase() && !is_georgian(c) => true,
        c if c.is_alphabetic() && !c.is_uppercase() => position == Position::Middle,
        _ => false,
    }
}

/// The text without its single last full stop. Abbreviations keep theirs.
pub(crate) fn without_stop(text: &str) -> &str {
    let Some(rest) = text.strip_suffix(['.', '。', '।', '۔']) else {
        return text;
    };
    let abbreviation = text.ends_with('.') && {
        let (_, core, mark) = parts(words(text).last().map_or("", |word| word.1));
        !ends_sentence(core, mark)
    };
    if abbreviation || rest.ends_with(['.', '…', '。']) {
        text
    } else {
        rest
    }
}

pub(crate) fn needs_space_before(before: &str, text: &str, after: Option<&str>) -> bool {
    let (Some(last), Some(first)) = (before.chars().last(), text.chars().next()) else {
        return false;
    };
    if first.is_whitespace()
        || ",.;:!?…)]}%،؛؟".contains(first)
        || is_unspaced(first)
        || is_unspaced(last)
        || in_word(before, after)
        || opens_quote(before)
    {
        return false;
    }
    // "3," may be half of a number.
    let mut back = before.chars().rev().skip(1);
    if matches!(last, '.' | ',' | ':')
        && first.is_numeric()
        && back.next().is_some_and(char::is_numeric)
    {
        return false;
    }
    is_letter(last)
        || ",.;:!?…%،؛؟।॥۔".contains(last)
        || CLOSERS.contains(last)
        || QUOTES.contains(last)
}

pub(crate) fn needs_space_after(text: &str, before: Option<&str>, after: &str) -> bool {
    let mut rest = after.chars();
    let (Some(last), Some(next)) = (text.chars().last(), rest.next()) else {
        return false;
    };
    if last.is_whitespace()
        || OPENERS.contains(last)
        || is_unspaced(last)
        || is_unspaced(next)
        || before.is_some_and(|before| in_word(before, Some(after)))
    {
        return false;
    }
    let opening = next == '(' || QUOTES.contains(next) || OPENERS.contains(next);
    next.is_alphanumeric() || (opening && rest.next().is_some_and(char::is_alphanumeric))
}

/// The cursor stands inside a word.
fn in_word(before: &str, after: Option<&str>) -> bool {
    let spaced = |c: char| is_letter(c) && !is_unspaced(c);
    before.chars().last().is_some_and(spaced)
        && after
            .and_then(|after| after.chars().next())
            .is_some_and(spaced)
}

/// A quote mark opens when nothing, a space or a bracket stands before it.
fn opens_quote(text: &str) -> bool {
    let mut back = text.chars().rev();
    match back.next() {
        Some(last) if OPENERS.contains(last) => true,
        Some(last) if QUOTES.contains(last) => back
            .next()
            .is_none_or(|c| c.is_whitespace() || OPENERS.contains(c)),
        _ => false,
    }
}

fn is_letter(c: char) -> bool {
    c.is_alphanumeric() || is_combining_mark(c)
}

fn is_georgian(c: char) -> bool {
    ('\u{10D0}'..='\u{10FF}').contains(&c)
}

/// Scripts that put no space between words, and their punctuation.
fn is_unspaced(c: char) -> bool {
    matches!(c,
        '\u{0E00}'..='\u{0FFF}'
        | '\u{1000}'..='\u{109F}'
        | '\u{1780}'..='\u{17FF}'
        | '\u{3000}'..='\u{312F}'
        | '\u{31F0}'..='\u{4DBF}'
        | '\u{4E00}'..='\u{A4CF}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{FF00}'..='\u{FF9F}'
        | '\u{20000}'..='\u{3FFFF}')
}
