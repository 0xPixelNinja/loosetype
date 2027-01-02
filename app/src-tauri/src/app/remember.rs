//! The store, and with it the newest text of this run: it can be copied even when nothing is kept.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use loosetype_contracts::*;

use super::cleaning::Cleaner;

#[derive(Clone)]
pub struct Last {
    pub id: DictationId,
    pub original: Private<String>,
    pub text: Private<String>,
    started_at: i64,
}

pub struct RememberingStore {
    store: Arc<dyn Store>,
    cleaner: Cleaner,
    newest: Mutex<Newest>,
}

#[derive(Default)]
struct Newest {
    last: Option<Last>,
    /// Deleted in this run. Their words are not kept again, also if the engine was still at
    /// work on one.
    deleted: HashSet<DictationId>,
}

impl RememberingStore {
    pub fn new(store: Arc<dyn Store>, cleaner: Cleaner) -> Self {
        Self {
            store,
            cleaner,
            newest: Mutex::default(),
        }
    }

    pub fn last(&self) -> Option<Last> {
        self.newest().last.clone()
    }

    fn newest(&self) -> MutexGuard<'_, Newest> {
        self.newest.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

macro_rules! pass_on {
    ($($name:ident($($arg:ident: $type:ty),*) -> $output:ty;)+) => {
        $(fn $name(&self, $($arg: $type),*) -> Result<$output> {
            self.store.$name($($arg),*)
        })+
    };
}

impl Store for RememberingStore {
    fn save_transcript(
        &self,
        id: &DictationId,
        transcript: &Transcript,
        cleaned: Option<&Private<String>>,
        pack: &InstalledPack,
    ) -> Result<()> {
        let text = cleaned.unwrap_or(&transcript.text);
        // A deleted dictation is not found, and its words are not kept.
        if !text.expose().trim().is_empty()
            && let Ok(spoken) = self.store.dictation(id)
        {
            let mut newest = self.newest();
            // One left by the last run must not pass for newer than what was said since.
            let is_old = spoken.state == DictationState::Recorded
                && newest
                    .last
                    .as_ref()
                    .is_some_and(|last| last.started_at > spoken.started_at);
            if !newest.deleted.contains(id) && !is_old {
                newest.last = Some(Last {
                    id: id.clone(),
                    original: transcript.text.clone(),
                    text: text.clone(),
                    started_at: spoken.started_at,
                });
            }
        }
        self.store.save_transcript(id, transcript, cleaned, pack)
    }

    fn delete(&self, id: &DictationId, now: i64) -> Result<()> {
        self.store.delete(id, now)?;
        let mut newest = self.newest();
        newest.deleted.insert(id.clone());
        newest.last.take_if(|last| last.id == *id);
        drop(newest);
        self.cleaner
            .after(Duration::from_millis(limits::UNDO_DELETE_MS.into()));
        Ok(())
    }

    fn delete_all(&self) -> Result<()> {
        self.store.delete_all()?;
        self.newest().last = None;
        Ok(())
    }

    fn set_retention(&self, days: u16) -> Result<()> {
        self.store.set_retention(days)?;
        self.cleaner.after(Duration::ZERO);
        Ok(())
    }

    pass_on! {
        spool(new: &NewDictation, samples: &[f32]) -> ();
        drop_spool(id: &DictationId) -> ();
        save_recording(new: &NewDictation, audio: &EncodedAudio, retention_days: u16) -> ();
        save_delivery(id: &DictationId, delivery: Delivery) -> ();
        save_failure(id: &DictationId, code: ErrorCode) -> ();
        save_context(id: &DictationId, context: &ContextResult) -> ();
        dictation(id: &DictationId) -> Dictation;
        history(query: &HistoryQuery) -> HistoryPage;
        audio(id: &DictationId) -> EncodedAudio;
        context(id: &DictationId) -> Option<ContextResult>;
        unfinished() -> Vec<DictationId>;
        undo_delete(id: &DictationId) -> ();
        count_expired(days: u16, now: i64) -> u32;
        purge(now: i64) -> u32;
        dictionary() -> Vec<DictionaryEntry>;
        add_word(draft: &DictionaryDraft, now: i64) -> DictionaryEntry;
        change_word(id: i64, draft: &DictionaryDraft) -> DictionaryEntry;
        remove_word(id: i64) -> ();
        undo_remove_word(id: i64) -> ();
        settings() -> Settings;
        save_settings(settings: &Settings) -> ();
        installed_packs() -> Vec<InstalledPack>;
        save_installed_pack(pack: &InstalledPack) -> ();
        remove_installed_pack(id: &PackId, version: &str) -> ();
    }
}
