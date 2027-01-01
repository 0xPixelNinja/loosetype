//! The user's spellings, for whole words only.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use loosetype_contracts::{DictionaryEntry, LanguageTag};

use crate::words::{fold, parts, words};

const MAX_WORDS: usize = 8;
/// One replacement can complete another entry. This stops entries that feed each other.
const MAX_PASSES: usize = 4;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Word {
    before: String,
    core: String,
    after: String,
}

#[derive(Default)]
pub(crate) struct Dictionary {
    /// Correct spellings, which only need their letters put right.
    terms: HashMap<Vec<String>, Vec<(Vec<Word>, String)>>,
    /// What the engine writes instead of a term.
    sounds: HashMap<Vec<String>, Vec<(Vec<Word>, String)>>,
    pub known: HashSet<String>,
    longest: usize,
}

struct Found<'a> {
    span: Range<usize>,
    written: &'a str,
}

impl Dictionary {
    pub fn new(entries: &[DictionaryEntry], language: &LanguageTag) -> Self {
        let mut dictionary = Self::default();
        let applies = entries.iter().filter(|entry| {
            let of = entry.language.as_ref();
            of.is_none_or(|of| of.primary() == language.primary())
        });
        for entry in applies {
            let term: Vec<&str> = entry.term.expose().split_whitespace().collect();
            let written = term.join(" ");
            if !dictionary.add(false, entry.term.expose(), &written) {
                continue;
            }
            if let Some(sounds_like) = &entry.sounds_like {
                dictionary.add(true, sounds_like.expose(), &written);
            }
        }
        dictionary
    }

    fn add(&mut self, sounds: bool, spoken: &str, written: &str) -> bool {
        let wanted: Vec<Word> = spoken.split_whitespace().map(split).collect();
        if wanted.len() > MAX_WORDS || wanted.iter().all(|word| word.core.is_empty()) {
            return false;
        }
        self.longest = self.longest.max(wanted.len());
        let cores: Vec<String> = wanted.iter().map(|word| word.core.clone()).collect();
        self.known.extend(cores.iter().cloned());
        let map = if sounds {
            &mut self.sounds
        } else {
            &mut self.terms
        };
        map.entry(cores)
            .or_default()
            .push((wanted, written.to_owned()));
        true
    }

    pub fn apply(&self, text: &str) -> String {
        let mut text = text.to_owned();
        for _ in 0..MAX_PASSES {
            let next = self.pass(&text);
            if next == text {
                break;
            }
            text = next;
        }
        text
    }

    /// Whether `text` ends in a term whose own spelling ends with a full stop.
    pub fn ends_with_own_stop(&self, text: &str) -> bool {
        self.terms
            .values()
            .flatten()
            .any(|(_, term)| term.ends_with('.') && text.ends_with(term.as_str()))
    }

    /// The places in `text` that are already one of the terms.
    pub fn term_spans(&self, text: &str) -> Vec<Range<usize>> {
        let tokens: Vec<_> = words(text).collect();
        (0..tokens.len())
            .filter_map(|at| self.find(&self.terms, text, &tokens[at..], true, |_| true))
            .map(|found| found.span)
            .collect()
    }

    fn pass(&self, text: &str) -> String {
        if self.longest == 0 {
            return text.to_owned();
        }
        let tokens: Vec<_> = words(text).collect();
        let terms = self.term_spans(text);
        let mut result = String::with_capacity(text.len());
        let mut copied = 0;
        for at in 0..tokens.len() {
            if tokens[at].0.start < copied {
                continue;
            }
            let rest = &tokens[at..];
            let term = self.find(&self.terms, text, rest, true, |_| true);
            // A term is only rewritten by a longer entry that holds all of it.
            let sound = self.find(&self.sounds, text, rest, false, |span| {
                let first = terms.partition_point(|term| term.end <= span.start);
                terms[first..]
                    .iter()
                    .take_while(|term| term.start < span.end)
                    .all(|term| {
                        span.start <= term.start && term.end <= span.end && term.len() < span.len()
                    })
            });
            let found = match (term, sound) {
                (Some(term), Some(sound)) if sound.span.end > term.span.end => sound,
                (Some(term), _) => term,
                (None, Some(sound)) => sound,
                (None, None) => continue,
            };
            let (before, ..) = parts(tokens[at].1);
            let last = rest
                .iter()
                .take_while(|token| token.0.end <= found.span.end)
                .last();
            let after = last.map_or("", |token| parts(token.1).2);
            let (own_before, ..) = parts(found.written);
            let own_after = parts(found.written.rsplit(' ').next().unwrap_or_default()).2;
            let before_kept = before.strip_suffix(own_before).unwrap_or(before);
            let after_kept = after.strip_prefix(own_after).unwrap_or(after);
            result.push_str(&text[copied..found.span.start]);
            result.push_str(before_kept);
            result.push_str(found.written);
            result.push_str(after_kept);
            copied = found.span.end;
        }
        result.push_str(&text[copied..]);
        result
    }

    /// The longest entry that starts at the first token.
    fn find<'a>(
        &self,
        map: &'a HashMap<Vec<String>, Vec<(Vec<Word>, String)>>,
        text: &str,
        tokens: &[(Range<usize>, &str)],
        exact_marks: bool,
        allowed: impl Fn(&Range<usize>) -> bool,
    ) -> Option<Found<'a>> {
        let heard: Vec<Word> = tokens
            .iter()
            .take(self.longest)
            .map(|t| split(t.1))
            .collect();
        (1..=heard.len()).rev().find_map(|count| {
            let heard = &heard[..count];
            let cores: Vec<String> = heard.iter().map(|word| word.core.clone()).collect();
            let entries = map.get(&cores)?;
            let span = tokens[0].0.start..tokens[count - 1].0.end;
            let broken = text[span.clone()].contains(['\n', '\r']);
            if broken || !allowed(&span) {
                return None;
            }
            let (_, written) = entries
                .iter()
                .find(|(wanted, _)| fits(wanted, heard, exact_marks))?;
            Some(Found { span, written })
        })
    }
}

fn split(word: &str) -> Word {
    let (before, core, after) = parts(word);
    Word {
        before: before.to_owned(),
        core: fold(core),
        after: after.to_owned(),
    }
}

/// No punctuation may come between the words. A term such as `.NET` also needs its own marks.
fn fits(wanted: &[Word], heard: &[Word], exact_marks: bool) -> bool {
    let last = wanted.len() - 1;
    wanted
        .iter()
        .zip(heard)
        .enumerate()
        .all(|(at, (wanted, heard))| {
            let before = if at == 0 {
                !exact_marks || heard.before.ends_with(&wanted.before)
            } else {
                heard.before == wanted.before
            };
            let after = if at == last {
                !exact_marks || heard.after.starts_with(&wanted.after)
            } else {
                heard.after == wanted.after
            };
            before && after
        })
}
