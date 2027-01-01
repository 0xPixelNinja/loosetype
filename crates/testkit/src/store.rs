use std::collections::BTreeMap;
use std::sync::Mutex;

use loosetype_contracts::*;

const DAY_MS: i64 = 86_400_000;

/// Keeps the rules of `Store` in memory. It passes the same checks as the real one.
#[derive(Default)]
pub struct MemoryStore(Mutex<Data>);

#[derive(Default)]
struct Data {
    rows: BTreeMap<DictationId, Row>,
    words: Vec<DictionaryEntry>,
    next_word: i64,
    settings: Option<Settings>,
    packs: Vec<InstalledPack>,
}

struct Row {
    dictation: Dictation,
    audio: EncodedAudio,
    context: Option<ContextResult>,
    deleted_at: Option<i64>,
}

impl Data {
    fn row(&self, id: &DictationId) -> Result<&Row> {
        let row = self.rows.get(id).filter(|r| r.deleted_at.is_none());
        row.ok_or(ErrorCode::NotFound.into())
    }

    fn row_mut(&mut self, id: &DictationId) -> Result<&mut Row> {
        let row = self.rows.get_mut(id).filter(|r| r.deleted_at.is_none());
        row.ok_or(ErrorCode::NotFound.into())
    }

    fn check_word(&self, draft: &DictionaryDraft, except: Option<i64>) -> Result<()> {
        let key = |term: &Private<String>| term.expose().trim().to_lowercase();
        let repeated = self.words.iter().any(|w| {
            Some(w.id) != except && w.language == draft.language && key(&w.term) == key(&draft.term)
        });
        if key(&draft.term).is_empty() || repeated {
            return Err(ErrorCode::InvalidInput.into());
        }
        Ok(())
    }
}

fn expiry(started_at: i64, days: u16) -> i64 {
    started_at + i64::from(days) * DAY_MS
}

impl Store for MemoryStore {
    fn save_recording(
        &self,
        new: &NewDictation,
        audio: &EncodedAudio,
        retention_days: u16,
    ) -> Result<()> {
        let dictation = Dictation {
            id: new.id.clone(),
            started_at: new.started_at,
            duration_ms: audio.duration_ms,
            state: DictationState::Recorded,
            language: None,
            engine: None,
            pack: None,
            original: None,
            cleaned: None,
            app_id: new.app_id.clone(),
            app_name: new.app_name.clone(),
            delivery: None,
            error: new.error,
            expires_at: expiry(new.started_at, retention_days),
            has_audio: true,
        };
        let row = Row {
            dictation,
            audio: audio.clone(),
            context: None,
            deleted_at: None,
        };
        self.0.lock().unwrap().rows.insert(new.id.clone(), row);
        Ok(())
    }

    fn save_transcript(
        &self,
        id: &DictationId,
        transcript: &Transcript,
        cleaned: Option<&Private<String>>,
        pack: &InstalledPack,
    ) -> Result<()> {
        let mut data = self.0.lock().unwrap();
        let dictation = &mut data.row_mut(id)?.dictation;
        dictation.state = DictationState::Transcribed;
        dictation.language = Some(transcript.language.clone());
        dictation.original = Some(transcript.text.clone());
        dictation.cleaned = cleaned.cloned();
        dictation.engine = Some(pack.pack.engine.clone());
        dictation.pack = Some(pack.pack.id.clone());
        Ok(())
    }

    fn save_delivery(&self, id: &DictationId, delivery: Delivery) -> Result<()> {
        let mut data = self.0.lock().unwrap();
        let dictation = &mut data.row_mut(id)?.dictation;
        dictation.state = DictationState::Delivered;
        dictation.delivery = Some(delivery);
        Ok(())
    }

    fn save_failure(&self, id: &DictationId, code: ErrorCode) -> Result<()> {
        let mut data = self.0.lock().unwrap();
        let dictation = &mut data.row_mut(id)?.dictation;
        dictation.state = DictationState::Failed;
        dictation.error = Some(code);
        Ok(())
    }

    fn save_context(&self, id: &DictationId, context: &ContextResult) -> Result<()> {
        self.0.lock().unwrap().row_mut(id)?.context = Some(context.clone());
        Ok(())
    }

    fn dictation(&self, id: &DictationId) -> Result<Dictation> {
        Ok(self.0.lock().unwrap().row(id)?.dictation.clone())
    }

    fn history(&self, query: &HistoryQuery) -> Result<HistoryPage> {
        let search = query.search.expose().to_lowercase();
        let data = self.0.lock().unwrap();
        let mut found = data
            .rows
            .values()
            .rev()
            .filter(|r| r.deleted_at.is_none())
            .map(|r| &r.dictation)
            .filter(|d| query.before.as_ref().is_none_or(|before| d.id < *before))
            .filter(|d| {
                let text = d.cleaned.as_ref().or(d.original.as_ref());
                search.is_empty()
                    || text.is_some_and(|t| t.expose().to_lowercase().contains(&search))
            });
        let items = found.by_ref().take(query.limit.into()).cloned().collect();
        Ok(HistoryPage {
            items,
            has_more: found.next().is_some(),
        })
    }

    fn audio(&self, id: &DictationId) -> Result<EncodedAudio> {
        Ok(self.0.lock().unwrap().row(id)?.audio.clone())
    }

    fn context(&self, id: &DictationId) -> Result<Option<ContextResult>> {
        Ok(self.0.lock().unwrap().row(id)?.context.clone())
    }

    fn unfinished(&self) -> Result<Vec<DictationId>> {
        let data = self.0.lock().unwrap();
        let waiting = data
            .rows
            .values()
            .filter(|r| r.deleted_at.is_none() && r.dictation.state == DictationState::Recorded);
        Ok(waiting.map(|r| r.dictation.id.clone()).collect())
    }

    fn delete(&self, id: &DictationId, now: i64) -> Result<()> {
        self.0.lock().unwrap().row_mut(id)?.deleted_at = Some(now);
        Ok(())
    }

    fn undo_delete(&self, id: &DictationId) -> Result<()> {
        let mut data = self.0.lock().unwrap();
        data.rows.get_mut(id).ok_or(ErrorCode::NotFound)?.deleted_at = None;
        Ok(())
    }

    fn delete_all(&self) -> Result<()> {
        self.0.lock().unwrap().rows.clear();
        Ok(())
    }

    fn set_retention(&self, days: u16) -> Result<()> {
        for row in self.0.lock().unwrap().rows.values_mut() {
            row.dictation.expires_at = expiry(row.dictation.started_at, days);
        }
        Ok(())
    }

    fn count_expired(&self, days: u16, now: i64) -> Result<u32> {
        let data = self.0.lock().unwrap();
        let expired = data
            .rows
            .values()
            .filter(|r| r.deleted_at.is_none() && expiry(r.dictation.started_at, days) <= now);
        Ok(expired.count() as u32)
    }

    fn purge(&self, now: i64) -> Result<u32> {
        let rows = &mut self.0.lock().unwrap().rows;
        let before = rows.len();
        rows.retain(|_, r| {
            let undo_over = r
                .deleted_at
                .is_some_and(|at| at + i64::from(limits::UNDO_DELETE_MS) <= now);
            r.dictation.expires_at > now && !undo_over
        });
        Ok((before - rows.len()) as u32)
    }

    fn dictionary(&self) -> Result<Vec<DictionaryEntry>> {
        Ok(self.0.lock().unwrap().words.clone())
    }

    fn add_word(&self, draft: &DictionaryDraft, now: i64) -> Result<DictionaryEntry> {
        let mut data = self.0.lock().unwrap();
        data.check_word(draft, None)?;
        data.next_word += 1;
        let entry = DictionaryEntry {
            id: data.next_word,
            term: draft.term.clone(),
            sounds_like: draft.sounds_like.clone(),
            language: draft.language.clone(),
            source: EntrySource::User,
            created_at: now,
        };
        data.words.push(entry.clone());
        Ok(entry)
    }

    fn change_word(&self, id: i64, draft: &DictionaryDraft) -> Result<DictionaryEntry> {
        let mut data = self.0.lock().unwrap();
        data.check_word(draft, Some(id))?;
        let entry = data
            .words
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or(ErrorCode::NotFound)?;
        entry.term = draft.term.clone();
        entry.sounds_like = draft.sounds_like.clone();
        entry.language = draft.language.clone();
        Ok(entry.clone())
    }

    fn remove_word(&self, id: i64) -> Result<()> {
        self.0.lock().unwrap().words.retain(|w| w.id != id);
        Ok(())
    }

    fn settings(&self) -> Result<Settings> {
        Ok(self.0.lock().unwrap().settings.clone().unwrap_or_default())
    }

    fn save_settings(&self, settings: &Settings) -> Result<()> {
        self.0.lock().unwrap().settings = Some(settings.clone());
        Ok(())
    }

    fn installed_packs(&self) -> Result<Vec<InstalledPack>> {
        Ok(self.0.lock().unwrap().packs.clone())
    }

    fn save_installed_pack(&self, pack: &InstalledPack) -> Result<()> {
        self.remove_installed_pack(&pack.pack.id, &pack.pack.version)?;
        self.0.lock().unwrap().packs.push(pack.clone());
        Ok(())
    }

    fn remove_installed_pack(&self, id: &PackId, version: &str) -> Result<()> {
        let packs = &mut self.0.lock().unwrap().packs;
        packs.retain(|p| p.pack.id != *id || p.pack.version != version);
        Ok(())
    }
}
