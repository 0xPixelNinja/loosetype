use std::fs;

use loosetype_contracts::*;
use loosetype_testkit::{MARKER, samples};

use super::*;

const MAX_SAMPLES: usize = (limits::MAX_DICTATION_MS + limits::TAIL_MS) as usize * 16;

fn spool_path(dir: &std::path::Path, id: &str) -> std::path::PathBuf {
    dir.join(format!("spool/{id}.spool"))
}

#[test]
fn a_cut_spool_gives_everything_before_the_cut() {
    let dir = folder();
    let store = open(dir.path());
    let new = NewDictation {
        app_name: Some("Mail".into()),
        error: Some(ErrorCode::MicrophoneLost),
        ..dictation("a", NOW)
    };
    let speech = samples::speech_like(100);
    store.spool(&new, &speech).unwrap();
    drop(store);
    let path = spool_path(dir.path(), "a");
    let bytes = fs::read(&path).unwrap();
    // In the middle of a sample.
    fs::write(&path, &bytes[..bytes.len() - 1_001]).unwrap();

    let store = open(dir.path());
    let found = store.dictation(&new.id).unwrap();
    assert_eq!(found.app_name, new.app_name);
    assert_eq!(found.error, new.error);
    let kept = WavCodec.encode(&speech[..speech.len() - 501]).unwrap();
    assert_eq!(store.audio(&new.id).unwrap(), kept);
    assert!(!path.exists());
}

#[test]
fn a_spool_without_a_whole_header_or_any_sample_is_dropped() {
    let dir = folder();
    let store = open(dir.path());
    store.spool(&dictation("empty", NOW), &[]).unwrap();
    drop(store);
    fs::write(spool_path(dir.path(), "torn"), [200, 0, 0, 0, b'{']).unwrap();
    fs::write(dir.path().join("spool/half.spool.part"), MARKER).unwrap();

    let store = open(dir.path());
    assert!(all(&store).is_empty());
    assert_eq!(fs::read_dir(dir.path().join("spool")).unwrap().count(), 0);
}

#[test]
fn a_crash_between_the_steps_of_a_save_recovers_one_dictation() {
    for row_committed in [false, true] {
        let dir = folder();
        let store = open(dir.path());
        let new = NewDictation {
            app_name: Some("Mail".into()),
            ..dictation("a", NOW)
        };
        store.spool(&new, &samples::speech_like(100)).unwrap();
        let saved = new.clone();
        store
            .run(move |db| {
                db.recordings.write_part("a.wav", audio().bytes.expose())?;
                db.recordings.publish("a.wav")?;
                if row_committed {
                    db.insert_recording(&saved, &audio(), "a.wav", 14)?;
                }
                Ok(())
            })
            .unwrap();
        drop(store);

        let store = open(dir.path());
        assert_eq!(all(&store).len(), 1);
        assert_eq!(store.dictation(&new.id).unwrap().app_name, new.app_name);
        assert!(!spool_path(dir.path(), "a").exists());
    }
}

#[test]
fn a_spool_that_cannot_be_recovered_yet_waits_for_the_next_start() {
    let dir = folder();
    let store = open(dir.path());
    store
        .spool(&dictation("a", NOW), &samples::speech_like(100))
        .unwrap();
    drop(store);
    // A folder in the way makes writing the recording fail.
    let in_the_way = dir.path().join("recordings/a.wav.part");
    fs::create_dir(&in_the_way).unwrap();
    let store = open(dir.path());
    assert!(all(&store).is_empty());
    drop(store);

    fs::remove_dir(in_the_way).unwrap();
    assert_eq!(all(&open(dir.path())).len(), 1);
}

#[test]
fn a_spool_never_grows_past_the_longest_recording() {
    let dir = folder();
    let store = open(dir.path());
    let new = dictation("a", NOW);
    store.spool(&new, &vec![0.0; MAX_SAMPLES - 10]).unwrap();
    store.spool(&new, &vec![0.0; 100]).unwrap();
    let full = fs::metadata(spool_path(dir.path(), "a")).unwrap().len();
    store.spool(&new, &[0.0; 100]).unwrap();
    assert_eq!(
        fs::metadata(spool_path(dir.path(), "a")).unwrap().len(),
        full
    );
    assert!(full < (MAX_SAMPLES * 2 + 1_000) as u64);
}

#[test]
fn only_a_few_spools_can_wait() {
    let dir = folder();
    let store = open(dir.path());
    for n in 0..=limits::MAX_WAITING {
        store
            .spool(&dictation(&n.to_string(), NOW), &[0.1])
            .unwrap();
    }
    let error = store.spool(&dictation("more", NOW), &[0.1]).unwrap_err();
    assert_eq!(error.code, ErrorCode::Busy);
    store.spool(&dictation("0", NOW), &[0.1]).unwrap();
    let error = store.spool(&dictation("../a", NOW), &[0.1]).unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidInput);
}

#[test]
fn erasing_everything_takes_the_spools() {
    let dir = folder();
    let store = open(dir.path());
    let new = NewDictation {
        app_name: Some(MARKER.into()),
        ..dictation("a", NOW)
    };
    store.spool(&new, &[0.1]).unwrap();
    store.delete_all().unwrap();
    drop(store);
    assert!(all(&open(dir.path())).is_empty());
    loosetype_testkit::assert_unmarked(&bytes_on_disk(dir.path()));
}

#[test]
fn a_spool_left_beside_its_row_does_not_bring_an_erased_dictation_back() {
    let dir = folder();
    let store = open(dir.path());
    let id = record(&store, "a");
    // As if removing it had failed at the save.
    store.spool(&dictation("a", NOW), &[0.1]).unwrap();
    store.delete(&id, NOW).unwrap();
    store
        .purge(NOW + i64::from(limits::UNDO_DELETE_MS))
        .unwrap();
    drop(store);
    assert!(all(&open(dir.path())).is_empty());
}

#[test]
fn keeping_nothing_leaves_no_trace_of_a_delivered_dictation() {
    let dir = folder();
    let store = open(dir.path());
    let new = NewDictation {
        app_name: Some(MARKER.into()),
        ..dictation("a", NOW)
    };
    store.save_recording(&new, &audio(), 0).unwrap();
    transcribe(&store, &new.id, MARKER);
    store.save_delivery(&new.id, Delivery::Read).unwrap();
    assert!(recordings(dir.path()).is_empty());
    loosetype_testkit::assert_unmarked(&bytes_on_disk(dir.path()));
}

#[cfg(target_os = "linux")]
#[test]
fn a_full_disk_while_spooling_is_reported() {
    let dir = folder();
    let store = open(dir.path());
    std::os::unix::fs::symlink("/dev/full", spool_path(dir.path(), "a")).unwrap();
    let error = store.spool(&dictation("a", NOW), &[0.1]).unwrap_err();
    assert_eq!(error.code, ErrorCode::DiskFull);
    store.drop_spool(&"a".into()).unwrap();
    store.spool(&dictation("a", NOW), &[0.1]).unwrap();
}
