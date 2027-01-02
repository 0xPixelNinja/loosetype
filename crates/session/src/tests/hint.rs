//! The key used the other way than it is set.

use loosetype_contracts::*;

use super::rig::*;
use crate::hint::{HELD_MS, MOST};
use crate::message::Command;

const DONE: u64 = limits::BAR_DONE_MS as u64;
const ACTION: u64 = limits::BAR_ACTION_MS as u64;
const HOLD_TO_TALK: BarState = BarState::Hint {
    hint: Hint::HoldToTalk,
};

fn set_to(mode: PressMode) -> Rig {
    let mut rig = Rig::new();
    rig.change_settings(|s| s.press_mode = mode);
    rig
}

fn tap(rig: &mut Rig) {
    rig.press();
    rig.advance(80);
    rig.release_now();
    rig.advance(NO_TAP_MS);
}

/// Pressed on and held for so long.
fn hold(rig: &mut Rig, ms: u64) {
    rig.press();
    rig.say(500);
    rig.advance(ms);
    rig.release_now();
}

fn help(rig: &Rig) -> Option<Hint> {
    match rig.core.bar {
        BarState::Listening {
            hint: Some(ListeningHint::Help { hint }),
            ..
        } => Some(hint),
        _ => None,
    }
}

#[test]
fn a_tap_that_said_nothing_is_told_to_hold() {
    for opens in [true, false] {
        let mut rig = Rig::saying("");
        rig.press();
        if opens {
            rig.say(80);
        }
        rig.advance(80);
        rig.release_now();
        rig.advance(1_000);
        assert_eq!(rig.core.bar, HOLD_TO_TALK, "microphone open: {opens}");
        rig.advance(ACTION);
        assert_eq!(rig.core.bar, BarState::Idle);
    }
}

#[test]
fn a_word_said_in_a_tap_is_typed_without_a_hint() {
    let mut rig = Rig::new();
    rig.press();
    rig.say(300);
    rig.advance(300);
    rig.release_now();
    rig.advance(1_000);
    assert_eq!(rig.desktop.typed().len(), 1);
    assert!(!rig.bars().contains(&HOLD_TO_TALK));
}

#[test]
fn a_hold_with_nothing_said_is_told_no_speech() {
    let mut rig = Rig::saying("");
    rig.dictate();
    let code = ErrorCode::NoSpeech;
    assert!(matches!(rig.core.bar, BarState::Failed { code: c, .. } if c == code));
}

#[test]
fn a_tap_does_not_take_away_an_undo() {
    let mut rig = Rig::new();
    rig.press();
    rig.say(1_500);
    rig.cancel();
    rig.release_now();
    let offer = rig.core.bar.clone();
    rig.cancelled();
    tap(&mut rig);
    assert_eq!(rig.core.bar, offer);
}

#[test]
fn a_hold_in_press_mode_goes_on_and_says_so() {
    let mut rig = set_to(PressMode::Toggle);
    hold(&mut rig, HELD_MS);
    assert_eq!(help(&rig), Some(Hint::StillListening));
    assert!(rig.audio.is_open());
    rig.advance(ACTION);
    assert_eq!(help(&rig), None);
    assert!(rig.audio.is_open());
    rig.press();
    assert!(!rig.audio.is_open());
    assert_eq!(rig.desktop.typed().len(), 1);
}

#[test]
fn a_slow_press_in_press_mode_is_no_hold() {
    let mut rig = set_to(PressMode::Toggle);
    hold(&mut rig, HELD_MS - 1);
    assert_eq!(help(&rig), None);
    assert!(rig.audio.is_open());
}

#[test]
fn a_hold_turned_into_listening_on_the_bar_gives_no_hint() {
    let mut rig = Rig::new();
    rig.press();
    rig.say(500);
    rig.command(Command::KeepListening).unwrap();
    rig.advance(HELD_MS);
    rig.release_now();
    assert_eq!(help(&rig), None);
}

#[test]
fn the_new_way_is_confirmed_for_a_moment() {
    let mut rig = Rig::new();
    tap(&mut rig);
    rig.change_settings(|s| s.press_mode = PressMode::Toggle);
    let hint = Hint::NowPress;
    assert_eq!(rig.core.bar, BarState::Hint { hint });
    rig.advance(DONE);
    assert_eq!(rig.core.bar, BarState::Idle);

    let mut rig = set_to(PressMode::Toggle);
    hold(&mut rig, HELD_MS);
    rig.change_settings(|s| s.press_mode = PressMode::Hold);
    assert_eq!(help(&rig), Some(Hint::NowHold));
    rig.advance(DONE);
    assert_eq!(help(&rig), None);
    assert!(rig.audio.is_open());
}

#[test]
fn a_mode_changed_with_no_hint_in_sight_is_not_confirmed() {
    let mut rig = set_to(PressMode::Toggle);
    assert!(rig.bars().is_empty());
}

#[test]
fn who_ignores_it_is_left_alone() {
    let mut rig = Rig::new();
    for _ in 0..MOST {
        tap(&mut rig);
        assert_eq!(rig.core.bar, HOLD_TO_TALK);
        rig.advance(ACTION);
    }
    tap(&mut rig);
    assert_eq!(rig.core.bar, BarState::Idle);
    rig.change_settings(|s| s.press_mode = PressMode::Toggle);
    hold(&mut rig, HELD_MS);
    assert_eq!(help(&rig), None);
}

#[test]
fn nobody_who_took_it_up_gets_another() {
    let mut rig = Rig::new();
    rig.change_settings(|s| s.key_hints = false);
    tap(&mut rig);
    assert_eq!(rig.core.bar, BarState::Idle);
}
