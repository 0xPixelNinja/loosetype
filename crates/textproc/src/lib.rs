//! Filler words, dictionary and spacing.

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
        let dictionary = Dictionary::new(&options.dictionary, &options.language);
        if options.cleanup == Cleanup::Off {
            let text = dictionary.apply(raw.expose());
            return Private::new(spaced(text, before, after));
        }
        let language = options.language.primary();
        let rules = light::Rules {
            fillers: fillers::for_language(language),
            keep: &dictionary.known,
            french: language == "fr",
        };
        let spelled = dictionary.apply(&rules.apply(raw.expose()));
        let position = cursor::position(before, after);
        let terms = dictionary.term_spans(&spelled);
        let starts = position == Position::Start;
        let mut text = capitals::apply(&spelled, &terms, starts);
        if position == Position::Middle {
            let common = common::for_language(language);
            capitals::lower_first(&mut text, &common, &terms, language != "de");
        }
        if after.is_some_and(|after| cursor::goes_on(after, position))
            && !dictionary.ends_with_own_stop(&text)
        {
            text.truncate(cursor::without_stop(&text).len());
        }
        Private::new(spaced(text, before, after))
    }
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
