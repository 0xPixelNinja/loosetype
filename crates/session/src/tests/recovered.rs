//! What the last run recorded and never turned into text.

use loosetype_contracts::*;
use loosetype_testkit::*;

use super::rig::*;
use crate::message::Command;

const LEFT: &str = "left";

fn leave(store: &MemoryStore, id: &str) {
    let new = NewDictation {
        id: id.into(),
        started_at: FakeClock::START,
        app_id: None,
        app_name: None,
        error: None,
    };
    let recording = WavCodec.encode(&samples::speech_like(200)).unwrap();
    store.save_recording(&new, &recording, 14).unwrap();
}

#[test]
fn it_becomes_text_in_history_and_goes_nowhere_else() {
    let (keys, audio, packs, clock, parts) = fakes("again");
    leave(&parts.store, LEFT);
    let mut rig = Rig::start(keys, audio, packs, clock, parts);
    rig.settle();
    let left = rig.store.dictation(&LEFT.into()).unwrap();
    assert_eq!(left.state, DictationState::Transcribed);
    assert_eq!(left.original, Some(Private::new("again".to_owned())));
    assert_eq!(rig.desktop.clipboard(), None);
    assert!(rig.desktop.typed().is_empty());
    assert_eq!(rig.core.bar, BarState::Idle);
}

fn left_behind(ids: &[&str]) -> Rig {
    let (keys, audio, packs, clock, parts) = fakes("again");
    for id in ids {
        leave(&parts.store, id);
    }
    let mut rig = Rig::start(keys, audio, packs, clock, parts);
    // The first tick starts it.
    rig.deliver_messages();
    rig
}

fn state(rig: &Rig, id: &str) -> DictationState {
    rig.store.dictation(&id.into()).unwrap().state
}

#[test]
fn a_dictation_made_meanwhile_goes_first() {
    let mut rig = left_behind(&[LEFT]);
    let old = rig.stall_job("transcribe");
    rig.press();
    rig.say(1_000);
    rig.release();
    // The old one is called off, and its answer is not used.
    old.finish(&mut rig);

    assert_eq!(rig.desktop.typed().len(), 1);
    assert_eq!(rig.notes.lock().unwrap().cancels, 1);
    assert_eq!(state(&rig, LEFT), DictationState::Transcribed);
    // The old one, the new one, and the old one again.
    let heard = rig.notes.lock().unwrap().transcribed.clone();
    assert_eq!(heard.len(), 3);
    assert_eq!(heard[0], heard[2]);
    assert!(heard[1] > heard[0]);
}

#[test]
fn one_that_fails_stays_for_a_retry_and_the_next_is_tried() {
    let (keys, audio, packs, clock, parts) = fakes("again");
    leave(&parts.store, "a");
    leave(&parts.store, "b");
    parts.engine.fail_next(ErrorCode::EngineCrashed);
    let mut rig = Rig::start(keys, audio, packs, clock, parts);
    rig.settle();

    let mut states = [state(&rig, "a"), state(&rig, "b")];
    states.sort_by_key(|s| *s == DictationState::Failed);
    assert_eq!(
        states,
        [DictationState::Transcribed, DictationState::Failed]
    );
    assert!(rig.store.unfinished().unwrap().is_empty());
    assert_eq!(rig.core.bar, BarState::Idle);
    assert!(!rig.core.needs_ticks());
}

#[test]
fn one_deleted_while_it_is_at_work_is_not_written() {
    let mut rig = left_behind(&[LEFT]);
    let old = rig.stall_job("transcribe");
    let id = DictationId::from(LEFT);
    rig.command(Command::Forget(Some(id.clone()))).unwrap();
    rig.store.delete(&id, rig.clock.now_ms()).unwrap();
    old.finish(&mut rig);

    rig.store.undo_delete(&id).unwrap();
    assert_eq!(rig.store.dictation(&id).unwrap().original, None);
    assert_eq!(rig.notes.lock().unwrap().transcribed.len(), 1);
    assert!(!rig.core.needs_ticks());
}
