//! When the sounds play.

use loosetype_contracts::*;

use super::rig::*;
use crate::message::Command;

const QUIET: u64 = limits::OTHER_KEY_CANCEL_MS as u64;

fn button() -> Command {
    Command::Start {
        press_to_stop: true,
    }
}

#[test]
fn a_dictation_sounds_at_its_start_and_its_end() {
    let mut rig = Rig::new();
    rig.command(button()).unwrap();
    assert!(rig.sounds.played().is_empty(), "no samples yet");
    rig.say(500);
    assert_eq!(rig.sounds.played(), [Cue::Started]);
    rig.command(Command::Stop).unwrap();
    assert_eq!(rig.sounds.played(), [Cue::Started, Cue::Stopped]);
}

#[test]
fn a_lone_modifier_stays_silent_until_it_cannot_be_a_shortcut() {
    let mut rig = Rig::new();
    rig.press();
    rig.say(500);
    rig.advance(QUIET);
    assert!(rig.sounds.played().is_empty());
    rig.advance(TICK_MS);
    assert_eq!(rig.sounds.played(), [Cue::Started]);
    rig.release();
    assert_eq!(rig.sounds.played(), [Cue::Started, Cue::Stopped]);
}

#[test]
fn a_normal_shortcut_makes_no_sound() {
    let mut rig = Rig::new();
    rig.press();
    rig.say(100);
    rig.keys.press_other(rig.clock.mono_ms());
    rig.settle();
    rig.release();
    rig.advance(QUIET * 2);
    assert!(rig.sounds.played().is_empty());
}

#[test]
fn a_recording_that_ends_before_the_start_sound_has_no_end_sound() {
    let mut rig = Rig::new();
    rig.dictate();
    assert!(rig.sounds.played().is_empty());
}

#[test]
fn another_kind_of_shortcut_sounds_at_once() {
    let mut rig = Rig::new();
    rig.change_settings(|s| s.shortcut = Shortcut::new([Modifier::Alt], "Space"));
    rig.press();
    rig.say(100);
    assert_eq!(rig.sounds.played(), [Cue::Started]);
}

#[test]
fn sounds_turned_off_are_not_played() {
    let mut rig = Rig::new();
    rig.change_settings(|s| s.sounds = false);
    rig.command(button()).unwrap();
    rig.say(500);
    rig.command(Command::Stop).unwrap();
    assert!(rig.sounds.played().is_empty());
}

#[test]
fn neither_a_cancel_nor_a_password_field_sounds_an_end() {
    let mut rig = Rig::new();
    rig.command(button()).unwrap();
    rig.say(1_000);
    rig.cancel();
    assert_eq!(rig.sounds.played(), [Cue::Started]);

    let mut rig = Rig::new();
    rig.command(button()).unwrap();
    rig.say(1_000);
    rig.advance(crate::capture::LOOK_EVERY_MS);
    rig.desktop.focus(Target {
        password: Known::Yes,
        ..loosetype_testkit::FakeDesktop::window(1)
    });
    rig.advance(crate::capture::LOOK_EVERY_MS);
    assert!(!rig.audio.is_open());
    assert_eq!(rig.sounds.played(), [Cue::Started]);
}
