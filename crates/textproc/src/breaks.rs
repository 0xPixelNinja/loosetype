//! A spoken "new line" or "new paragraph". It is a command only when the engine set it off on
//! both sides, with punctuation or an end of the text. Anything else stays as words.

use std::ops::Range;

/// The usual phrases of dictation software. One file for each language.
const LISTS: &[(&str, &str)] = &[
    ("ar", include_str!("breaks/ar.txt")),
    ("de", include_str!("breaks/de.txt")),
    ("en", include_str!("breaks/en.txt")),
    ("es", include_str!("breaks/es.txt")),
    ("fr", include_str!("breaks/fr.txt")),
    ("it", include_str!("breaks/it.txt")),
    ("ja", include_str!("breaks/ja.txt")),
    ("nl", include_str!("breaks/nl.txt")),
    ("pt", include_str!("breaks/pt.txt")),
    ("ru", include_str!("breaks/ru.txt")),
    ("uk", include_str!("breaks/uk.txt")),
    ("zh", include_str!("breaks/zh.txt")),
];

/// Marks inside a sentence. They go when a break takes their place.
const PAUSES: &str = ",;:،؛、，；：";
const ENDS: &str = ".!?…。！？؟।॥۔";
/// May follow a command. A question or an exclamation is about the words, so it does not.
const AFTER: &str = ".,;:…،؛、，；：。۔।";
const CLOSERS: &str = "\"'”’»)]}」』）";

/// A stretch of text and the line breaks that follow it.
pub(crate) struct Piece<'a> {
    pub text: &'a str,
    pub breaks: usize,
}

/// `protected` is where the dictionary knows the words, in the order of the text.
pub(crate) fn split<'a>(
    text: &'a str,
    language: &str,
    protected: &[Range<usize>],
) -> Vec<Piece<'a>> {
    let phrases: Vec<(usize, &str)> = LISTS
        .iter()
        .filter(|(of, _)| *of == language)
        .flat_map(|(_, list)| list.lines())
        .filter_map(|line| line.split_once(' '))
        .map(|(kind, phrase)| (if kind == "paragraph" { 2 } else { 1 }, phrase))
        .collect();
    let mut pieces = Vec::new();
    let mut copied = 0;
    for (start, _) in text.char_indices() {
        if start < copied || !set_off_before(&text[..start]) {
            continue;
        }
        let found = phrases.iter().find_map(|(breaks, phrase)| {
            let end = start + spoken(&text[start..], phrase)?;
            let next = end + set_off_after(&text[end..])?;
            let known = protected
                .iter()
                .any(|kept| kept.start < end && start < kept.end);
            (!known).then_some((*breaks, next))
        });
        if let Some((breaks, next)) = found {
            let before = text[copied..start]
                .trim_end_matches(|c: char| c.is_whitespace() || PAUSES.contains(c));
            pieces.push(Piece {
                text: before,
                breaks,
            });
            copied = next;
        }
    }
    pieces.push(Piece {
        text: &text[copied..],
        breaks: 0,
    });
    pieces
}

/// How much of `text` is the phrase, in any case.
fn spoken(text: &str, phrase: &str) -> Option<usize> {
    let mut rest = text;
    for (at, word) in phrase.split(' ').enumerate() {
        if at > 0 {
            let spaced = rest.trim_start_matches([' ', '\t']);
            if spaced.len() == rest.len() {
                return None;
            }
            rest = spaced;
        }
        let mut heard = rest.chars();
        for wanted in word.chars() {
            if !heard.next()?.to_lowercase().eq(wanted.to_lowercase()) {
                return None;
            }
        }
        rest = heard.as_str();
    }
    Some(text.len() - rest.len())
}

fn set_off_before(text: &str) -> bool {
    let near = text.trim_end_matches([' ', '\t']);
    let spaced = near.len() < text.len();
    let open = near.trim_end_matches(|c| CLOSERS.contains(c));
    let Some(mark) = open.chars().last() else {
        // A quote mark at the very start opens a quotation about the words.
        return near.is_empty();
    };
    if matches!(mark, '\n' | '\r') {
        return open.len() == near.len();
    }
    // "file.new line" is a name, not a sentence followed by a command.
    (ENDS.contains(mark) || PAUSES.contains(mark)) && (spaced || !mark.is_ascii())
}

/// How much of `text` goes with the command, when the command is set off from what follows.
fn set_off_after(text: &str) -> Option<usize> {
    let near = text.trim_start_matches([' ', '\t']);
    let rest = near.trim_start_matches(|c| AFTER.contains(c));
    let marks = &near[..near.len() - rest.len()];
    let next = rest.chars().next();
    let ends = match marks.chars().last() {
        None => matches!(next, None | Some('\n' | '\r')),
        Some(last) => !last.is_ascii() || next.is_none_or(char::is_whitespace),
    };
    // Marks left standing alone go too, but not one that is joined to the next word.
    let mut left = rest.trim_start_matches([' ', '\t']);
    while let Some(word) = left.split([' ', '\t']).next()
        && !word.is_empty()
        && word.chars().all(|c| AFTER.contains(c))
    {
        left = left[word.len()..].trim_start_matches([' ', '\t']);
    }
    ends.then(|| text.len() - left.len())
}
