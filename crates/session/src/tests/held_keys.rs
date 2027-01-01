//! An earlier dictation becomes ready while the key records the next one.

use loosetype_contracts::*;
use loosetype_testkit::*;

use super::rig::*;
use crate::message::Command;

const SECOND: usize = limits::SAMPLE_RATE as usize;

/// One dictation transcribed and cleaned, held back because the key records another.
fn waiting() -> Rig {
    let mut rig = Rig::new();
    rig.press();
    rig.say(1_000);
    rig.let_go();
    rig.keys.press(BindingId::Dictate, rig.clock.mono_ms());
    rig.deliver_messages();
    rig.audio.play(&samples::speech_like(500));
    rig.settle();
    assert_eq!(rig.history()[0].state, DictationState::Transcribed);
    assert_eq!(rig.phase(), Phase::Listening);
    assert_nothing_delivered(&rig);
    rig
}

fn assert_nothing_delivered(rig: &Rig) {
    assert!(rig.notes.lock().unwrap().deliveries.is_empty());
    assert_eq!(rig.desktop.clipboard(), None);
}

fn delivered(rig: &Rig) -> usize {
    rig.desktop.typed().len()
}

#[test]
fn the_release_lets_both_through_in_order() {
    let mut rig = waiting();
    rig.release();
    assert_eq!(delivered(&rig), 2);
    assert_eq!(rig.notes.lock().unwrap().transcribed, [SECOND, SECOND / 2]);
    let oldest_last = rig.history();
    assert!(
        oldest_last
            .iter()
            .all(|d| d.delivery == Some(Delivery::Read))
    );
}

#[test]
fn the_window_is_looked_at_after_the_wait() {
    let mut rig = waiting();
    rig.desktop.focus(FakeDesktop::window(2));
    rig.release();
    assert_eq!(delivered(&rig), 0);
    let reason = DeliverMode::CopyOnly {
        reason: CopyReason::WindowChanged,
    };
    assert_eq!(rig.notes.lock().unwrap().deliveries[0], (Some(1), reason));
}

#[test]
fn cancelling_the_new_recording_ends_the_wait() {
    let mut rig = waiting();
    rig.cancel();
    assert_eq!(delivered(&rig), 1);
}

#[test]
fn a_lost_shortcut_or_microphone_ends_the_wait() {
    let mut rig = waiting();
    rig.keys.lose(LostReason::Sleep);
    rig.settle();
    assert_eq!(delivered(&rig), 2);

    let mut rig = waiting();
    rig.audio.end(EndReason::DeviceLost);
    rig.settle();
    assert_eq!(delivered(&rig), 2);
}

#[test]
fn a_recording_that_fails_ends_the_wait() {
    let mut rig = Rig::new();
    rig.press();
    rig.say(1_000);
    rig.let_go();
    rig.audio.fail_opening(ErrorCode::MicrophoneBusy);
    rig.keys.press(BindingId::Dictate, rig.clock.mono_ms());
    rig.settle();
    assert_eq!(delivered(&rig), 1);
}

#[test]
fn the_waiting_one_can_be_cancelled() {
    let mut rig = waiting();
    // The new recording first, then the one waiting, before the session gets further.
    rig.core.command(Command::Cancel).unwrap();
    rig.core.command(Command::Cancel).unwrap();
    rig.settle();
    assert_nothing_delivered(&rig);
    assert!(rig.history().is_empty());
    assert!(rig.core.dictations.is_empty());
}

#[test]
fn keep_listening_ends_the_wait() {
    let mut rig = waiting();
    rig.command(Command::KeepListening).unwrap();
    assert_eq!(delivered(&rig), 1);
    assert_eq!(rig.phase(), Phase::Listening);
}

#[test]
fn a_copy_does_not_wait() {
    let mut rig = Rig::new();
    rig.dictate();
    let id = rig.history()[0].id.clone();
    rig.keys.press(BindingId::Dictate, rig.clock.mono_ms());
    rig.settle();
    rig.retry(id);
    assert_eq!(rig.desktop.clipboard(), Some("hello there".into()));
}

#[test]
fn quitting_while_one_waits_types_nothing_and_keeps_it() {
    let rig = waiting();
    let (desktop, store) = (rig.parts.desktop.clone(), rig.parts.store.clone());
    drop(rig);
    assert!(desktop.typed().is_empty());
    assert_eq!(desktop.clipboard(), None);
    let page = store.history(&HistoryQuery::default()).unwrap();
    assert_eq!(page.items[0].original, Some("um hello there".into()));
}
