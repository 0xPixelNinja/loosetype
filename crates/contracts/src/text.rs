use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{ContextResult, DictionaryEntry, LanguageTag, Private};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Cleanup {
    /// Dictionary spellings only.
    Off,
    /// Also drops filler words and fixes spacing and punctuation.
    #[default]
    Light,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CleanOptions {
    pub language: LanguageTag,
    pub cleanup: Cleanup,
    pub dictionary: Vec<DictionaryEntry>,
    /// The user's text on each side of the cursor. `None` when it was not read. It decides
    /// spaces, capitals and the last full stop, and is never changed itself.
    pub before: Option<Private<String>>,
    pub after: Option<Private<String>>,
    /// From `Target::is_single_line`. The result has no line breaks.
    pub single_line: bool,
}

pub trait TextProcessor: Send + Sync {
    /// Words the engine should prefer: the dictionary first, then names near the cursor.
    fn phrases(
        &self,
        dictionary: &[DictionaryEntry],
        context: &ContextResult,
    ) -> Vec<Private<String>>;
    /// A spoken "new line" or "new paragraph" makes a break, or a space when `single_line` is true.
    /// Never adds words the user did not say. The same input always gives the same output.
    fn clean(&self, raw: &Private<String>, options: &CleanOptions) -> Private<String>;
    /// `raw` without the spoken "press enter" that ends it, or `None` when it does not end with one.
    /// The words count only when they are set off from what comes before.
    fn before_enter(
        &self,
        raw: &Private<String>,
        options: &CleanOptions,
    ) -> Option<Private<String>>;
}
