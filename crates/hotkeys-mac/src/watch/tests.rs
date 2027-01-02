use super::*;

const RIGHT_COMMAND: u16 = 0x36;
const LEFT_COMMAND: u16 = 0x37;
const LEFT_SHIFT: u16 = 0x38;
const COMMAND: u64 = 0x10_0000;
const RIGHT: u64 = COMMAND | 0x10;
const LEFT: u64 = COMMAND | 0x08;
const SHIFT: u64 = 0x2_0000 | 0x02;

fn tracker(key: &str) -> Tracker {
    Tracker::new(Watch::of(&Shortcut::new([], key)).unwrap())
}

fn modifier(tracker: &mut Tracker, code: u16, flags: u64) -> Option<Signal> {
    let answer = tracker.handle(Input::Modifier { code, flags });
    assert!(!answer.keep, "a modifier always reaches other programs");
    answer.signal
}

fn button(tracker: &mut Tracker, number: i64, down: bool, flags: u64) -> Answer {
    tracker.handle(Input::Button {
        number,
        down,
        flags,
    })
}

#[test]
fn a_modifier_is_held_until_its_own_side_is_let_go() {
    let mut command = tracker("MetaRight");
    assert_eq!(modifier(&mut command, LEFT_COMMAND, LEFT), None);
    assert_eq!(modifier(&mut command, LEFT_COMMAND, 0), None);
    assert_eq!(
        modifier(&mut command, RIGHT_COMMAND, RIGHT),
        Some(Signal::Down)
    );
    assert_eq!(
        modifier(&mut command, LEFT_COMMAND, RIGHT | LEFT),
        Some(Signal::OtherKey)
    );
    assert_eq!(
        modifier(&mut command, RIGHT_COMMAND, LEFT),
        Some(Signal::Up)
    );
}

#[test]
fn a_keyboard_without_side_bits_still_works() {
    let mut command = tracker("MetaRight");
    assert_eq!(
        modifier(&mut command, RIGHT_COMMAND, COMMAND),
        Some(Signal::Down)
    );
    assert_eq!(modifier(&mut command, RIGHT_COMMAND, 0), Some(Signal::Up));
}

#[test]
fn a_modifier_pressed_into_a_shortcut_does_not_start() {
    let mut command = tracker("MetaRight");
    assert_eq!(modifier(&mut command, LEFT_SHIFT, SHIFT), None);
    assert_eq!(modifier(&mut command, RIGHT_COMMAND, SHIFT | RIGHT), None);
    assert_eq!(modifier(&mut command, RIGHT_COMMAND, SHIFT), None);
    assert_eq!(modifier(&mut command, RIGHT_COMMAND, LEFT | 0x10), None);
}

#[test]
fn another_key_is_reported_once_and_never_kept() {
    let mut command = tracker("MetaRight");
    assert_eq!(command.handle(Input::Key), Answer::default());
    modifier(&mut command, RIGHT_COMMAND, RIGHT);
    let first = command.handle(Input::Key);
    assert_eq!((first.signal, first.keep), (Some(Signal::OtherKey), false));
    assert_eq!(command.handle(Input::Key), Answer::default());
    assert_eq!(modifier(&mut command, LEFT_SHIFT, RIGHT | SHIFT), None);

    modifier(&mut command, RIGHT_COMMAND, 0);
    modifier(&mut command, RIGHT_COMMAND, RIGHT);
    assert_eq!(
        modifier(&mut command, LEFT_SHIFT, RIGHT | SHIFT),
        Some(Signal::OtherKey)
    );
}

#[test]
fn a_kept_button_press_keeps_its_release_and_no_other() {
    let mut back = tracker("MouseBack");
    assert_eq!(button(&mut back, 3, false, 0), Answer::default());
    assert_eq!(button(&mut back, 4, true, 0), Answer::default());
    assert_eq!(button(&mut back, 3, true, COMMAND), Answer::default());
    assert_eq!(button(&mut back, 3, false, COMMAND), Answer::default());

    let down = button(&mut back, 3, true, 0);
    assert_eq!((down.signal, down.keep), (Some(Signal::Down), true));
    let up = button(&mut back, 3, false, SHIFT);
    assert_eq!((up.signal, up.keep), (Some(Signal::Up), true));
}

#[test]
fn a_button_with_modifiers_wants_exactly_them() {
    let shortcut = Shortcut::new([Modifier::Meta], "MouseMiddle");
    let mut middle = Tracker::new(Watch::of(&shortcut).unwrap());
    assert_eq!(button(&mut middle, 2, true, 0), Answer::default());
    assert_eq!(
        button(&mut middle, 2, true, COMMAND | SHIFT),
        Answer::default()
    );
    assert_eq!(
        button(&mut middle, 2, true, COMMAND).signal,
        Some(Signal::Down)
    );
}

#[test]
fn a_second_press_without_a_release_is_a_press_again() {
    let mut command = tracker("MetaRight");
    modifier(&mut command, RIGHT_COMMAND, RIGHT);
    assert_eq!(
        modifier(&mut command, RIGHT_COMMAND, RIGHT),
        Some(Signal::Down)
    );
}

#[test]
fn a_tap_turned_off_loses_only_a_held_key() {
    let mut command = tracker("MetaRight");
    assert_eq!(command.handle(Input::Disabled).signal, None);
    modifier(&mut command, RIGHT_COMMAND, RIGHT);
    assert_eq!(
        command.handle(Input::Disabled).signal,
        Some(Signal::Lost(LostReason::HookRemoved))
    );
    assert_eq!(modifier(&mut command, RIGHT_COMMAND, 0), None);
}

#[test]
fn a_missed_release_is_believed_only_after_the_state_showed_the_press() {
    let mut command = tracker("MetaRight");
    modifier(&mut command, RIGHT_COMMAND, RIGHT);
    for _ in 0..5 {
        assert_eq!(command.look(false), None);
    }
    assert_eq!(command.look(true), None);
    assert_eq!(command.look(false), None);
    assert_eq!(command.look(false), Some(Signal::Up));
    assert_eq!(command.look(false), None);
}

#[test]
fn only_a_lone_modifier_or_a_side_button_is_watched() {
    for shortcut in [
        Shortcut::new([], "Fn"),
        Shortcut::new([], "CapsLock"),
        Shortcut::new([], "Space"),
        Shortcut::new([Modifier::Ctrl], "ShiftLeft"),
        Shortcut::new([Modifier::Ctrl, Modifier::Meta], ""),
    ] {
        assert!(Watch::of(&shortcut).is_none(), "{shortcut:?}");
    }
    assert!(
        !Watch::of(&Shortcut::new([], "AltRight"))
            .unwrap()
            .keeps_events()
    );
    assert!(
        Watch::of(&Shortcut::new([], "MouseForward"))
            .unwrap()
            .keeps_events()
    );
}
