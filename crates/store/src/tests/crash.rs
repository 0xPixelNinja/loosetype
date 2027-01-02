//! A crash is the store stopping after one of its writes. Each test leaves the disk as it is at
//! that moment and opens it again.

use std::fs;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use loosetype_contracts::*;
use loosetype_testkit::MARKER;

use super::*;
use crate::db::{BACKUP, DATABASE};

#[test]
fn a_crash_while_saving_leaves_no_trace_or_the_whole_recording() {
    type Step = fn(&mut crate::db::Db);
    let steps: [(Step, bool); 4] = [
        // Half of the temporary file.
        (
            |db| fs::write(db.recordings.path("a.wav.part"), b"RIF").unwrap(),
            false,
        ),
        (
            |db| {
                db.recordings
                    .write_part("a.wav", audio().bytes.expose())
                    .unwrap();
            },
            false,
        ),
        (
            |db| {
                db.recordings
                    .write_part("a.wav", audio().bytes.expose())
                    .unwrap();
                db.recordings.publish("a.wav").unwrap();
            },
            false,
        ),
        (
            |db| {
                db.recordings
                    .write_part("a.wav", audio().bytes.expose())
                    .unwrap();
                db.recordings.publish("a.wav").unwrap();
                db.insert_recording(&dictation("a", NOW), &audio(), "a.wav", 14)
                    .unwrap();
            },
            true,
        ),
    ];
    for (index, (step, saved)) in steps.into_iter().enumerate() {
        let dir = folder();
        let store = open(dir.path());
        store
            .run(move |db| {
                step(db);
                Ok(())
            })
            .unwrap();
        drop(store);

        let store = open(dir.path());
        assert_eq!(all(&store).len(), usize::from(saved), "step {index}");
        assert_eq!(recordings(dir.path()).len(), usize::from(saved));
        if saved {
            assert_eq!(store.audio(&"a".into()).unwrap(), audio());
        } else {
            record(&store, "a");
        }
    }
}

#[test]
fn a_crash_while_erasing_is_finished_at_the_next_start() {
    for sweep_ran in [false, true] {
        let dir = folder();
        let store = open(dir.path());
        let id = record(&store, "a");
        transcribe(&store, &id, MARKER);
        store.delete(&id, NOW).unwrap();
        store
            .run(move |db| {
                db.erase_expired(NOW + i64::from(limits::UNDO_DELETE_MS))?;
                if sweep_ran {
                    fs::remove_file(db.recordings.path("a.wav")).unwrap();
                }
                Ok(())
            })
            .unwrap();
        // A real crash does not checkpoint, so keep the log as it was.
        let log = fs::read(dir.path().join(format!("{DATABASE}-wal"))).unwrap();
        let main = fs::read(dir.path().join(DATABASE)).unwrap();
        drop(store);
        fs::write(dir.path().join(format!("{DATABASE}-wal")), log).unwrap();
        fs::write(dir.path().join(DATABASE), main).unwrap();

        let _store = open(dir.path());
        assert!(recordings(dir.path()).is_empty());
        loosetype_testkit::assert_unmarked(&bytes_on_disk(dir.path()));
    }
}

#[test]
fn a_missing_recording_keeps_the_text() {
    let dir = folder();
    let store = open(dir.path());
    let heard = record(&store, "heard");
    transcribe(&store, &heard, "kept words");
    let waiting = record(&store, "waiting");
    drop(store);
    fs::remove_file(dir.path().join("recordings/heard.wav")).unwrap();
    fs::remove_file(dir.path().join("recordings/waiting.wav")).unwrap();

    let store = open(dir.path());
    let saved = store.dictation(&heard).unwrap();
    assert_eq!(saved.original, Some("kept words".into()));
    assert_eq!(saved.state, DictationState::Transcribed);
    assert!(!saved.has_audio);
    assert_eq!(store.audio(&heard).unwrap_err().code, ErrorCode::NotFound);
    let lost = store.dictation(&waiting).unwrap();
    assert_eq!(lost.state, DictationState::Failed);
    assert_eq!(lost.error, Some(ErrorCode::StorageFailed));
    assert!(store.unfinished().unwrap().is_empty());
}

#[test]
fn a_half_written_backup_is_removed_with_the_erased_text() {
    let dir = folder();
    let store = open(dir.path());
    let part = dir.path().join(format!("{BACKUP}.part"));
    fs::write(&part, MARKER).unwrap();
    store.delete_all().unwrap();
    assert!(!part.exists());
}

/// Another program that is starting holds a copy of every open file for a moment.
#[test]
fn a_closed_store_can_be_opened_while_a_copy_of_its_lock_exists() {
    let dir = folder();
    let store = open(dir.path());
    let (give, copy) = std::sync::mpsc::channel();
    store
        .run(move |db| {
            give.send(db._lock.0.try_clone().unwrap()).unwrap();
            Ok(())
        })
        .unwrap();
    let _copy = copy.recv().unwrap();
    assert_eq!(refused(dir.path()), ErrorCode::Busy);
    drop(store);
    open(dir.path());
}

const CHILD: &str = "LOOSETYPE_STORE_CRASH_DIR";

#[test]
fn killing_the_process_at_any_moment_loses_nothing_that_was_saved() {
    if let Some(dir) = std::env::var_os(CHILD) {
        let dir = std::path::PathBuf::from(dir);
        let store = open(&dir);
        let first = all(&store).len();
        for n in first..first + 10_000 {
            let new = dictation(&format!("{n:06}"), NOW);
            store.spool(&new, &[0.1; 16_000]).unwrap();
            let id = record(&store, &new.id.0);
            // Only after `save_recording` returned. Renamed, so that a kill never leaves it empty.
            fs::write(dir.join("saving"), &id.0).unwrap();
            fs::rename(dir.join("saving"), dir.join("saved")).unwrap();
            transcribe(&store, &id, "some words");
        }
        return;
    }
    let dir = folder();
    for round in 0..8_u64 {
        let saved = dir.path().join("saved");
        let _ = fs::remove_file(&saved);
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "tests::crash::killing_the_process_at_any_moment_loses_nothing_that_was_saved",
            ])
            .env(CHILD, dir.path())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let started = Instant::now();
        while !saved.exists() && started.elapsed() < Duration::from_secs(30) {
            thread::sleep(Duration::from_millis(1));
        }
        thread::sleep(Duration::from_millis(3 + round * 7));
        child.kill().unwrap();
        child.wait().unwrap();

        let last = DictationId(fs::read_to_string(&saved).unwrap());
        let store = open(dir.path());
        let rows = all(&store);
        assert!(rows.iter().any(|d| d.id == last), "{last:?} is lost");
        // Each kill can leave one dictation to come back from its spool, whole or cut.
        let mut recovered = 0;
        for row in &rows {
            let kept = store.audio(&row.id).unwrap();
            if kept != audio() {
                let samples = WavCodec.decode(&kept).unwrap();
                assert!(samples.expose().iter().all(|s| (s - 0.1).abs() < 0.001));
                assert!(row.duration_ms <= 1_000);
                recovered += 1;
            }
        }
        assert!(recovered <= round + 1);
        assert_eq!(recordings(dir.path()).len(), rows.len());
    }
}
