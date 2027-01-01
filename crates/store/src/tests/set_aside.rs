use std::fs;
use std::path::{Path, PathBuf};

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
fn files_that_are_no_recording_are_not_listed() {
    let dir = damaged_folder();
    fs::write(dir.path().join("recordings/d.wav.part"), "half").unwrap();
    fs::write(dir.path().join("recordings/e.wav"), "no header").unwrap();
    SqliteStore::set_aside(dir.path()).unwrap();

    let store = open(dir.path());
    assert_eq!(all(&store).len(), 2);
    assert_eq!(recordings(dir.path()), ["a.wav", "b.wav"]);
}

/// Another program can hold a file open so that Windows will not move it.
#[cfg(windows)]
#[test]
fn a_database_held_open_elsewhere_stays_where_it_is() {
    use std::os::windows::fs::OpenOptionsExt;

    const SHARE_READ_AND_WRITE: u32 = 3;
    let dir = damaged_folder();
    let log = dir.path().join(format!("{DATABASE}-wal"));
    fs::write(&log, "log").unwrap();
    for held in [dir.path().join(DATABASE), log.clone()] {
        let handle = fs::File::options()
            .read(true)
            .share_mode(SHARE_READ_AND_WRITE)
            .open(held)
            .unwrap();
        let error = SqliteStore::set_aside(dir.path()).unwrap_err();
        assert_eq!(error.code, ErrorCode::StorageFailed);
        assert_eq!(fs::read(&log).unwrap(), b"log");
        assert!(dir.path().join(DATABASE).exists());
        assert!(!dir.path().join("loosetype.adopt").exists());
        drop(handle);
    }
    SqliteStore::set_aside(dir.path()).unwrap();
    assert_eq!(open(dir.path()).unfinished().unwrap().len(), 2);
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

/// A folder with one copy, its log included, and the time it was set aside.
fn with_copy(retention_days: u16) -> (tempfile::TempDir, SqliteStore, Vec<PathBuf>, i64) {
    let dir = damaged_folder();
    fs::write(dir.path().join(format!("{DATABASE}-wal")), MARKER).unwrap();
    let made = SystemClock::default().now_ms();
    let copy = SqliteStore::set_aside(dir.path()).unwrap();
    let mut log = copy.clone().into_os_string();
    log.push("-wal");
    let store = open(dir.path());
    let settings = Settings {
        retention_days,
        ..Settings::default()
    };
    store.save_settings(&settings).unwrap();
    (dir, store, vec![copy, log.into()], made)
}

#[test]
fn a_set_aside_copy_goes_after_the_retention_or_30_days() {
    const DAY_MS: i64 = 86_400_000;
    const MINUTE_MS: i64 = 60_000;
    for (retention_days, kept_days) in [(7, 7), (365, 30)] {
        let (_dir, store, copy, made) = with_copy(retention_days);
        store.purge(made + kept_days * DAY_MS - MINUTE_MS).unwrap();
        assert!(copy.iter().all(|file| file.exists()), "{retention_days}");
        store.purge(made + kept_days * DAY_MS + MINUTE_MS).unwrap();
        assert!(!copy.iter().any(|file| file.exists()), "{retention_days}");
    }
}

#[test]
fn keeping_nothing_removes_a_set_aside_copy_at_the_next_purge() {
    let (_dir, store, copy, made) = with_copy(0);
    // Even when the clock was set back since.
    store.purge(made - 60_000).unwrap();
    assert!(!copy.iter().any(|file| file.exists()));
}
