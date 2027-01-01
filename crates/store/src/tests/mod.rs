#![allow(clippy::unwrap_used)]

mod crash;
mod erasing;
mod faults;
mod salvage;
mod search;
mod set_aside;
mod spool;

use std::fs;
use std::path::Path;
use std::sync::Arc;

use loosetype_contracts::*;
use loosetype_testkit::{FakeClock, WavCodec, example_manifest, installed, samples};

use crate::SqliteStore;

const NOW: i64 = FakeClock::START;

fn folder() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn try_open(dir: &Path) -> Result<SqliteStore> {
    SqliteStore::open(dir, Arc::new(WavCodec))
}

fn open(dir: &Path) -> SqliteStore {
    try_open(dir).unwrap()
}

fn refused(dir: &Path) -> ErrorCode {
    try_open(dir).err().unwrap().code
}

fn dictation(id: &str, started_at: i64) -> NewDictation {
    NewDictation {
        id: id.into(),
        started_at,
        app_id: None,
        app_name: None,
        error: None,
    }
}

fn audio() -> EncodedAudio {
    WavCodec.encode(&samples::speech_like(100)).unwrap()
}

fn record(store: &SqliteStore, id: &str) -> DictationId {
    let new = dictation(id, NOW);
    store.save_recording(&new, &audio(), 14).unwrap();
    new.id
}

fn transcribe(store: &SqliteStore, id: &DictationId, text: &str) {
    let transcript = Transcript {
        text: text.into(),
        language: LanguageTag::parse("en").unwrap(),
        took_ms: 1,
    };
    let pack = installed(example_manifest().packs.remove(1));
    store.save_transcript(id, &transcript, None, &pack).unwrap();
}

fn all(store: &SqliteStore) -> Vec<Dictation> {
    let query = HistoryQuery {
        limit: u16::MAX,
        ..HistoryQuery::default()
    };
    store.history(&query).unwrap().items
}

/// The names in the recordings folder, sorted.
fn recordings(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir.join("recordings"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// Every byte of every file under `dir`, but for the lock: it is empty, and Windows refuses to read
/// a locked file.
fn bytes_on_disk(dir: &Path) -> Vec<u8> {
    let mut bytes = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            bytes.extend(bytes_on_disk(&path));
        } else if path.file_name() != Some("loosetype.lock".as_ref()) {
            bytes.extend(fs::read(path).unwrap());
        }
    }
    bytes
}
