//! The rules that protect the user, one by one.

use loosetype_contracts::*;
use loosetype_testkit::*;

use super::rig::*;
use crate::capture::{ARMING_DEADLINE_MS, FINISHING_DEADLINE_MS, LOOK_EVERY_MS};
use crate::message::{Command, Msg};

fn talking() -> Rig {
    let mut rig = Rig::new();
    rig.press();
    rig.say(1_000);
    rig.clock.advance(NO_TAP_MS);
    rig
}

fn password_window() -> Target {
    Target {
        password: Known::Yes,
        ..FakeDesktop::window(1)
    }
}

fn assert_stopped_in_time(rig: &Rig, since: u64) {
    assert!(!rig.audio.is_open());
    assert!(rig.clock.mono_ms() - since <= u64::from(limits::MAX_RELEASE_DELAY_MS));
}

#[test]
fn a_release_stops_the_recording_at_once() {
    let mut rig = talking();
    let released = rig.clock.mono_ms();
    rig.keys.release(BindingId::Dictate, released);
    rig.deliver_messages();
    assert_stopped_in_time(&rig, released);
}

#[test]
fn a_release_nobody_reported_is_found_by_asking() {
    let mut rig = talking();
    let released = rig.clock.mono_ms();
    rig.keys.release_unseen(BindingId::Dictate);
    rig.advance(TICK_MS);
    assert_stopped_in_time(&rig, released);
    assert_eq!(rig.desktop.typed().len(), 1);
}

#[test]
fn a_release_while_arming_closes_the_microphone() {
    for seen in [true, false] {
        let mut rig = Rig::new();
        rig.press();
        rig.clock.advance(NO_TAP_MS);
        let released = rig.clock.mono_ms();
        if seen {
            rig.release_now();
        } else {
            rig.keys.release_unseen(BindingId::Dictate);
            rig.advance(TICK_MS);
        }
        assert_stopped_in_time(&rig, released);
        assert_eq!(rig.phase(), Phase::Cancelled);
        assert!(rig.history().is_empty());
    }
}

#[test]
fn a_lost_shortcut_stops_the_recording_and_keeps_it() {
    for reason in [
        LostReason::HookRemoved,
        LostReason::PermissionRemoved,
        LostReason::SecureInput,
        LostReason::Sleep,
        LostReason::InputDesktopUnavailable,
    ] {
        let mut rig = talking();
        let lost = rig.clock.mono_ms();
        rig.keys.lose(reason);
        rig.settle();
        assert_stopped_in_time(&rig, lost);
        assert_eq!(rig.history().len(), 1);
    }
}

#[test]
fn the_time_limit_stops_the_recording() {
    let mut rig = talking();
    rig.clock.advance(u64::from(limits::MAX_DICTATION_MS));
    rig.settle();
    assert!(!rig.audio.is_open());
    assert_eq!(rig.history()[0].state, DictationState::Delivered);
}

#[test]
fn a_lost_microphone_keeps_what_was_captured() {
    let mut rig = talking();
    rig.audio.end(EndReason::DeviceLost);
    rig.settle();
    let saved = rig.history().remove(0);
    assert_eq!(saved.error, Some(ErrorCode::MicrophoneLost));
    assert_eq!(saved.duration_ms, 1_000);
    assert_eq!(rig.desktop.typed().len(), 1);
}

#[test]
fn a_microphone_that_never_ends_is_closed_and_the_audio_saved() {
    let mut rig = talking();
    rig.core.handle(Msg::Key(HotkeyEvent::Released {
        id: BindingId::Dictate,
        at_ms: rig.clock.mono_ms(),
    }));
    assert_eq!(rig.phase(), Phase::Finishing);
    // Its last event has not arrived.
    rig.clock.advance(FINISHING_DEADLINE_MS);
    rig.core.tick();
    assert!(!rig.audio.is_open());
    rig.settle();
    assert_eq!(rig.history()[0].state, DictationState::Delivered);
}

#[test]
fn a_microphone_that_stays_silent_does_not_arm_for_ever() {
    let mut rig = Rig::new();
    rig.core.settings = settings(PressMode::Toggle);
    rig.press();
    rig.advance(ARMING_DEADLINE_MS);
    assert!(!rig.audio.is_open());
    assert_eq!(
        rig.phase(),
        Phase::Failed {
            code: ErrorCode::MicrophoneBusy
        }
    );
}

#[test]
fn a_password_field_keeps_and_saves_nothing() {
    for samples_first in [true, false] {
        let mut rig = Rig::new();
        rig.desktop.focus(password_window());
        rig.keys.press(BindingId::Dictate, 0);
        rig.deliver_messages();
        if samples_first {
            rig.audio.play(&samples::speech_like(500));
            rig.deliver_messages();
        }
        rig.settle();
        assert!(!rig.audio.is_open());
        assert!(rig.history().is_empty());
        assert!(rig.notes.lock().unwrap().context_deadlines.is_empty());
        assert!(rig.engine.requests().is_empty());
        assert_eq!(rig.desktop.clipboard(), None);
        assert_eq!(rig.bars(), [BarState::PasswordField]);
    }
}

#[test]
fn moving_into_a_password_field_keeps_only_what_came_before_and_copies_it() {
    let mut rig = talking();
    rig.advance(LOOK_EVERY_MS);
    rig.desktop.focus(password_window());
    rig.say(500);
    rig.advance(LOOK_EVERY_MS);
    assert!(!rig.audio.is_open());
    assert_eq!(rig.history()[0].duration_ms, 1_000);
    assert!(rig.desktop.typed().is_empty());
    let reason = CopyReason::PasswordField;
    assert_eq!(
        rig.notes.lock().unwrap().deliveries,
        [(Some(1), DeliverMode::CopyOnly { reason })]
    );
}

#[test]
fn a_password_field_before_the_first_look_drops_everything() {
    let mut rig = talking();
    rig.desktop.focus(password_window());
    rig.advance(LOOK_EVERY_MS);
    assert!(!rig.audio.is_open());
    assert!(rig.history().is_empty());
    assert_eq!(rig.bars().last(), Some(&BarState::PasswordField));
}

#[test]
fn a_recording_that_cannot_be_saved_is_still_typed() {
    for full_at_encode in [true, false] {
        let mut rig = Rig::new();
        if full_at_encode {
            rig.notes.lock().unwrap().encode_fails = Some(ErrorCode::DiskFull);
        } else {
            rig.store.fail_next(ErrorCode::DiskFull);
        }
        rig.dictate();
        assert_eq!(
            rig.desktop.typed(),
            [(Some(1), Private::from("hello there"))]
        );
        assert!(matches!(rig.core.bar, BarState::Typed { .. }));
        assert_eq!(rig.phase(), Phase::Idle);
    }
}

#[test]
fn nothing_to_retry_is_offered_for_what_was_never_saved() {
    let mut rig = Rig::new();
    rig.store.fail_next(ErrorCode::DiskFull);
    rig.engine.fail_next(ErrorCode::EngineCrashed);
    rig.dictate();
    let code = ErrorCode::EngineCrashed;
    assert_eq!(rig.core.bar, BarState::Failed { id: None, code });
}

#[test]
fn no_engine_failure_loses_the_recording() {
    for code in [
        ErrorCode::EngineCrashed,
        ErrorCode::EngineTimeout,
        ErrorCode::EngineStartFailed,
        ErrorCode::PackDamaged,
        ErrorCode::Cancelled,
    ] {
        let mut rig = Rig::new();
        rig.engine.fail_next(code);
        rig.dictate();
        let saved = rig.history().remove(0);
        assert_eq!(saved.error, Some(code));
        assert!(rig.store.audio(&saved.id).is_ok());
    }
}

#[test]
fn audio_is_on_disk_before_recognition_starts() {
    let mut rig = Rig::new();
    rig.dictate();
    assert_eq!(rig.engine.requests().len(), 1);
    assert!(!rig.notes.lock().unwrap().unsaved_audio);
}

/// Nothing typed, nothing copied, nothing in history until the user takes the cancel back.
fn assert_cancelled(rig: &mut Rig) {
    assert_eq!(rig.phase(), Phase::Cancelled);
    assert!(!rig.audio.is_open());
    assert!(rig.desktop.typed().is_empty());
    assert_eq!(rig.desktop.clipboard(), None);
    assert!(rig.history().is_empty());
    assert!(rig.store.unfinished().unwrap().is_empty());
}

#[test]
fn cancel_while_arming_drops_everything() {
    let mut rig = Rig::new();
    rig.press();
    rig.cancel();
    rig.release();
    assert_cancelled(&mut rig);
    assert_eq!(rig.core.bar, BarState::Idle);
}

#[test]
fn a_cancelled_second_or_more_can_be_taken_back() {
    let mut rig = talking();
    rig.cancel();
    rig.release();
    assert_cancelled(&mut rig);
    let id = rig.cancelled();

    rig.command(Command::UndoCancel(id.clone())).unwrap();
    assert_eq!(rig.history()[0].id, id);
    assert!(rig.desktop.typed().is_empty());
    assert_eq!(rig.desktop.clipboard(), Some("hello there".into()));
}

#[test]
fn a_cancelled_short_recording_is_dropped() {
    let mut rig = Rig::new();
    rig.press();
    rig.say(limits::CANCEL_KEEP_MS - 20);
    rig.cancel();
    assert_cancelled(&mut rig);
    assert_eq!(rig.core.bar, BarState::Idle);
    assert_eq!(rig.crash().unfinished().unwrap(), []);
}

#[test]
fn the_cancel_key_cancels() {
    let mut rig = talking();
    rig.keys.press(BindingId::Cancel, 0);
    rig.settle();
    assert_cancelled(&mut rig);
}

#[test]
fn cancel_while_finishing() {
    let mut rig = talking();
    rig.core.stop(StopReason::KeyUp);
    assert_eq!(rig.phase(), Phase::Finishing);
    rig.core.command(Command::Cancel).unwrap();
    rig.settle();
    assert_cancelled(&mut rig);
    assert!(rig.engine.requests().is_empty());
    rig.cancelled();
}

/// Releases the key and holds the job that follows at `point`, then cancels.
fn cancel_at(point: &'static str) -> Rig {
    let mut rig = talking();
    rig.let_go();
    let job = rig.stall_job(point);
    rig.core.command(Command::Cancel).unwrap();
    assert_eq!(rig.phase(), Phase::Cancelled);
    job.finish(&mut rig);
    rig
}

#[test]
fn cancel_while_saving_transcribing_cleaning_and_delivering() {
    for point in ["save", "transcribe", "clean", "front"] {
        let mut rig = cancel_at(point);
        assert_cancelled(&mut rig);
        assert!(rig.notes.lock().unwrap().deliveries.is_empty(), "{point}");
        let id = rig.cancelled();
        rig.store.undo_delete(&id).unwrap();
        assert!(rig.history()[0].has_audio, "{point}");
    }
}

#[test]
fn cancel_asks_a_running_engine_to_stop() {
    let rig = cancel_at("transcribe");
    assert_eq!(rig.notes.lock().unwrap().cancels, 1);
}

#[test]
fn cancel_after_the_text_is_on_its_way_says_what_happened() {
    let mut rig = talking();
    rig.let_go();
    let job = rig.stall_job("deliver");
    assert_eq!(rig.phase(), Phase::Delivering);
    rig.core.command(Command::Cancel).unwrap();
    assert_eq!(rig.phase(), Phase::Delivering);
    job.finish(&mut rig);
    assert!(matches!(rig.core.bar, BarState::Typed { .. }));
    assert_eq!(rig.desktop.typed().len(), 1);
}

#[test]
fn a_cancelled_dictation_that_ends_late_changes_nothing_in_the_next() {
    let mut rig = talking();
    rig.let_go();
    let old = rig.stall_job("transcribe");
    rig.cancel();
    rig.press();
    rig.audio.play(&samples::speech_like(500));
    rig.deliver_messages();
    old.finish(&mut rig);
    assert_eq!(rig.phase(), Phase::Listening);
    assert!(rig.audio.is_open());
    rig.release();
    assert_eq!(rig.desktop.typed().len(), 1);
}
