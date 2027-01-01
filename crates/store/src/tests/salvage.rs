use std::fs;
use std::path::Path;

use loosetype_contracts::*;
use loosetype_testkit::samples;
use rusqlite::Connection;
use rusqlite::config::DbConfig;

use super::*;
use crate::db::DATABASE;

const DAY_MS: i64 = 86_400_000;
const PAGE: usize = 4096;

fn word(term: &str) -> DictionaryDraft {
    DictionaryDraft {
        term: term.into(),
        sounds_like: Some("say it".into()),
        language: Some(LanguageTag::parse("de").unwrap()),
    }
}

/// A store with settings, two words and enough history to spread over many pages.
fn used(retention_days: u16) -> (tempfile::TempDir, SqliteStore) {
    let dir = folder();
    let store = open(dir.path());
    let settings = Settings {
        retention_days,
        read_nearby_text: false,
        ..Settings::default()
    };
    store.save_settings(&settings).unwrap();
    store.add_word(&word("Priya"), NOW).unwrap();
    store.add_word(&word("Zürich"), NOW + 1).unwrap();
    for n in 0..50 {
        let id = record(&store, &format!("{n:02}"));
        transcribe(&store, &id, &"words ".repeat(100));
    }
    (dir, store)
}

/// Writes rubbish over these bytes of the closed database.
fn damage(dir: &Path, bytes: std::ops::Range<usize>) {
    let path = dir.join(DATABASE);
    let mut data = fs::read(&path).unwrap();
    data[bytes].fill(0xA5);
    fs::write(path, data).unwrap();
}

fn set_aside_and_open(dir: &Path) -> SqliteStore {
    assert_eq!(refused(dir), ErrorCode::StorageFailed);
    SqliteStore::set_aside(dir).unwrap();
    open(dir)
}

fn terms(store: &SqliteStore) -> Vec<String> {
    let words = store.dictionary().unwrap();
    words.into_iter().map(|w| w.term.into_inner()).collect()
}

#[test]
fn settings_and_words_survive_damaged_history() {
    let (dir, store) = used(30);
    let settings = store.settings().unwrap();
    let words = store.dictionary().unwrap();
    drop(store);
    // The history table and its index.
    damage(dir.path(), PAGE..3 * PAGE);

    let store = set_aside_and_open(dir.path());
    assert_eq!(store.settings().unwrap(), settings);
    assert_eq!(store.dictionary().unwrap(), words);
    let adopted = all(&store);
    assert_eq!(adopted.len(), 50);
    for dictation in adopted {
        assert_eq!(dictation.original, None);
        assert_eq!(dictation.expires_at, dictation.started_at + 30 * DAY_MS);
    }
}

#[test]
fn keeping_nothing_is_still_the_choice_for_what_is_recovered() {
    let (dir, store) = used(0);
    let spooled = dictation("spooled", NOW);
    store.spool(&spooled, &samples::speech_like(100)).unwrap();
    drop(store);
    damage(dir.path(), PAGE..3 * PAGE);

    let store = set_aside_and_open(dir.path());
    assert_eq!(store.settings().unwrap().retention_days, 0);
    let adopted = all(&store);
    assert_eq!(adopted.len(), 51);
    for dictation in adopted {
        assert_eq!(dictation.expires_at, dictation.started_at + DAY_MS);
    }
}

#[test]
fn a_choice_that_is_only_in_the_log_is_read() {
    let (dir, store) = used(30);
    drop(store);
    let conn = Connection::open(dir.path().join(DATABASE)).unwrap();
    // As a crash leaves it: the last change has not reached the database file.
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)
        .unwrap();
    conn.execute_batch("DELETE FROM dictionary WHERE term = 'Priya'")
        .unwrap();
    drop(conn);
    damage(dir.path(), PAGE..3 * PAGE);

    let store = set_aside_and_open(dir.path());
    assert_eq!(store.settings().unwrap().retention_days, 30);
    assert_eq!(terms(&store), ["Zürich"]);
}

#[test]
fn with_a_damaged_header_the_app_opens_with_the_defaults() {
    let (dir, store) = used(0);
    drop(store);
    damage(dir.path(), 0..100);

    let store = set_aside_and_open(dir.path());
    assert_eq!(store.settings().unwrap(), Settings::default());
    assert!(terms(&store).is_empty());
    assert_eq!(all(&store).len(), 50);
}

#[test]
fn what_does_not_parse_is_left_behind_and_the_rest_is_taken() {
    let (dir, store) = used(30);
    store.add_word(&word("Anouk"), NOW + 2).unwrap();
    drop(store);
    let conn = Connection::open(dir.path().join(DATABASE)).unwrap();
    conn.execute_batch(
        "UPDATE setting SET value = 'not settings';
         UPDATE dictionary SET language = 'no tag!' WHERE term = 'Zürich';",
    )
    .unwrap();
    drop(conn);
    damage(dir.path(), PAGE..3 * PAGE);

    let store = set_aside_and_open(dir.path());
    assert_eq!(store.settings().unwrap(), Settings::default());
    assert_eq!(terms(&store), ["Priya", "Anouk"]);
}

#[test]
fn words_on_both_sides_of_a_damaged_page_are_taken() {
    let dir = folder();
    let store = open(dir.path());
    for n in 0..600 {
        store.add_word(&word(&format!("Word{n:03}")), NOW).unwrap();
    }
    drop(store);
    let data = fs::read(dir.path().join(DATABASE)).unwrap();
    // Only the table holds the term as typed; its index holds it in lower case.
    let middle = data.windows(7).position(|w| w == b"Word300").unwrap() / PAGE;
    damage(dir.path(), middle * PAGE..(middle + 1) * PAGE);

    let store = set_aside_and_open(dir.path());
    let taken = terms(&store);
    assert!((400..600).contains(&taken.len()), "{}", taken.len());
    assert_eq!(taken.first().unwrap(), "Word000");
    assert_eq!(taken.last().unwrap(), "Word599");
    assert!(!taken.contains(&"Word300".to_owned()));
}

#[test]
fn the_copy_that_nothing_was_taken_from_yet_is_the_one_read() {
    let (dir, store) = used(0);
    drop(store);
    damage(dir.path(), PAGE..3 * PAGE);
    let first = SqliteStore::set_aside(dir.path()).unwrap();
    let before = fs::read(&first).unwrap();
    // A fresh database that was damaged before anything could be taken over.
    fs::write(dir.path().join(DATABASE), "not a database ".repeat(1_000)).unwrap();
    SqliteStore::set_aside(dir.path()).unwrap();

    let store = open(dir.path());
    assert_eq!(store.settings().unwrap().retention_days, 0);
    assert_eq!(terms(&store), ["Priya", "Zürich"]);
    assert_eq!(fs::read(first).unwrap(), before, "read, never written");
}
