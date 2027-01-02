//! Undo, purge, the size limit, and that erased text is gone from the disk.

use std::fs;

use loosetype_contracts::*;
use loosetype_testkit::{LogCapture, MARKER, assert_unmarked};

use super::*;
use crate::db::BACKUP;

const DAY_MS: i64 = 86_400_000;
const UNDO_MS: i64 = limits::UNDO_DELETE_MS as i64;

/// Saves a dictation with the marker in every place that takes user text.
fn record_marked(store: &SqliteStore, id: &str, started_at: i64, copies: usize) -> DictationId {
    let text = format!("{MARKER} ").repeat(copies);
    let new = NewDictation {
        app_id: Some(text.as_str().into()),
        app_name: Some(text.as_str().into()),
        ..dictation(id, started_at)
    };
    let mut audio = audio();
    audio.bytes = Private::new(text.clone().into_bytes());
    store.save_recording(&new, &audio, 14).unwrap();
    transcribe(store, &new.id, &text);
    let context = ContextResult::Text {
        before: text.as_str().into(),
        selected: text.as_str().into(),
        after: text.as_str().into(),
    };
    store.save_context(&new.id, &context).unwrap();
    new.id
}

/// Many rows of very different lengths, so that pages split, merge and overflow.
fn mixed_history(store: &SqliteStore, started_at: i64) -> Vec<DictationId> {
    (0..150)
        .filter_map(|n| {
            let copies = 1 + (n * 37) % 120;
            if n % 3 == 0 {
                let id = record(store, &format!("{n:04}"));
                transcribe(store, &id, &"harmless words ".repeat(copies));
                None
            } else {
                Some(record_marked(store, &format!("{n:04}"), started_at, copies))
            }
        })
        .collect()
}

#[test]
fn deleted_text_is_in_no_file_after_a_purge() {
    let dir = folder();
    let store = open(dir.path());
    let marked = mixed_history(&store, NOW);
    for id in marked.iter().step_by(2) {
        transcribe(&store, id, MARKER);
    }
    assert!(String::from_utf8_lossy(&bytes_on_disk(dir.path())).contains(MARKER));
    for id in &marked {
        store.delete(id, NOW).unwrap();
    }
    assert_eq!(store.purge(NOW + UNDO_MS).unwrap(), marked.len() as u32);
    assert_unmarked(&bytes_on_disk(dir.path()));
    assert_eq!(all(&store).len(), 50);
    drop(store);
    assert_unmarked(&bytes_on_disk(dir.path()));
}

#[test]
fn expired_text_is_in_no_file_after_a_purge() {
    let dir = folder();
    let store = open(dir.path());
    let marked = mixed_history(&store, NOW - 13 * DAY_MS);
    assert_eq!(store.purge(NOW + DAY_MS).unwrap(), marked.len() as u32);
    assert_unmarked(&bytes_on_disk(dir.path()));
}

#[test]
fn everything_erased_at_once_is_in_no_file() {
    let dir = folder();
    let store = open(dir.path());
    mixed_history(&store, NOW);
    fs::write(dir.path().join(BACKUP), MARKER).unwrap();
    store.delete_all().unwrap();
    assert_unmarked(&bytes_on_disk(dir.path()));
    assert!(recordings(dir.path()).is_empty());
}

#[test]
fn a_removed_word_is_in_no_file() {
    let dir = folder();
    let store = open(dir.path());
    let draft = DictionaryDraft {
        term: MARKER.into(),
        sounds_like: Some(MARKER.into()),
        language: None,
    };
    let word = store.add_word(&draft, NOW).unwrap();
    store.remove_word(word.id).unwrap();
    assert_unmarked(&bytes_on_disk(dir.path()));
}

#[test]
fn a_removed_word_comes_back_even_when_its_number_is_taken() {
    let dir = folder();
    let store = open(dir.path());
    let add = |term: &str| {
        let draft = DictionaryDraft {
            term: term.into(),
            sounds_like: None,
            language: None,
        };
        store.add_word(&draft, NOW).unwrap()
    };
    let first = add("first");
    store.remove_word(first.id).unwrap();
    assert_eq!(add("second").id, first.id);
    store.undo_remove_word(first.id).unwrap();
    let words = store.dictionary().unwrap();
    let terms: Vec<_> = words.iter().map(|word| word.term.expose()).collect();
    assert_eq!(terms, ["second", "first"]);
}

#[test]
fn a_deleted_dictation_comes_back_whole_and_then_goes_for_good() {
    let dir = folder();
    let store = open(dir.path());
    let id = record_marked(&store, "a", NOW, 1);
    let before = store.dictation(&id).unwrap();
    let context = store.context(&id).unwrap();
    store.delete(&id, NOW).unwrap();
    assert_eq!(store.context(&id).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(store.purge(NOW + UNDO_MS - 1).unwrap(), 0);
    drop(store);

    let store = open(dir.path());
    store.undo_delete(&id).unwrap();
    assert_eq!(store.dictation(&id).unwrap(), before);
    assert_eq!(store.context(&id).unwrap(), context);
    assert!(store.audio(&id).is_ok());
    store.delete(&id, NOW).unwrap();
    assert_eq!(store.purge(NOW + UNDO_MS).unwrap(), 1);
    assert_eq!(
        store.undo_delete(&id).unwrap_err().code,
        ErrorCode::NotFound
    );
    assert!(recordings(dir.path()).is_empty());
}

#[test]
fn over_the_limit_the_oldest_audio_goes_and_its_text_stays() {
    let dir = folder();
    let store = open(dir.path());
    let size = audio().bytes.expose().len() as u64;
    store
        .run(move |db| {
            db.audio_limit = 2 * size;
            Ok(())
        })
        .unwrap();
    // Saved out of order: age counts, not the order of saving.
    for (id, started_at) in [("b", NOW + 1), ("a", NOW)] {
        store
            .save_recording(&dictation(id, started_at), &audio(), 14)
            .unwrap();
    }
    transcribe(&store, &"a".into(), "old words");
    store
        .save_recording(&dictation("c", NOW + 2), &audio(), 14)
        .unwrap();

    assert_eq!(recordings(dir.path()), ["b.wav", "c.wav"]);
    let old = store.dictation(&"a".into()).unwrap();
    assert_eq!(old.original, Some("old words".into()));
    assert!(!old.has_audio);

    store
        .save_recording(&dictation("d", NOW + 3), &audio(), 14)
        .unwrap();
    let waiting = store.dictation(&"b".into()).unwrap();
    assert_eq!(waiting.state, DictationState::Failed);
    assert_eq!(all(&store).len(), 4);
}

#[test]
fn user_text_never_comes_out_in_a_log_or_an_error() {
    let logs = LogCapture::start();
    let dir = folder();
    let store = open(dir.path());
    let id = record_marked(&store, "a", NOW, 1);
    let draft = DictionaryDraft {
        term: MARKER.into(),
        sounds_like: None,
        language: None,
    };
    store.add_word(&draft, NOW).unwrap();
    let repeated = store.add_word(&draft, NOW).unwrap_err();
    let bad_id = store
        .save_recording(&dictation(MARKER, NOW), &audio(), 14)
        .unwrap_err();
    fs::write(dir.path().join("recordings/a.wav"), MARKER).unwrap();
    let damaged = store.audio(&id).unwrap_err();
    for error in [repeated, bad_id, damaged] {
        assert_unmarked(format!("{error} {error:?}").as_bytes());
    }
    assert_unmarked(&logs.bytes());
}
