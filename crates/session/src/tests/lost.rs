//! Ways in which words could be lost, each found in a review.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use loosetype_contracts::*;

use super::rig::*;
use super::threads::running;
use crate::message::Command;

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
