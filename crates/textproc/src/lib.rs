//! Filler words, dictionary and spacing.

mod capitals;
mod dictionary;
mod fillers;
mod light;
mod phrases;
mod words;

use loosetype_contracts::{
    CleanOptions, Cleanup, ContextResult, DictionaryEntry, Private, TextProcessor,
};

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
        let dictionary = Dictionary::new(&options.dictionary, &options.language);
        if options.cleanup == Cleanup::Off {
            return Private::new(dictionary.apply(raw.expose()));
        }
        let language = options.language.primary();
        let rules = light::Rules {
            fillers: fillers::for_language(language),
            keep: &dictionary.known,
            french: language == "fr",
        };
        let spelled = dictionary.apply(&rules.apply(raw.expose()));
        Private::new(capitals::apply(&spelled, &dictionary.term_spans(&spelled)))
    }
}
