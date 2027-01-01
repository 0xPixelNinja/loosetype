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
}

pub trait TextProcessor: Send + Sync {
    /// Words the engine should prefer: the dictionary first, then names near the cursor.
    fn phrases(
        &self,
        dictionary: &[DictionaryEntry],
        context: &ContextResult,
    ) -> Vec<Private<String>>;
    /// Never adds words the user did not say. The same input always gives the same output.
    fn clean(&self, raw: &Private<String>, options: &CleanOptions) -> Private<String>;
}
