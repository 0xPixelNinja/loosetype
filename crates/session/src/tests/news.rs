//! What happens to earlier dictations while the user talks again.

use loosetype_contracts::*;
use loosetype_testkit::*;

use super::rig::*;
use crate::message::Command;

/// A press, with no job run.
fn press_only(rig: &mut Rig) {
    rig.keys.press(BindingId::Dictate, rig.clock.mono_ms());
    rig.deliver_messages();
}

/// One dictation held up in recognition, and the user talking again. Press to stop, so that
/// no delivery waits for a key.
fn talking_again() -> (Rig, Stalled) {
    let mut rig = Rig::new();
    rig.core.settings.press_mode = PressMode::Toggle;
    rig.press();
    rig.say(1_000);
    press_only(&mut rig);
    let first = rig.stall_job("transcribe");
    rig.keys.press(BindingId::Dictate, rig.clock.mono_ms());
    rig.deliver_messages();
    rig.audio.play(&samples::speech_like(500));
    rig.deliver_messages();
    // The field in front, and the engine.
    rig.run_job();
    rig.run_job();
    assert!(matches!(rig.core.bar, BarState::Listening { .. }));
    (rig, first)
}

#[test]
fn a_copy_that_arrives_while_talking_is_shown_at_the_end() {
    let (mut rig, first) = talking_again();
    rig.desktop.focus(FakeDesktop::window(2));
    first.finish(&mut rig);
    assert!(matches!(rig.core.bar, BarState::Listening { .. }));
    press_only(&mut rig);
    let id = rig.history()[0].id.clone();
    let reason = CopyReason::WindowChanged;
    assert_eq!(rig.core.bar, BarState::Copied { id, reason });
}

#[test]
fn a_failure_that_arrives_while_talking_is_shown_at_the_end() {
    let (mut rig, first) = talking_again();
    rig.engine.fail_next(ErrorCode::EngineCrashed);
    first.finish(&mut rig);
    press_only(&mut rig);
    assert!(matches!(
        rig.core.bar,
        BarState::Failed {
            code: ErrorCode::EngineCrashed,
            ..
        }
    ));
}

#[test]
fn a_success_that_arrives_while_talking_is_dropped() {
    let (mut rig, first) = talking_again();
    first.finish(&mut rig);
    press_only(&mut rig);
    assert_eq!(rig.core.bar, BarState::Working);
}

#[test]
fn a_cancel_still_shows_what_was_kept_back() {
    let (mut rig, first) = talking_again();
    rig.engine.fail_next(ErrorCode::EngineCrashed);
    first.finish(&mut rig);
    rig.core.command(Command::Cancel).unwrap();
    assert!(matches!(rig.core.bar, BarState::Failed { .. }));
}

#[test]
fn a_retry_of_that_dictation_clears_the_message() {
    let (mut rig, first) = talking_again();
    rig.engine.fail_next(ErrorCode::EngineCrashed);
    first.finish(&mut rig);
    let id = rig.history()[0].id.clone();
    let language = None;
    rig.core.command(Command::Retry { id, language }).unwrap();
    assert_eq!(rig.core.held, None);
}

#[test]
fn the_cancel_key_early_in_a_recording_leaves_earlier_ones_alone() {
    for heard in [false, true] {
        let mut rig = Rig::new();
        rig.press();
        rig.say(1_000);
        rig.let_go();
        let first = rig.stall_job("transcribe");
        rig.keys.press(BindingId::Dictate, rig.clock.mono_ms());
        rig.deliver_messages();
        if heard {
            rig.audio.play(&samples::speech_like(100));
            rig.deliver_messages();
            rig.run_job();
        }
        rig.keys.press(BindingId::Cancel, rig.clock.mono_ms());
        rig.deliver_messages();
        assert!(!rig.audio.is_open());
        first.finish(&mut rig);
        assert_eq!(rig.desktop.typed().len(), 1);
        assert_eq!(rig.history().len(), 1);
        assert_eq!(rig.notes.lock().unwrap().cancels, 0);
    }
}

#[test]
fn the_next_dictation_waits_for_the_engine_to_take_the_cancel() {
    let mut rig = Rig::new();
    rig.press();
    rig.say(1_000);
    rig.let_go();
    let first = rig.stall_job("transcribe");
    rig.keys.press(BindingId::Dictate, rig.clock.mono_ms());
    rig.deliver_messages();
    rig.audio.play(&samples::speech_like(500));
    rig.deliver_messages();
    rig.run_job();
    rig.run_job();
    rig.let_go();
    rig.run_job();
    // Cancel the older one: the newest goes first.
    rig.core.command(Command::Cancel).unwrap();
    rig.core.command(Command::Cancel).unwrap();
    let cancel = rig.stall_job("cancel");
    rig.keys.press(BindingId::Dictate, rig.clock.mono_ms());
    rig.deliver_messages();
    rig.audio.play(&samples::speech_like(200));
    rig.deliver_messages();
    rig.run_job();
    rig.run_job();
    rig.let_go();
    // The cancelled job ends by itself while its cancel call has not returned.
    first.finish(&mut rig);
    assert_eq!(rig.notes.lock().unwrap().transcribed.len(), 1);
    cancel.finish(&mut rig);
    assert_eq!(rig.notes.lock().unwrap().transcribed.len(), 2);
}
