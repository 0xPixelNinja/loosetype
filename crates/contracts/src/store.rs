use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{
    ContextResult, Delivery, DictationId, EncodedAudio, EngineId, ErrorCode, InstalledPack,
    LanguageTag, PackId, Private, Result, Settings, Transcript,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum DictationState {
    Recorded,
    Transcribed,
    /// Typed or copied. `Dictation::delivery` says which.
    Delivered,
    /// The recording is kept and can be tried again.
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewDictation {
    pub id: DictationId,
    /// UTC milliseconds.
    pub started_at: i64,
    pub app_id: Option<Private<String>>,
    pub app_name: Option<Private<String>>,
    /// Why the recording ended early, if it did.
    pub error: Option<ErrorCode>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Dictation {
    pub id: DictationId,
    pub started_at: i64,
    pub duration_ms: u32,
    pub state: DictationState,
    pub language: Option<LanguageTag>,
    pub engine: Option<EngineId>,
    pub pack: Option<PackId>,
    /// What the engine heard.
    pub original: Option<Private<String>>,
    /// The cleaned text. `None` when it is the same as `original`.
    pub cleaned: Option<Private<String>>,
    pub app_id: Option<Private<String>>,
    pub app_name: Option<Private<String>>,
    pub delivery: Option<Delivery>,
    pub error: Option<ErrorCode>,
    pub expires_at: i64,
    pub has_audio: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct HistoryQuery {
    /// Empty for everything. Ignores case, in every script.
    pub search: Private<String>,
    /// The last id of the previous page.
    pub before: Option<DictationId>,
    pub limit: u16,
}

impl Default for HistoryQuery {
    fn default() -> Self {
        Self {
            search: Private::default(),
            before: None,
            limit: 50,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct HistoryPage {
    /// Newest first.
    pub items: Vec<Dictation>,
    pub has_more: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum EntrySource {
    User,
    Suggested,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct DictionaryEntry {
    pub id: i64,
    pub term: Private<String>,
    pub sounds_like: Option<Private<String>>,
    /// `None` for every language.
    pub language: Option<LanguageTag>,
    pub source: EntrySource,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct DictionaryDraft {
    pub term: Private<String>,
    pub sounds_like: Option<Private<String>>,
    pub language: Option<LanguageTag>,
}

const DAY_MS: i64 = 86_400_000;

/// When a dictation expires. With 0 days it is over once delivered, and otherwise after one day,
/// so that text nobody received is not lost at once.
pub fn expires_at(started_at: i64, state: DictationState, retention_days: u16) -> i64 {
    match (retention_days, state) {
        (0, DictationState::Delivered) => started_at,
        (0, _) => started_at + DAY_MS,
        (days, _) => started_at + i64::from(days) * DAY_MS,
    }
}

/// Everything kept on disk. Calls block; keep them off the window thread. Times come from the
/// caller, so a clock that jumps can be tested.
///
/// A store opens with an `AudioCodec`. A spool left by a crash becomes a `Recorded` dictation with
/// the retention from the settings, and appears in `unfinished`. A spool whose row exists is erased.
pub trait Store: Send + Sync {
    /// Adds samples to the raw copy of a running recording. The first call creates it.
    fn spool(&self, new: &NewDictation, samples: &[f32]) -> Result<()>;
    /// Erases the raw copy. Fine when there is none.
    fn drop_spool(&self, id: &DictationId) -> Result<()>;
    /// Writes the audio, then the row, and returns only when both survive a crash.
    /// Then erases the spool.
    fn save_recording(
        &self,
        new: &NewDictation,
        audio: &EncodedAudio,
        retention_days: u16,
    ) -> Result<()>;
    fn save_transcript(
        &self,
        id: &DictationId,
        transcript: &Transcript,
        cleaned: Option<&Private<String>>,
        pack: &InstalledPack,
    ) -> Result<()>;
    /// With a retention of 0 this also erases the dictation. `Delivery::Failed` counts as a failure:
    /// the state becomes `Failed` and the dictation stays.
    fn save_delivery(&self, id: &DictationId, delivery: Delivery) -> Result<()>;
    fn save_failure(&self, id: &DictationId, code: ErrorCode) -> Result<()>;
    fn save_context(&self, id: &DictationId, context: &ContextResult) -> Result<()>;

    fn dictation(&self, id: &DictationId) -> Result<Dictation>;
    fn history(&self, query: &HistoryQuery) -> Result<HistoryPage>;
    fn audio(&self, id: &DictationId) -> Result<EncodedAudio>;
    fn context(&self, id: &DictationId) -> Result<Option<ContextResult>>;
    /// Recordings that were saved but never transcribed, oldest first. Read once at start.
    fn unfinished(&self) -> Result<Vec<DictationId>>;

    /// Hides it at once. `purge` erases it after `limits::UNDO_DELETE_MS`.
    fn delete(&self, id: &DictationId, now: i64) -> Result<()>;
    fn undo_delete(&self, id: &DictationId) -> Result<()>;
    /// Erases all dictations, their audio and what was read, at once.
    fn delete_all(&self) -> Result<()>;
    /// Moves every expiry date. Nothing is erased until the next `purge`.
    fn set_retention(&self, days: u16) -> Result<()>;
    /// How many dictations a shorter retention would erase.
    fn count_expired(&self, days: u16, now: i64) -> Result<u32>;
    /// Erases expired and deleted dictations. Returns how many.
    fn purge(&self, now: i64) -> Result<u32>;

    fn dictionary(&self) -> Result<Vec<DictionaryEntry>>;
    /// Fails with `InvalidInput` for an empty or repeated term.
    fn add_word(&self, draft: &DictionaryDraft, now: i64) -> Result<DictionaryEntry>;
    fn change_word(&self, id: i64, draft: &DictionaryDraft) -> Result<DictionaryEntry>;
    /// Erases it from the disk at once.
    fn remove_word(&self, id: i64) -> Result<()>;
    /// Brings the last removed word back to its old place, for as long as the store is open.
    /// `NotFound` for any other, and `InvalidInput` when its term was added again.
    fn undo_remove_word(&self, id: i64) -> Result<()>;

    fn settings(&self) -> Result<Settings>;
    fn save_settings(&self, settings: &Settings) -> Result<()>;

    fn installed_packs(&self) -> Result<Vec<InstalledPack>>;
    fn save_installed_pack(&self, pack: &InstalledPack) -> Result<()>;
    fn remove_installed_pack(&self, id: &PackId, version: &str) -> Result<()>;
}
