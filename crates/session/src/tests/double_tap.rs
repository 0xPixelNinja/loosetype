//! Two quick presses in "hold while you talk" keep the recording going without the key.

use loosetype_contracts::*;
use loosetype_testkit::*;

use super::rig::*;
use crate::message::Command;

const WINDOW: u64 = limits::DOUBLE_TAP_MS as u64;
const MS: usize = limits::SAMPLE_RATE as usize / 1_000;

fn bound_to(shortcut: Shortcut) -> Rig {
    let mut rig = Rig::new();
    let binding = Binding {
        id: BindingId::Dictate,
        shortcut: shortcut.clone(),
    };
    rig.keys.clone().bind(&[binding]).unwrap();
    rig.change_settings(|s| s.shortcut = shortcut);
    rig
}

fn f9() -> Rig {
    bound_to(Shortcut::new([], "F9"))
}

/// Down and up again within 80 ms.
fn tap(rig: &mut Rig) {
    rig.press();
    rig.advance(80);
    rig.release_now();
}

/// The usual pace: 200 ms from press to press.
fn double_tap(rig: &mut Rig) {
    tap(rig);
    rig.advance(120);
    tap(rig);
}

fn goes_on(rig: &Rig) -> bool {
    matches!(
        rig.core.bar,
        BarState::Listening {
            press_to_stop: true,
            ..
        }
    )
}

fn transcribed(rig: &Rig) -> Vec<usize> {
    rig.notes.lock().unwrap().transcribed.clone()
}

#[test]
fn any_shortcut_tapped_twice_goes_on_until_the_next_press_and_loses_nothing() {
    let shortcuts = [
        Shortcut::new([], "MetaRight"),
        Shortcut::new([Modifier::Ctrl, Modifier::Meta], ""),
        Shortcut::new([Modifier::Alt], "Space"),
        Shortcut::new([], "F9"),
        Shortcut::new([], "MouseBack"),
    ];
    for shortcut in shortcuts {
        let mut rig = bound_to(shortcut);
        rig.press();
        rig.say(80);
        rig.advance(80);
        rig.release_now();
        rig.say(120);
        rig.advance(120);
        rig.press();
        rig.say(80);
        rig.advance(80);
        rig.release_now();
        assert!(goes_on(&rig));
        rig.say(1_000);
        rig.advance(5_000);
        assert_eq!(rig.phase(), Phase::Listening);

        rig.press();
        assert!(!rig.audio.is_open());
        rig.release_now();
        rig.advance(WINDOW);
        assert_eq!(transcribed(&rig), [1_280 * MS]);
        assert_eq!(rig.desktop.typed().len(), 1);
    }
}

#[test]
fn nothing_is_told_between_the_taps() {
    for opens in [true, false] {
        let mut rig = f9();
        rig.press();
        if opens {
            rig.say(40);
        }
        rig.advance(80);
        rig.release_now();
        rig.advance(WINDOW - 80);
        assert!(
            rig.bars()
                .iter()
                .all(|bar| matches!(bar, BarState::Listening { .. }))
        );
        rig.press();
        rig.release_now();
        rig.say(500);
        assert!(goes_on(&rig));
    }
}

#[test]
fn a_single_tap_is_told_when_no_second_one_can_follow() {
    let mut rig = f9();
    tap(&mut rig);
    rig.advance(WINDOW - 80);
    assert_eq!(rig.core.bar, BarState::Idle);
    rig.advance(TICK_MS);
    let hint = Hint::HoldToTalk;
    assert_eq!(rig.core.bar, BarState::Hint { hint });
    assert!(!rig.audio.is_open());

    let mut rig = f9();
    rig.press();
    rig.say(80);
    rig.advance(80);
    rig.release_now();
    rig.advance(WINDOW - 80 + TICK_MS);
    assert!(!rig.audio.is_open());
    assert_eq!(transcribed(&rig), [80 * MS]);
}

#[test]
fn a_hold_longer_than_a_tap_ends_at_its_release() {
    let mut rig = f9();
    rig.press();
    rig.say(400);
    rig.advance(WINDOW + 1);
    rig.release_now();
    assert!(!rig.audio.is_open());
    assert_eq!(rig.desktop.typed().len(), 1);
}

#[test]
fn a_second_press_that_comes_too_late_is_a_new_dictation() {
    let mut rig = f9();
    rig.press();
    rig.say(80);
    rig.clock.advance(80);
    rig.release_now();
    // No tick in between: the press itself has to be seen as late.
    rig.clock.advance(WINDOW - 79);
    rig.press();
    rig.say(500);
    assert!(!goes_on(&rig));
    rig.release();
    assert_eq!(transcribed(&rig), [80 * MS, 500 * MS]);
}

#[test]
fn a_tap_and_then_a_hold_ends_at_the_release() {
    let mut rig = f9();
    tap(&mut rig);
    rig.advance(100);
    rig.press();
    rig.say(1_000);
    rig.advance(1_000);
    assert!(!goes_on(&rig));
    rig.release_now();
    assert!(!rig.audio.is_open());
    assert_eq!(transcribed(&rig), [1_000 * MS]);
}

#[test]
fn a_slow_microphone_still_goes_on() {
    let mut rig = f9();
    double_tap(&mut rig);
    rig.advance(1_000);
    assert_eq!(rig.phase(), Phase::Arming);
    rig.say(500);
    assert!(goes_on(&rig));
}

fn with_other_key(rig: &mut Rig) {
    rig.press();
    rig.say(20);
    rig.advance(40);
    rig.keys.press_other(rig.clock.mono_ms());
    rig.settle();
    rig.release_now();
}

fn assert_as_if_never_pressed(mut rig: Rig) {
    rig.advance(1_000);
    assert!(!rig.audio.is_open());
    assert_eq!(rig.core.bar, BarState::Idle);
    assert!(rig.history().is_empty());
    assert!(rig.sounds.played().is_empty());
    assert!(rig.crash().unfinished().unwrap().is_empty());
}

#[test]
fn two_normal_shortcuts_in_a_row_start_nothing() {
    for shortcut in [
        Shortcut::new([], "ControlRight"),
        Shortcut::new([Modifier::Ctrl, Modifier::Meta], ""),
    ] {
        let mut rig = bound_to(shortcut);
        with_other_key(&mut rig);
        rig.advance(60);
        with_other_key(&mut rig);
        assert_as_if_never_pressed(rig);
    }
}

#[test]
fn a_normal_shortcut_just_before_or_after_a_tap_cancels_the_count() {
    let mut rig = Rig::new();
    tap(&mut rig);
    rig.advance(60);
    with_other_key(&mut rig);
    assert_as_if_never_pressed(rig);

    let mut rig = Rig::new();
    with_other_key(&mut rig);
    rig.advance(60);
    tap(&mut rig);
    rig.say(20);
    rig.advance(WINDOW);
    assert!(!rig.audio.is_open());
}

#[test]
fn a_missed_release_of_either_tap_changes_nothing() {
    let mut rig = f9();
    rig.press();
    rig.say(20);
    rig.keys.release_unseen(BindingId::Dictate);
    rig.advance(TICK_MS);
    assert!(rig.audio.is_open());
    rig.press();
    rig.keys.release_unseen(BindingId::Dictate);
    rig.advance(1_000);
    assert!(goes_on(&rig));

    // The second press comes before anyone could notice.
    let mut rig = f9();
    rig.press();
    rig.keys.release_unseen(BindingId::Dictate);
    rig.clock.advance(200);
    tap(&mut rig);
    rig.say(20);
    rig.advance(1_000);
    assert!(goes_on(&rig));
}

#[test]
fn a_third_quick_press_stops() {
    let mut rig = f9();
    double_tap(&mut rig);
    rig.say(500);
    tap(&mut rig);
    rig.advance(1_000);
    assert!(!rig.audio.is_open());
    assert_eq!(rig.desktop.typed().len(), 1);
}

#[test]
fn escape_cancels_and_offers_an_undo() {
    let mut rig = f9();
    double_tap(&mut rig);
    rig.say(1_500);
    rig.keys.press(BindingId::Cancel, rig.clock.mono_ms());
    rig.settle();
    assert!(!rig.audio.is_open());
    rig.cancelled();

    let mut rig = f9();
    tap(&mut rig);
    rig.keys.press(BindingId::Cancel, rig.clock.mono_ms());
    rig.advance(1_000);
    assert!(rig.bars().is_empty());
    assert!(!rig.audio.is_open());
}

#[test]
fn a_lost_shortcut_sleep_or_a_lock_ends_it_and_keeps_what_was_said() {
    for reason in [
        LostReason::HookRemoved,
        LostReason::Sleep,
        LostReason::InputDesktopUnavailable,
    ] {
        for taps in [tap, double_tap] {
            let mut rig = f9();
            taps(&mut rig);
            rig.say(500);
            rig.keys.lose(reason);
            rig.settle();
            assert!(!rig.audio.is_open());
            assert_eq!(transcribed(&rig), [500 * MS]);
        }
    }
}

#[test]
fn it_ends_at_the_time_limit() {
    let mut rig = f9();
    double_tap(&mut rig);
    rig.say(500);
    rig.clock.advance(u64::from(limits::MAX_DICTATION_MS) - 1);
    rig.settle();
    assert!(goes_on(&rig));
    rig.advance(1);
    assert!(!rig.audio.is_open());
    assert_eq!(rig.desktop.typed().len(), 1);
}

#[test]
fn quitting_between_or_after_the_taps_keeps_the_recording() {
    for taps in [tap, double_tap] {
        let mut rig = f9();
        taps(&mut rig);
        rig.say(1_000);
        let (sender, messages) = unbounded();
        drop(sender);
        rig.core.quit(&messages);
        while let Some(job) = rig.jobs.next_job() {
            job();
        }
        assert!(!rig.audio.is_open());
        assert!(rig.desktop.typed().is_empty());
        assert_eq!(rig.crash().unfinished().unwrap().len(), 1);
    }
}

#[test]
fn an_earlier_dictation_is_typed_once_the_taps_are_over() {
    let mut rig = f9();
    rig.press();
    rig.say(1_000);
    rig.let_go();
    rig.keys.press(BindingId::Dictate, rig.clock.mono_ms());
    rig.deliver_messages();
    rig.say(20);
    rig.advance(80);
    rig.release_now();
    rig.advance(100);
    assert!(rig.desktop.typed().is_empty(), "typed between the taps");
    rig.press();
    assert!(rig.desktop.typed().is_empty(), "typed into a held key");
    rig.release_now();
    assert_eq!(rig.desktop.typed().len(), 1);
    assert!(goes_on(&rig));
}

#[test]
fn without_a_microphone_it_says_so() {
    let refusals: [fn(&FakeAudio, ErrorCode); 2] = [FakeAudio::fail_next, FakeAudio::fail_opening];
    for refuse in refusals {
        let mut rig = f9();
        refuse(&rig.audio, ErrorCode::MicrophoneMissing);
        tap(&mut rig);
        assert_eq!(rig.core.bar, BarState::NoMicrophone);
        refuse(&rig.audio, ErrorCode::MicrophoneMissing);
        rig.advance(120);
        tap(&mut rig);
        rig.advance(1_000);
        assert_eq!(rig.core.bar, BarState::NoMicrophone);
        assert!(rig.core.dictations.is_empty());
    }
}

#[test]
fn it_sounds_once_at_the_start_and_once_at_the_end() {
    for shortcut in [
        Shortcut::new([], "F9"),
        Shortcut::new([], "ControlRight"),
        Shortcut::new([Modifier::Ctrl, Modifier::Meta], ""),
    ] {
        let mut rig = bound_to(shortcut);
        rig.press();
        rig.say(20);
        rig.advance(80);
        rig.release_now();
        rig.advance(120);
        tap(&mut rig);
        rig.advance(QUIET);
        assert_eq!(rig.sounds.played(), [Cue::Started]);
        rig.press();
        assert_eq!(rig.sounds.played(), [Cue::Started, Cue::Stopped]);
    }
}

#[test]
fn a_microphone_that_opens_after_a_tap_waits_with_its_sound() {
    let mut rig = f9();
    tap(&mut rig);
    rig.say(20);
    assert!(rig.sounds.played().is_empty());
    rig.advance(1_000);
    assert!(rig.sounds.played().is_empty(), "a single tap");

    let mut rig = f9();
    tap(&mut rig);
    rig.say(20);
    rig.press();
    assert_eq!(rig.sounds.played(), [Cue::Started]);
}

#[test]
fn the_buttons_work_between_the_taps() {
    let mut rig = f9();
    tap(&mut rig);
    rig.say(500);
    rig.command(Command::KeepListening).unwrap();
    rig.advance(1_000);
    assert!(goes_on(&rig));

    let mut rig = f9();
    tap(&mut rig);
    rig.say(500);
    rig.command(Command::Stop).unwrap();
    assert!(!rig.audio.is_open());
}

#[test]
fn press_on_press_off_stops_at_a_quick_second_press() {
    let mut rig = f9();
    rig.change_settings(|s| s.press_mode = PressMode::Toggle);
    rig.press();
    rig.say(200);
    rig.release_now();
    assert!(goes_on(&rig));
    rig.advance(200);
    rig.press();
    assert!(!rig.audio.is_open());
    assert_eq!(rig.desktop.typed().len(), 1);
}

const QUIET: u64 = crate::capture::QUIET_MS + TICK_MS;
