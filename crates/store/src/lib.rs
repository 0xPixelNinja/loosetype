//! History, dictionary and settings on disk.

mod db;
mod dictations;
mod files;
mod library;
mod recover;
mod salvage;
mod search;
mod spool;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

use loosetype_contracts::*;

use crate::db::Db;

type Job = Box<dyn FnOnce(&mut Db) + Send>;

/// The `Store` on disk: a SQLite database and one file for each recording. One thread owns the
/// connection, so there is only ever one writer.
pub struct SqliteStore {
    jobs: Option<Sender<Job>>,
    writer: Option<JoinHandle<()>>,
}

impl SqliteStore {
    /// `dir` is the app's local data folder, not a roaming one. Only one store can have it open;
    /// a second one gets `Busy`. `codec` is the one recordings are saved with.
    pub fn open(dir: &Path, codec: Arc<dyn AudioCodec>) -> Result<Self> {
        let mut db = Db::open(dir, codec)?;
        let (jobs, queue) = mpsc::channel::<Job>();
        let writer = thread::Builder::new()
            .name("store".into())
            .spawn(move || queue.into_iter().for_each(|job| job(&mut db)))
            .map_err(files::error)?;
        Ok(Self {
            jobs: Some(jobs),
            writer: Some(writer),
        })
    }

    /// For a damaged database, and only when the user asks for it. Moves the database and its
    /// log to a dated name in `dir` and returns that path. The next `open` starts a fresh one,
    /// takes over the settings and words that can still be read, and lists every kept recording
    /// as not yet transcribed. Gets `Busy` while a store is open.
    pub fn set_aside(dir: &Path) -> Result<PathBuf> {
        recover::set_aside(dir)
    }

    fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Db) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let (reply, answer) = mpsc::sync_channel(1);
        let job: Job = Box::new(move |db| {
            // The caller waits for the answer, so it cannot be gone.
            let _ = reply.send(work(db));
        });
        let gone = || Error::new(ErrorCode::Internal);
        self.jobs
            .as_ref()
            .ok_or_else(gone)?
            .send(job)
            .map_err(|_| gone())?;
        answer.recv().map_err(|_| gone())?
    }
}

impl Drop for SqliteStore {
    /// Returns once the database is closed and the folder can be opened again.
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(writer) = self.writer.take()
            && writer.join().is_err()
        {
            tracing::error!("the store thread stopped early");
        }
    }
}

impl Store for SqliteStore {
    fn spool(&self, new: &NewDictation, samples: &[f32]) -> Result<()> {
        let (new, samples) = (new.clone(), Private::new(samples.to_vec()));
        self.run(move |db| db.spools.append(&new, samples.expose()))
    }

    fn drop_spool(&self, id: &DictationId) -> Result<()> {
        let id = id.clone();
        self.run(move |db| db.spools.remove(&id))
    }

    fn save_recording(
        &self,
        new: &NewDictation,
        audio: &EncodedAudio,
        retention_days: u16,
    ) -> Result<()> {
        let (new, audio) = (new.clone(), audio.clone());
        self.run(move |db| db.save_recording(&new, &audio, retention_days))
    }

    fn save_transcript(
        &self,
        id: &DictationId,
        transcript: &Transcript,
        cleaned: Option<&Private<String>>,
        pack: &InstalledPack,
    ) -> Result<()> {
        let (id, transcript) = (id.clone(), transcript.clone());
        let cleaned = cleaned.cloned();
        let (engine, pack) = (pack.pack.engine.clone(), pack.pack.id.clone());
        self.run(move |db| db.save_transcript(&id, &transcript, cleaned.as_ref(), &engine, &pack))
    }

    fn save_delivery(&self, id: &DictationId, delivery: Delivery) -> Result<()> {
        let id = id.clone();
        self.run(move |db| db.save_delivery(&id, delivery))
    }

    fn save_failure(&self, id: &DictationId, code: ErrorCode) -> Result<()> {
        let id = id.clone();
        self.run(move |db| db.save_failure(&id, code))
    }

    fn save_context(&self, id: &DictationId, context: &ContextResult) -> Result<()> {
        let (id, context) = (id.clone(), context.clone());
        self.run(move |db| db.save_context(&id, &context))
    }

    fn dictation(&self, id: &DictationId) -> Result<Dictation> {
        let id = id.clone();
        self.run(move |db| db.dictation(&id))
    }

    fn history(&self, query: &HistoryQuery) -> Result<HistoryPage> {
        let query = query.clone();
        self.run(move |db| db.history(&query))
    }

    fn audio(&self, id: &DictationId) -> Result<EncodedAudio> {
        let id = id.clone();
        self.run(move |db| db.audio(&id))
    }

    fn context(&self, id: &DictationId) -> Result<Option<ContextResult>> {
        let id = id.clone();
        self.run(move |db| db.context(&id))
    }

    fn unfinished(&self) -> Result<Vec<DictationId>> {
        self.run(|db| db.unfinished())
    }

    fn delete(&self, id: &DictationId, now: i64) -> Result<()> {
        let id = id.clone();
        self.run(move |db| db.delete(&id, now))
    }

    fn undo_delete(&self, id: &DictationId) -> Result<()> {
        let id = id.clone();
        self.run(move |db| db.undo_delete(&id))
    }

    fn delete_all(&self) -> Result<()> {
        self.run(|db| db.delete_all())
    }

    fn set_retention(&self, days: u16) -> Result<()> {
        self.run(move |db| db.set_retention(days))
    }

    fn count_expired(&self, days: u16, now: i64) -> Result<u32> {
        self.run(move |db| db.count_expired(days, now))
    }

    fn purge(&self, now: i64) -> Result<u32> {
        self.run(move |db| db.purge(now))
    }

    fn dictionary(&self) -> Result<Vec<DictionaryEntry>> {
        self.run(|db| db.dictionary())
    }

    fn add_word(&self, draft: &DictionaryDraft, now: i64) -> Result<DictionaryEntry> {
        let draft = draft.clone();
        self.run(move |db| db.add_word(&draft, now))
    }

    fn change_word(&self, id: i64, draft: &DictionaryDraft) -> Result<DictionaryEntry> {
        let draft = draft.clone();
        self.run(move |db| db.change_word(id, &draft))
    }

    fn remove_word(&self, id: i64) -> Result<()> {
        self.run(move |db| db.remove_word(id))
    }

    fn undo_remove_word(&self, id: i64) -> Result<()> {
        self.run(move |db| db.undo_remove_word(id))
    }

    fn settings(&self) -> Result<Settings> {
        self.run(|db| db.settings())
    }

    fn save_settings(&self, settings: &Settings) -> Result<()> {
        let settings = settings.clone();
        self.run(move |db| db.save_settings(&settings))
    }

    fn installed_packs(&self) -> Result<Vec<InstalledPack>> {
        self.run(|db| db.installed_packs())
    }

    fn save_installed_pack(&self, pack: &InstalledPack) -> Result<()> {
        let pack = pack.clone();
        self.run(move |db| db.save_installed_pack(&pack))
    }

    fn remove_installed_pack(&self, id: &PackId, version: &str) -> Result<()> {
        let (id, version) = (id.clone(), version.to_owned());
        self.run(move |db| db.remove_installed_pack(&id, &version))
    }
}
