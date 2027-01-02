//! Ways in which words could be lost, each found in a review.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use loosetype_contracts::*;
use loosetype_testkit::FakeAudio;

use super::rig::*;
use super::threads::running;
use crate::message::{Command, Msg};

/// A is being transcribed; B was recorded after it and then cancelled.
fn a_busy_b_cancelled() -> (Rig, Stalled, DictationId) {
    let mut rig = Rig::new();
    rig.press();
    rig.say(1_000);
    rig.let_go();
    let a = rig.stall_job("transcribe");
    rig.press();
    rig.say(1_500);
    rig.release();
    rig.cancel();
    let b = rig.cancelled();
    (rig, a, b)
}

#[test]
fn an_undo_behind_a_slow_one_is_not_lost_to_the_clean_up() {
    let (mut rig, a, b) = a_busy_b_cancelled();
    let deleted_at = rig.clock.now_ms();
    rig.command(Command::UndoCancel(b.clone())).unwrap();
    let late = deleted_at + i64::from(limits::UNDO_DELETE_MS) + 200;
    rig.store.purge(late).unwrap();
    a.finish(&mut rig);
    assert_eq!(
        rig.store.dictation(&b).unwrap().state,
        DictationState::Delivered
    );
}

#[test]
fn an_undo_is_kept_when_the_app_quits_before_its_turn() {
    let (mut rig, a, b) = a_busy_b_cancelled();
    let deleted_at = rig.clock.now_ms();
    rig.command(Command::UndoCancel(b.clone())).unwrap();
    a.release_and_join();
    let next = rig.crash();
    let late = deleted_at + i64::from(limits::UNDO_DELETE_MS) + 200;
    next.purge(late).unwrap();
    assert!(next.dictation(&b).is_ok());
}

#[test]
fn the_undo_offer_stays_when_an_earlier_one_is_done() {
    let (mut rig, a, b) = a_busy_b_cancelled();
    a.finish(&mut rig);
    assert_eq!(rig.core.bar, BarState::Cancelled { id: b });
    rig.advance(u64::from(limits::BAR_ACTION_MS));
    assert_eq!(rig.core.bar, BarState::Idle);
}

#[test]
fn a_failure_waits_until_the_undo_offer_is_over() {
    let (mut rig, a, b) = a_busy_b_cancelled();
    rig.engine.fail_next(ErrorCode::EngineCrashed);
    a.finish(&mut rig);
    assert_eq!(rig.core.bar, BarState::Cancelled { id: b });
    rig.advance(u64::from(limits::BAR_ACTION_MS));
    assert!(matches!(rig.core.bar, BarState::Failed { .. }));
}

/// What the app does for a delete in history.
fn delete(rig: &mut Rig, id: &DictationId) {
    rig.command(Command::Forget(Some(id.clone()))).unwrap();
    rig.store.delete(id, rig.clock.now_ms()).unwrap();
}

#[test]
fn a_dictation_deleted_while_processed_is_not_delivered() {
    let mut rig = Rig::new();
    rig.press();
    rig.say(1_000);
    rig.let_go();
    let a = rig.stall_job("transcribe");
    let id = rig.history()[0].id.clone();
    delete(&mut rig, &id);
    assert_eq!(rig.core.bar, BarState::Idle);
    a.finish(&mut rig);
    assert!(rig.desktop.typed().is_empty() && rig.desktop.clipboard().is_none());
    // The delete is undone: there to be retried.
    rig.store.undo_delete(&id).unwrap();
    rig.retry(id);
    assert!(rig.desktop.clipboard().is_some());
}

#[test]
fn deleting_the_history_drops_what_waits_and_not_what_is_being_said() {
    let mut rig = Rig::new();
    rig.press();
    rig.say(1_000);
    rig.let_go();
    let a = rig.stall_job("transcribe");
    rig.press();
    rig.say(1_000);
    rig.release();
    rig.press();
    rig.say(1_000);
    rig.command(Command::Forget(None)).unwrap();
    rig.store.delete_all().unwrap();
    a.finish(&mut rig);
    assert!(rig.desktop.typed().is_empty());
    rig.release();
    assert_eq!(rig.desktop.typed().len(), 1);
    assert_eq!(rig.history().len(), 1);
}

#[test]
fn quitting_waits_for_a_paste_under_way() {
    let app = running();
    app.listen();
    let (reached, release) = app.parts.stall.arm("deliver");
    app.session.stop_dictation().unwrap();
    reached.recv().unwrap();
    let store = Arc::clone(&app.parts.store);
    let paste = thread::spawn(move || {
        thread::sleep(Duration::from_millis(400));
        release.send(()).unwrap();
    });
    drop(app.session);
    let items = store.history(&HistoryQuery::default()).unwrap().items;
    assert_eq!(items[0].state, DictationState::Delivered);
    paste.join().unwrap();
}

/// Long enough to be offered back, with its start on disk already.
fn speak_into_the_spool(rig: &mut Rig) {
    // A failed save leaves the spool to the next start, unless the session erases it.
    rig.spool_may_stay = true;
    rig.press();
    rig.say(1_500);
    rig.advance(300);
    rig.say(1_500);
    rig.advance(1_500);
    rig.notes.lock().unwrap().encode_fails = Some(ErrorCode::DiskFull);
}

#[test]
fn a_cancelled_one_that_could_not_be_saved_stays_gone() {
    let mut rig = Rig::new();
    speak_into_the_spool(&mut rig);
    rig.cancel();
    assert!(rig.crash().unfinished().unwrap().is_empty());
}

#[test]
fn one_cancelled_after_its_save_failed_stays_gone() {
    let mut rig = Rig::new();
    speak_into_the_spool(&mut rig);
    rig.let_go();
    rig.stall_job("transcribe").release_and_join();
    rig.cancel();
    assert!(rig.crash().unfinished().unwrap().is_empty());
}

#[test]
fn keep_nothing_keeps_nothing_when_the_save_failed() {
    let mut rig = Rig::new();
    rig.change_settings(|s| s.retention_days = 0);
    speak_into_the_spool(&mut rig);
    rig.release();
    assert_eq!(rig.desktop.typed().len(), 1);
    assert!(rig.crash().unfinished().unwrap().is_empty());
}

#[test]
fn the_session_says_it_is_busy_while_the_bar_says_typed() {
    let mut rig = Rig::new();
    let busy = |rig: &mut Rig| {
        let (reply, answer) = bounded(1);
        rig.core.handle(Msg::Busy(reply));
        answer.recv().unwrap()
    };
    assert!(!busy(&mut rig));
    rig.press();
    rig.say(1_000);
    rig.let_go();
    let a = rig.stall_job("transcribe");
    rig.press();
    rig.say(1_500);
    rig.release();
    a.release_and_join();
    rig.deliver_messages();
    let b = rig.stall_job("transcribe");
    while rig.desktop.typed().is_empty() && rig.run_job() {}
    assert!(matches!(rig.core.bar, BarState::Typed { .. }));
    assert!(busy(&mut rig));
    b.finish(&mut rig);
    assert!(!busy(&mut rig));
}

/// The key goes up before the microphone has answered.
fn tap(rig: &mut Rig) {
    rig.keys.press(BindingId::Dictate, rig.clock.mono_ms());
    rig.deliver_one();
    rig.release();
}

#[test]
fn a_release_while_the_microphone_starts_is_told() {
    let mut rig = Rig::new();
    tap(&mut rig);
    assert_eq!(rig.core.bar, BarState::MicrophoneStarting);
}

#[test]
fn a_microphone_that_did_not_open_is_told_after_the_release() {
    let refusals: [fn(&FakeAudio, ErrorCode); 2] = [FakeAudio::fail_next, FakeAudio::fail_opening];
    for refuse in refusals {
        let mut rig = Rig::new();
        refuse(&rig.audio, ErrorCode::MicrophoneDenied);
        tap(&mut rig);
        let code = ErrorCode::MicrophoneDenied;
        assert_eq!(rig.core.bar, BarState::Failed { id: None, code });
    }
}
