use loosetype_contracts::Modifier;

use super::*;

const BACK: u16 = 0x05;
const FORWARD: u16 = 0x06;
const LEFT_CTRL: u8 = 0b0000_0100;
const RIGHT_CTRL: u8 = 0b0000_1000;
const SHIFT: u8 = 0b0000_0001;

fn buttons(bound: &[(u16, &[Modifier])]) -> Buttons {
    let buttons = Buttons::default();
    buttons.set(bound.iter().copied());
    buttons
}

#[test]
fn only_the_middle_and_side_buttons_are_read() {
    assert_eq!(button(0x207, 0), Some((MIDDLE, true)));
    assert_eq!(button(0x208, 0), Some((MIDDLE, false)));
    assert_eq!(button(0x20B, 1 << 16), Some((BACK, true)));
    assert_eq!(button(0x20C, 2 << 16), Some((FORWARD, false)));
    // Movement, left, right and both wheels.
    for message in [0x200, 0x201, 0x202, 0x204, 0x205, 0x20A, 0x20E] {
        assert_eq!(button(message, 1 << 16), None, "{message:#x}");
    }
}

#[test]
fn the_bound_button_is_kept_from_other_programs_with_its_release() {
    let buttons = buttons(&[(BACK, &[])]);
    assert!(buttons.event(BACK, true, 0));
    assert!(buttons.event(BACK, false, 0));
    assert!(!buttons.event(BACK, false, 0));
    assert!(!buttons.event(FORWARD, true, 0));
    assert!(!buttons.event(FORWARD, false, 0));
}

#[test]
fn other_modifiers_than_the_bound_ones_pass_through() {
    let buttons = buttons(&[(BACK, &[Modifier::Ctrl])]);
    for held in [0, SHIFT, LEFT_CTRL | SHIFT] {
        assert!(!buttons.event(BACK, true, held), "{held:#b}");
        assert!(!buttons.event(BACK, false, held), "{held:#b}");
    }
    assert!(buttons.event(BACK, true, RIGHT_CTRL));
    // The modifier may go first.
    assert!(buttons.event(BACK, false, 0));
}

#[test]
fn the_hook_stays_until_a_kept_press_has_had_its_release() {
    let buttons = buttons(&[(BACK, &[])]);
    assert!(buttons.needs_hook());
    buttons.event(BACK, true, 0);
    buttons.set(std::iter::empty());
    assert!(buttons.needs_hook());
    assert!(buttons.event(BACK, false, 0));
    assert!(!buttons.needs_hook());
}

#[test]
fn a_press_that_passed_keeps_its_release_after_rebinding() {
    let buttons = buttons(&[(FORWARD, &[])]);
    assert!(!buttons.event(BACK, true, 0));
    buttons.set([(BACK, [].as_slice())].into_iter());
    assert!(!buttons.event(BACK, false, 0));
}

#[test]
fn a_release_that_never_came_does_not_take_the_next_one() {
    let buttons = buttons(&[(BACK, &[])]);
    buttons.event(BACK, true, 0);
    assert!(!buttons.event(BACK, true, SHIFT));
    assert!(!buttons.event(BACK, false, SHIFT));
}

#[test]
fn keyboard_keys_are_not_buttons() {
    let buttons = buttons(&[(0xA3, &[])]);
    assert!(!buttons.needs_hook());
    assert!(!buttons.event(0xA3, true, 0));
}
