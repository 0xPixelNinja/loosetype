//! Filler words, dictionary and spacing.

mod breaks;
mod capitals;
mod common;
mod cursor;
mod dictionary;
mod fillers;
mod light;
mod phrases;
mod words;

use loosetype_contracts::{
    CleanOptions, Cleanup, ContextResult, DictionaryEntry, Private, TextProcessor,
};

use crate::cursor::Position;
use crate::dictionary::Dictionary;

#[derive(Clone, Copy, Debug, Default)]
pub struct Processor;

impl TextProcessor for Processor {
    fn phrases(
        &self,
        dictionary: &[DictionaryEntry],
        context: &ContextResult,
    ) -> Vec<Private<String>> {
        phrases::collect(dictionary, context)
    }

    fn clean(&self, raw: &Private<String>, options: &CleanOptions) -> Private<String> {
        let before = options.before.as_ref().map(|text| text.expose().as_str());
        let after = options.after.as_ref().map(|text| text.expose().as_str());
        let language = options.language.primary();
        let dictionary = Dictionary::new(&options.dictionary, &options.language);
        let light = options.cleanup == Cleanup::Light;
        let mut raw = raw.expose().clone();
        if options.single_line {
            raw = raw.replace("\r\n", " ").replace(is_line_break, " ");
        }
        let rules = light.then(|| light::Rules {
            fillers: fillers::for_language(language),
            keep: &dictionary.known,
            french: language == "fr",
        });
        // Run again after a break is cut out, which can leave a word or a mark on its own.
        let tidy = |text: &str| match &rules {
            Some(rules) => dictionary.apply(&rules.apply(text)),
            None => dictionary.apply(text),
        };
        let spelled = tidy(&raw);
        let pieces = breaks::split(&spelled, language, &dictionary.term_spans(&spelled));
        let mut text = if options.single_line {
            on_one_line(&pieces, tidy)
        } else {
            joined(&pieces, &dictionary, tidy)
        };
        let position = cursor::position(before, after);
        if light {
            let terms = dictionary.term_spans(&text);
            // Only what comes before the first break continues the user's sentence.
            let first_line = text.find('\n').unwrap_or(text.len());
            let starts = position == Position::Start;
            let mut first = capitals::apply(&text[..first_line], &terms, starts);
            if position == Position::Middle {
                let common = common::for_language(language);
                capitals::lower_first(&mut first, &common, &terms, language != "de");
            }
            text.replace_range(..first_line, &first);
            if after.is_some_and(|after| cursor::goes_on(after, position))
                && !dictionary.ends_with_own_stop(&text)
            {
                text.truncate(cursor::without_stop(&text).len());
            }
        }
        Private::new(spaced(text, before, after))
    }

    fn before_enter(
        &self,
        raw: &Private<String>,
        options: &CleanOptions,
    ) -> Option<Private<String>> {
        let raw = raw.expose();
        let dictionary = Dictionary::new(&options.dictionary, &options.language);
        let protected = dictionary.term_spans(raw);
        let language = options.language.primary();
        breaks::before_enter(raw, language, &protected).map(Private::from)
    }
}

/// The pieces with their breaks, each new line starting with a capital.
fn joined(
    pieces: &[breaks::Piece],
    dictionary: &Dictionary,
    tidy: impl Fn(&str) -> String,
) -> String {
    let mut text = String::new();
    let mut broken = false;
    for piece in pieces {
        // Untouched text needs no second round, and with cleanup off it would change nothing.
        let mut part = if pieces.len() > 1 {
            tidy(piece.text)
        } else {
            piece.text.to_owned()
        };
        if broken {
            // Only the first word: the rest is the cleanup's business.
            let end = words::words(&part)
                .find(|(_, word)| !words::parts(word).1.is_empty())
                .map_or(0, |(span, _)| span.end);
            let first = capitals::apply(&part[..end], &dictionary.term_spans(&part), true);
            part.replace_range(..end, &first);
        }
        text += &part;
        text.extend(std::iter::repeat_n('\n', piece.breaks));
        broken |= piece.breaks > 0;
    }
    text
}

/// The same for a field with one line: a space where a break would be.
fn on_one_line(pieces: &[breaks::Piece], tidy: impl Fn(&str) -> String) -> String {
    let texts = pieces.iter().map(|piece| piece.text);
    let mut text = tidy(
        &texts
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
    );
    let command = pieces.iter().any(|piece| piece.breaks > 0);
    let trails = pieces.last().is_some_and(|piece| piece.text.is_empty());
    // A command at the end, or on its own, still leaves the space it stands for.
    if command && trails && !text.ends_with(char::is_whitespace) {
        text.push(' ');
    }
    text
}

fn is_line_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// Keeps the words apart from what is on each side, whatever the cleanup.
fn spaced(mut text: String, before: Option<&str>, after: Option<&str>) -> String {
    if before.is_some_and(|before| cursor::needs_space_before(before, &text, after)) {
        text.insert(0, ' ');
    }
    if after.is_some_and(|after| cursor::needs_space_after(&text, before, after)) {
        text.push(' ');
    }
    text
}
