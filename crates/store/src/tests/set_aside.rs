use std::fs;
use std::path::Path;

use loosetype_contracts::*;
use loosetype_testkit::{MARKER, assert_unmarked};

use super::*;
use crate::db::DATABASE;

fn damaged_folder() -> tempfile::TempDir {
    let dir = folder();
    let store = open(dir.path());
    let id = record(&store, "a");
    transcribe(&store, &id, MARKER);
    record(&store, "b");
    drop(store);
    damage(dir.path());
    dir
}

fn damage(dir: &Path) {
    fs::write(dir.join(DATABASE), "not a database ".repeat(1_000)).unwrap();
}

#[test]
fn a_damaged_database_is_moved_and_its_recordings_are_listed_again() {
    let dir = damaged_folder();
    let damaged = fs::read(dir.path().join(DATABASE)).unwrap();
    // A log left by a crash belongs to the damaged database, not to the fresh one.
    fs::write(dir.path().join(format!("{DATABASE}-wal")), "log").unwrap();

    let moved = SqliteStore::set_aside(dir.path()).unwrap();
    assert_eq!(moved.parent(), Some(dir.path()));
    assert_eq!(fs::read(&moved).unwrap(), damaged);
    let mut log = moved.clone().into_os_string();
    log.push("-wal");
    assert_eq!(fs::read(log).unwrap(), b"log");

    let store = open(dir.path());
    let waiting = store.unfinished().unwrap();
    assert_eq!(waiting.len(), 2);
    for id in &waiting {
        assert_eq!(store.audio(id).unwrap(), audio());
        assert_eq!(store.dictation(id).unwrap().duration_ms, 100);
    }
}

#[test]
fn only_the_first_open_after_it_lists_recordings_without_a_row() {
    let dir = damaged_folder();
    SqliteStore::set_aside(dir.path()).unwrap();
    drop(open(dir.path()));
    fs::write(
        dir.path().join("recordings/erased.wav"),
        audio().bytes.expose(),
    )
    .unwrap();
    let store = open(dir.path());
    assert_eq!(all(&store).len(), 2);
    assert_eq!(recordings(dir.path()), ["a.wav", "b.wav"]);
}

#[test]
fn a_flac_recording_is_listed_with_its_length_and_other_files_are_not() {
    let dir = damaged_folder();
    let mut flac = b"fLaC".to_vec();
    flac.resize(42, 0);
    flac[18..26].copy_from_slice(&32_000_u64.to_be_bytes());
    fs::write(dir.path().join("recordings/c.flac"), flac).unwrap();
    fs::write(dir.path().join("recordings/d.wav.part"), "half").unwrap();
    fs::write(dir.path().join("recordings/e.wav"), "no header").unwrap();
    SqliteStore::set_aside(dir.path()).unwrap();

    let store = open(dir.path());
    assert_eq!(store.dictation(&"c".into()).unwrap().duration_ms, 2_000);
    assert_eq!(recordings(dir.path()), ["a.wav", "b.wav", "c.flac"]);
}

#[test]
fn erasing_everything_takes_the_databases_that_were_set_aside() {
    let dir = damaged_folder();
    let first = SqliteStore::set_aside(dir.path()).unwrap();
    // The text is still in this one, as in a database with a single bad page.
    fs::write(&first, MARKER).unwrap();
    drop(open(dir.path()));
    damage(dir.path());
    let second = SqliteStore::set_aside(dir.path()).unwrap();
    assert_ne!(first, second);

    open(dir.path()).delete_all().unwrap();
    assert!(!first.exists() && !second.exists());
    assert_unmarked(&bytes_on_disk(dir.path()));
}

#[test]
fn nothing_is_set_aside_while_a_store_is_open_or_without_a_database() {
    let dir = folder();
    let refused = |dir| SqliteStore::set_aside(dir).unwrap_err().code;
    assert_eq!(refused(dir.path()), ErrorCode::NotFound);
    let _store = open(dir.path());
    assert_eq!(refused(dir.path()), ErrorCode::Busy);
}
