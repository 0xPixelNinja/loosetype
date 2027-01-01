//! Spacing, punctuation and filler words.

use std::collections::HashSet;

use crate::words::{fold, is_gap, parts};

const SENTENCE_END: [char; 4] = ['.', '!', '?', '…'];

pub(crate) struct Rules<'a> {
    pub fillers: HashSet<String>,
    /// Words the dictionary knows. They are never taken for fillers.
    pub keep: &'a HashSet<String>,
    /// French puts a space before `!`, `?` and `;`.
    pub french: bool,
}

impl Rules<'_> {
    pub fn apply(&self, text: &str) -> String {
        let lines = text.split_inclusive(['\n', '\r']).map(|line| {
            let body = line.trim_end_matches(['\n', '\r']);
            self.line(body) + &line[body.len()..]
        });
        lines.collect()
    }

    fn line(&self, line: &str) -> String {
        let mut joined: Vec<String> = Vec::new();
        for word in line.split(is_gap).filter(|word| !word.is_empty()) {
            match joined.last_mut() {
                Some(previous) if self.is_loose_mark(word) && has_word(previous) => {
                    punctuate(previous, word);
                }
                _ => joined.push(word.to_owned()),
            }
        }
        let mut kept: Vec<String> = Vec::new();
        for word in joined {
            if !self.is_filler(&word, kept.last()) {
                kept.push(word);
                continue;
            }
            let (_, _, after) = parts(&word);
            // The filler carried the end of the sentence, so the word before takes it over.
            if let Some(previous) = kept.last_mut()
                && after.starts_with(SENTENCE_END)
                && has_word(previous)
                && !previous.ends_with(SENTENCE_END)
            {
                punctuate(previous, after);
            }
        }
        kept.join(" ")
    }

    /// Punctuation that stands alone, away from its word.
    fn is_loose_mark(&self, word: &str) -> bool {
        match word {
            "," | "." | "…" | "..." => true,
            "!" | "?" | ";" | "?!" | "!?" => !self.french,
            _ => false,
        }
    }

    fn is_filler(&self, word: &str, previous: Option<&String>) -> bool {
        let (before, core, after) = parts(word);
        let folded = fold(core);
        // "UM" is a name, and "5 um" is a length.
        let acronym = core.chars().count() > 1 && core.chars().all(char::is_uppercase);
        let unit = previous.is_some_and(|word| parts(word).1.ends_with(char::is_numeric));
        before.is_empty()
            && matches!(after, "" | "," | "." | "…" | "...")
            && self.fillers.contains(&folded)
            && !self.keep.contains(&folded)
            && !acronym
            && !unit
    }
}

fn has_word(word: &str) -> bool {
    !parts(word).1.is_empty()
}

fn punctuate(word: &mut String, mark: &str) {
    if mark.starts_with(SENTENCE_END) {
        word.truncate(word.trim_end_matches([',', ';']).len());
    } else if mark.starts_with([',', ';'])
        && (word.ends_with([',', ';']) || word.ends_with(SENTENCE_END))
    {
        return;
    }
    word.push_str(mark);
}
