use std::collections::BTreeMap;
use std::sync::Mutex;

use loosetype_contracts::*;

use crate::WavCodec;

/// Keeps the rules of `Store` in memory. It passes the same checks as the real one.
#[derive(Default)]
pub struct MemoryStore(Mutex<Data>);

#[derive(Default)]
struct Data {
    rows: BTreeMap<DictationId, Row>,
    spools: BTreeMap<DictationId, (NewDictation, Vec<f32>)>,
    fail: Option<ErrorCode>,
    words: Vec<DictionaryEntry>,
    removed_word: Option<DictionaryEntry>,
    next_word: i64,
    settings: Option<Settings>,
    packs: Vec<InstalledPack>,
}

struct Row {
    dictation: Dictation,
    audio: EncodedAudio,
    context: Option<ContextResult>,
    retention_days: u16,
    deleted_at: Option<i64>,
}

impl Row {
    fn new(new: &NewDictation, audio: &EncodedAudio, retention_days: u16) -> Self {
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
            expires_at: expires_at(new.started_at, DictationState::Recorded, retention_days),
            has_audio: true,
        };
        Self {
            dictation,
            audio: audio.clone(),
            context: None,
            retention_days,
            deleted_at: None,
        }
    }

    fn expires_at(&self, days: u16) -> i64 {
        expires_at(self.dictation.started_at, self.dictation.state, days)
    }
}

impl Data {
    fn check_fault(&mut self) -> Result<()> {
        self.fail.take().map_or(Ok(()), |code| Err(code.into()))
    }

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

impl MemoryStore {
    /// The next `spool` or `save_recording` fails like this.
    pub fn fail_next(&self, code: ErrorCode) {
        self.0.lock().unwrap().fail = Some(code);
    }

    /// What a new start finds after a crash.
    pub fn crash(self) -> Self {
        let mut data = self.0.into_inner().unwrap();
        let retention_days = data.settings.clone().unwrap_or_default().retention_days;
        for (id, (new, samples)) in std::mem::take(&mut data.spools) {
            let audio = WavCodec.encode(&samples).unwrap();
            data.rows
                .entry(id)
                .or_insert_with(|| Row::new(&new, &audio, retention_days));
        }
        Self(Mutex::new(data))
    }
}

impl Store for MemoryStore {
    fn spool(&self, new: &NewDictation, samples: &[f32]) -> Result<()> {
        let mut data = self.0.lock().unwrap();
        data.check_fault()?;
        let spool = data.spools.entry(new.id.clone());
        spool
            .or_insert_with(|| (new.clone(), Vec::new()))
            .1
            .extend(samples);
        Ok(())
    }

    fn drop_spool(&self, id: &DictationId) -> Result<()> {
        self.0.lock().unwrap().spools.remove(id);
        Ok(())
    }

    fn save_recording(
        &self,
        new: &NewDictation,
        audio: &EncodedAudio,
        retention_days: u16,
    ) -> Result<()> {
        let row = Row::new(new, audio, retention_days);
        let mut data = self.0.lock().unwrap();
        data.check_fault()?;
        data.rows.insert(new.id.clone(), row);
        data.spools.remove(&new.id);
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
        let row = data.row_mut(id)?;
        row.dictation.delivery = Some(delivery);
        if let Delivery::Failed { code } = delivery {
            row.dictation.state = DictationState::Failed;
            row.dictation.error = Some(code);
            return Ok(());
        }
        row.dictation.state = DictationState::Delivered;
        if row.retention_days == 0 {
            data.rows.remove(id);
        }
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
            row.retention_days = days;
            row.dictation.expires_at = row.expires_at(days);
        }
        Ok(())
    }

    fn count_expired(&self, days: u16, now: i64) -> Result<u32> {
        let data = self.0.lock().unwrap();
        let rows = data.rows.values();
        let expired = rows.filter(|r| r.deleted_at.is_none() && r.expires_at(days) <= now);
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
        let mut data = self.0.lock().unwrap();
        if let Some(index) = data.words.iter().position(|w| w.id == id) {
            data.removed_word = Some(data.words.remove(index));
        }
        Ok(())
    }

    fn undo_remove_word(&self, id: i64) -> Result<()> {
        let mut data = self.0.lock().unwrap();
        let word = data.removed_word.take_if(|w| w.id == id);
        let word = word.ok_or(ErrorCode::NotFound)?;
        let draft = DictionaryDraft {
            term: word.term.clone(),
            sounds_like: word.sounds_like.clone(),
            language: word.language.clone(),
        };
        data.check_word(&draft, None)?;
        data.words.push(word);
        data.words.sort_by_key(|w| w.id);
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
