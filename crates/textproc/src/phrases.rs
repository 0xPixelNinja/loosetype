//! Words the engine should prefer.

use std::collections::HashSet;

use loosetype_contracts::{ContextResult, DictionaryEntry, Private, limits};

use crate::words::{fold, is_plain, parts, words};

const MAX_PHRASES: usize = 100;
const MAX_NAMES: usize = 30;
const MAX_CHARS: usize = 100;
const MAX_NAME_WORDS: usize = 4;

pub(crate) fn collect(
    dictionary: &[DictionaryEntry],
    context: &ContextResult,
) -> Vec<Private<String>> {
    let terms = dictionary.iter().map(|entry| {
        let words: Vec<_> = entry.term.expose().split_whitespace().collect();
        words.join(" ")
    });
    let mut seen = HashSet::new();
    let mut unused = |phrase: &String| {
        !phrase.is_empty() && phrase.chars().count() <= MAX_CHARS && seen.insert(fold(phrase))
    };
    let mut phrases: Vec<String> = terms.filter(&mut unused).take(MAX_PHRASES).collect();
    let room = MAX_NAMES.min(MAX_PHRASES - phrases.len());
    phrases.extend(nearby(context).into_iter().filter(unused).take(room));
    phrases.into_iter().map(Private::new).collect()
}

/// Likely names, the closest to the cursor first.
fn nearby(context: &ContextResult) -> Vec<String> {
    let ContextResult::Text {
        before,
        selected,
        after,
    } = context
    else {
        return Vec::new();
    };
    let mut found = names(before.expose(), true);
    found.reverse();
    found.extend(names(selected.expose(), false));
    let after = after.expose();
    let mut following = names(after, false);
    // The reader stops at a fixed length, which can cut the last word in half.
    if after.chars().count() >= limits::CONTEXT_CHARS_EACH_SIDE
        && let Some(cut) = words(after).last()
        && following.last().is_some_and(|name| cut.1.contains(name))
    {
        following.pop();
    }
    found.extend(following);
    found
}

fn names(text: &str, starts_sentence: bool) -> Vec<String> {
    let mut found = Vec::new();
    let mut name: Vec<&str> = Vec::new();
    let mut starts = starts_sentence;
    for line in text.lines() {
        for (_, word) in words(line) {
            let (before, core, after) = parts(word);
            let core = core
                .strip_suffix("'s")
                .or_else(|| core.strip_suffix("’s"))
                .unwrap_or(core);
            let likely = is_name(core, starts);
            if !likely || !before.is_empty() || name.len() == MAX_NAME_WORDS {
                flush(&mut name, &mut found);
            }
            if likely {
                name.push(core);
            }
            if !after.is_empty() {
                flush(&mut name, &mut found);
            }
            starts = after.contains(['.', '!', '?']);
        }
        flush(&mut name, &mut found);
        starts = true;
    }
    found
}

fn flush(name: &mut Vec<&str>, found: &mut Vec<String>) {
    if !name.is_empty() {
        found.push(name.join(" "));
        name.clear();
    }
}

fn is_name(core: &str, starts_sentence: bool) -> bool {
    // "I'm" and "I'll" are not names.
    let stem = core.split(['\'', '’']).next().unwrap_or_default();
    if stem.chars().count() < 2 || !is_plain(core) {
        return false;
    }
    let capital_inside = core.chars().skip(1).any(char::is_uppercase);
    let mixed = capital_inside && core.chars().any(char::is_lowercase);
    mixed || (!starts_sentence && core.starts_with(char::is_uppercase))
}
