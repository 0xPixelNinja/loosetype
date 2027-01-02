//! A new recording while earlier ones are processed.

use loosetype_contracts::*;
use loosetype_testkit::*;

use super::rig::*;
use crate::capture::FINISHING_DEADLINE_MS;
use crate::message::{Command, Msg};

const SECOND: usize = limits::SAMPLE_RATE as usize;

/// One second of talk, let go, and its recognition held up.
fn held_up() -> (Rig, Stalled) {
    let mut rig = Rig::new();
    rig.press();
    rig.say(1_000);
    rig.let_go();
    let job = rig.stall_job("transcribe");
    (rig, job)
}

/// A dictation while a job is stalled: nothing else may run.
fn talk(rig: &mut Rig, ms: u32) {
    rig.keys.press(BindingId::Dictate, rig.clock.mono_ms());
    rig.deliver_messages();
    rig.audio.play(&samples::speech_like(ms));
    rig.deliver_messages();
    // The field in front, and the engine.
    rig.run_job();
    rig.run_job();
    rig.let_go();
}

#[test]
fn a_press_while_processing_records_and_delivers_in_spoken_order() {
    let (mut rig, first) = held_up();
    talk(&mut rig, 500);
    assert_eq!(rig.phase(), Phase::Finishing);
    rig.run_job();
    assert_eq!(rig.phase(), Phase::Transcribing);
    assert_eq!(rig.history().len(), 2, "both on disk");
    assert!(rig.notes.lock().unwrap().deliveries.is_empty());

    first.finish(&mut rig);
    assert_eq!(rig.notes.lock().unwrap().transcribed, [SECOND, SECOND / 2]);
    assert_eq!(rig.desktop.typed().len(), 2);
    assert_eq!(rig.phase(), Phase::Idle);
}

#[test]
fn the_bar_stays_with_the_recording_while_an_earlier_result_arrives() {
    let (mut rig, first) = held_up();
    rig.core.settings.press_mode = PressMode::Toggle;
    rig.keys.press(BindingId::Dictate, 0);
    rig.deliver_messages();
    rig.audio.play(&samples::speech_like(500));
    rig.deliver_messages();
    rig.run_job();
    first.finish(&mut rig);
    assert_eq!(rig.desktop.typed().len(), 1);
    assert!(matches!(rig.core.bar, BarState::Listening { .. }));
    assert_eq!(rig.phase(), Phase::Listening);
}

#[test]
fn a_result_gives_way_to_working_while_more_wait() {
    let (mut rig, first) = held_up();
    talk(&mut rig, 500);
    rig.run_job();
    first.release_and_join();
    rig.deliver_messages();
    // The delivery of the first, and no more.
    rig.run_job();
    assert!(matches!(rig.core.bar, BarState::Typed { .. }));
    rig.clock.advance(u64::from(limits::BAR_DONE_MS));
    rig.core.tick();
    assert_eq!(rig.core.bar, BarState::Working);
}

#[test]
fn no_more_than_the_limit_wait() {
    let (mut rig, first) = held_up();
    for _ in 1..limits::MAX_WAITING {
        talk(&mut rig, 500);
        rig.run_job();
    }
    rig.keys.press(BindingId::Dictate, 0);
    rig.deliver_messages();
    assert_eq!(rig.core.bar, BarState::Busy);
    assert!(!rig.audio.is_open());
    let start = Command::Start {
        press_to_stop: true,
    };
    let retry = Command::Retry {
        id: "any".into(),
        language: None,
    };
    for command in [start, retry, Command::UndoCancel("any".into())] {
        assert_eq!(rig.core.command(command).unwrap_err().code, ErrorCode::Busy);
    }
    rig.clock.advance(u64::from(limits::BAR_DONE_MS));
    rig.core.tick();
    assert_eq!(rig.core.bar, BarState::Working);
    first.finish(&mut rig);
    assert_eq!(rig.desktop.typed().len(), limits::MAX_WAITING);
}

#[test]
fn a_cancel_takes_the_recording_before_the_ones_processed() {
    let (mut rig, first) = held_up();
    rig.keys.press(BindingId::Dictate, 0);
    rig.deliver_messages();
    rig.audio.play(&samples::speech_like(500));
    rig.deliver_messages();
    rig.core.command(Command::Cancel).unwrap();
    assert_eq!(rig.core.bar, BarState::Working);
    assert!(!rig.audio.is_open());
    first.finish(&mut rig);
    assert_eq!(rig.desktop.typed().len(), 1);
    assert_eq!(rig.history().len(), 1);
}

#[test]
fn a_cancel_then_takes_the_newest_being_processed() {
    let (mut rig, first) = held_up();
    talk(&mut rig, 1_500);
    rig.run_job();
    rig.core.command(Command::Cancel).unwrap();
    rig.run_job();
    rig.cancelled();
    first.finish(&mut rig);
    assert_eq!(rig.notes.lock().unwrap().transcribed, [SECOND]);
    assert_eq!(rig.history().len(), 1);
    assert_eq!(rig.notes.lock().unwrap().cancels, 0);
}

#[test]
fn a_new_recording_does_not_lose_the_tail_of_the_one_before() {
    let mut rig = Rig::new();
    rig.press();
    rig.say(1_000);
    // The release is handled, its last audio event is not.
    rig.core.handle(Msg::Key(HotkeyEvent::Released {
        id: BindingId::Dictate,
        at_ms: NO_TAP_MS,
    }));
    rig.core.handle(Msg::Key(HotkeyEvent::Pressed {
        id: BindingId::Dictate,
        at_ms: NO_TAP_MS,
    }));
    rig.clock.advance(FINISHING_DEADLINE_MS);
    rig.core.tick();
    assert!(
        rig.audio.is_open(),
        "the new recording keeps the microphone"
    );
    rig.settle();
    assert_eq!(rig.history()[0].duration_ms, 1_000);
}
