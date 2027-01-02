use loosetype_contracts::{BindingId, HotkeyEvent, LostReason, Modifier};

use super::*;

const DICTATE: BindingId = BindingId::Dictate;
const CANCEL: BindingId = BindingId::Cancel;
const RCTRL: u16 = 0xA3;
const LCTRL: u16 = 0xA2;
const SPACE: u16 = 0x20;
const ESCAPE: u16 = 0x1B;

fn bound(id: BindingId, vk: u16, modifiers: &[Modifier], listen_only: bool) -> Bound {
    Bound {
        id,
        vk,
        modifiers: modifiers.to_vec(),
        listen_only,
        modifiers_only: listen_only && modifiers.is_empty() && vk != ESCAPE,
    }
}

fn tracker(bindings: Vec<Bound>) -> Tracker {
    let mut tracker = Tracker::default();
    tracker.set(bindings, |_| false);
    tracker
}

fn right_ctrl() -> Tracker {
    tracker(vec![
        bound(DICTATE, RCTRL, &[], true),
        bound(CANCEL, ESCAPE, &[], true),
    ])
}

fn ctrl_space() -> Tracker {
    tracker(vec![bound(DICTATE, SPACE, &[Modifier::Ctrl], false)])
}

fn event(vk: u16, down: bool, modifiers: &[u16]) -> KeyEvent {
    KeyEvent {
        vk,
        down,
        injected: false,
        swallowed: false,
        modifiers: modifiers.iter().fold(0, |set, k| set | modifier_bit(*k)),
        at_ms: 5,
    }
}

fn pressed(id: BindingId) -> Vec<HotkeyEvent> {
    vec![HotkeyEvent::Pressed { id, at_ms: 5 }]
}

fn released(id: BindingId) -> Vec<HotkeyEvent> {
    vec![HotkeyEvent::Released { id, at_ms: 5 }]
}

fn lost(reason: LostReason) -> Change {
    Change::Lost(HotkeyEvent::Lost { reason })
}

#[test]
fn a_held_key_is_pressed_and_released_once() {
    let mut keys = right_ctrl();
    assert_eq!(keys.key(event(RCTRL, true, &[])), pressed(DICTATE));
    assert_eq!(keys.key(event(RCTRL, true, &[RCTRL])), []);
    assert_eq!(keys.key(event(RCTRL, false, &[RCTRL])), released(DICTATE));
    assert_eq!(keys.key(event(RCTRL, false, &[])), []);
}

#[test]
fn only_bound_keys_are_kept() {
    let mut keys = right_ctrl();
    assert_eq!(keys.key(event(0x41, true, &[])), []);
    assert_eq!(keys.watched().collect::<Vec<_>>(), [ESCAPE, RCTRL]);
}

#[test]
fn a_registered_shortcut_wants_exactly_its_modifiers() {
    let mut keys = ctrl_space();
    assert_eq!(keys.key(event(SPACE, true, &[])), []);
    keys.key(event(SPACE, false, &[]));
    assert_eq!(keys.key(event(SPACE, true, &[LCTRL, 0xA0])), []);
    keys.key(event(SPACE, false, &[]));
    assert_eq!(keys.key(event(SPACE, true, &[RCTRL])), pressed(DICTATE));
}

#[test]
fn a_modifier_pressed_after_the_key_does_not_start_anything() {
    let mut keys = ctrl_space();
    keys.key(event(SPACE, true, &[]));
    keys.key(event(LCTRL, true, &[]));
    assert_eq!(keys.key(event(SPACE, true, &[LCTRL])), []);
}

#[test]
fn letting_go_of_a_modifier_releases_once() {
    let mut keys = ctrl_space();
    keys.key(event(LCTRL, true, &[]));
    keys.key(event(SPACE, true, &[LCTRL]));
    assert_eq!(keys.key(event(LCTRL, false, &[LCTRL])), released(DICTATE));
    assert_eq!(keys.key(event(SPACE, false, &[])), []);
}

#[test]
fn the_other_side_of_a_modifier_keeps_the_shortcut_down() {
    let mut keys = ctrl_space();
    keys.key(event(SPACE, true, &[LCTRL]));
    assert_eq!(keys.key(event(LCTRL, false, &[LCTRL, RCTRL])), []);
    assert_eq!(keys.key(event(RCTRL, false, &[RCTRL])), released(DICTATE));
}

#[test]
fn a_modifier_chord_needs_the_modifier_first() {
    let mut keys = tracker(vec![bound(DICTATE, 0x5B, &[Modifier::Ctrl], true)]);
    assert_eq!(keys.key(event(0x5B, true, &[])), []);
    keys.key(event(0x5B, false, &[]));
    assert_eq!(keys.key(event(0x5B, true, &[LCTRL])), pressed(DICTATE));
}

#[test]
fn injected_keys_and_the_altgr_ctrl_are_ignored() {
    let mut keys = tracker(vec![bound(DICTATE, LCTRL, &[], true)]);
    let injected = KeyEvent {
        injected: true,
        ..event(LCTRL, true, &[])
    };
    assert_eq!(keys.key(injected), []);
    assert!(!keys.poll(&[(LCTRL, true)], 0));
    assert!(!keys.poll(&[(LCTRL, true)], 10_000));
    assert_eq!(keys.is_down(DICTATE, |_| true), Some(false));
    assert!(!keys.busy(|_| true));
}

#[test]
fn an_injected_press_is_not_missed_when_its_event_comes_before_the_state() {
    let mut keys = right_ctrl();
    keys.key(KeyEvent {
        injected: true,
        ..event(RCTRL, true, &[])
    });
    assert!(!keys.poll(&[(RCTRL, false)], 0));
    assert!(!keys.poll(&[(RCTRL, true)], 25));
    assert!(!keys.poll(&[(RCTRL, true)], 1_000));
}

#[test]
fn a_release_the_hook_did_not_see_is_noticed_within_the_limit() {
    let mut keys = right_ctrl();
    keys.key(event(RCTRL, true, &[]));
    assert!(!keys.poll(&[(RCTRL, true)], 0));
    assert!(!keys.poll(&[(RCTRL, false)], 100));
    assert!(keys.poll(&[(RCTRL, false)], 100 + HOOK_GRACE_MS));
}

#[test]
fn a_press_the_hook_did_not_see_is_noticed() {
    let mut keys = right_ctrl();
    assert!(!keys.poll(&[(RCTRL, true)], 0));
    assert!(keys.poll(&[(RCTRL, true)], HOOK_GRACE_MS));
}

#[test]
fn a_late_event_is_not_a_removed_hook() {
    let mut keys = right_ctrl();
    assert!(!keys.poll(&[(RCTRL, true)], 0));
    keys.key(event(RCTRL, true, &[]));
    assert!(!keys.poll(&[(RCTRL, true)], 1_000));
}

/// Another program's slow hook keeps the key state behind the events.
#[test]
fn a_press_counts_before_the_key_state_shows_it() {
    let up = |_| false;
    let mut keys = right_ctrl();
    keys.key(event(RCTRL, true, &[]));
    assert_eq!(keys.is_down(DICTATE, up), Some(true));
    keys.key(event(RCTRL, false, &[]));
    assert_eq!(keys.is_down(DICTATE, up), Some(false));

    let mut keys = ctrl_win();
    keys.key(event(LCTRL, true, &[]));
    keys.key(event(LWIN, true, &[LCTRL]));
    assert_eq!(keys.is_down(DICTATE, |vk| vk == LCTRL), Some(true));
    keys.key(event(LCTRL, false, &[LCTRL, LWIN]));
    assert_eq!(keys.is_down(DICTATE, |vk| vk == LWIN), Some(false));

    let mut keys = back_button(&[Modifier::Ctrl]);
    keys.key(event(LCTRL, true, &[]));
    let back = KeyEvent {
        modifiers: modifier_bit(LCTRL),
        ..kept(true)
    };
    assert_eq!(keys.key(back), pressed(DICTATE));
    assert_eq!(keys.is_down(DICTATE, up), None);
}

#[test]
fn a_slow_hook_of_another_program_is_not_a_removed_one() {
    let mut keys = right_ctrl();
    keys.key(event(RCTRL, true, &[]));
    assert!(!keys.poll(&[(RCTRL, false)], 0));
    assert!(!keys.poll(&[(RCTRL, false)], 300));
    assert!(!keys.poll(&[(RCTRL, true)], 325));
    keys.key(event(RCTRL, false, &[RCTRL]));
    assert!(!keys.poll(&[(RCTRL, true)], 2_000));
    assert!(!keys.poll(&[(RCTRL, true)], 2_300));
    assert!(!keys.poll(&[(RCTRL, false)], 2_325));
    assert!(!keys.unsettled());
}

/// Such as the `Ctrl` of our own paste.
#[test]
fn an_injected_release_behind_a_slow_hook_is_not_a_missed_press() {
    let mut keys = ctrl_win();
    let paste = |down| KeyEvent {
        injected: true,
        ..event(LCTRL, down, &[])
    };
    keys.key(paste(true));
    assert!(!keys.poll(&[(LCTRL, true)], 150));
    keys.key(paste(false));
    assert!(!keys.poll(&[(LCTRL, true)], 200));
    assert!(!keys.poll(&[(LCTRL, true)], 350));
    assert!(!keys.poll(&[(LCTRL, false)], 375));
    assert!(!keys.unsettled());
}

#[test]
fn a_release_lost_behind_a_slow_hook_is_noticed() {
    let mut keys = right_ctrl();
    keys.key(event(RCTRL, true, &[]));
    assert!(!keys.poll(&[(RCTRL, false)], 0));
    assert!(!keys.poll(&[(RCTRL, true)], 300));
    assert!(!keys.poll(&[(RCTRL, false)], 1_000));
    assert!(keys.poll(&[(RCTRL, false)], 1_000 + HOOK_GRACE_MS));

    let mut keys = right_ctrl();
    keys.key(event(RCTRL, true, &[]));
    assert!(!keys.poll(&[(RCTRL, false)], 0));
    assert!(keys.poll(&[(RCTRL, false)], SLOW_HOOK_MS));
}

#[test]
fn losing_the_desktop_ends_the_press_and_reports_it_once() {
    let mut keys = right_ctrl();
    keys.key(event(RCTRL, true, &[]));
    assert_eq!(
        keys.desktop(false),
        lost(LostReason::InputDesktopUnavailable)
    );
    assert_eq!(keys.desktop(false), Change::Nothing);
    assert_eq!(keys.key(event(RCTRL, false, &[])), []);
    assert_eq!(keys.is_down(DICTATE, |_| false), None);
    assert!(!keys.poll(&[(RCTRL, false)], 10_000));
    assert_eq!(keys.desktop(true), Change::Back);
    keys.resync(|_| false);
    assert_eq!(keys.key(event(RCTRL, true, &[])), pressed(DICTATE));
}

#[test]
fn sleep_ends_the_press_and_waking_installs_again() {
    let mut keys = right_ctrl();
    keys.key(event(RCTRL, true, &[]));
    assert_eq!(keys.suspend(), lost(LostReason::Sleep));
    assert_eq!(keys.suspend(), Change::Nothing);
    assert_eq!(keys.resume(), Change::Back);
    assert!(!keys.busy(|_| false));
}

#[test]
fn a_key_held_through_a_reinstall_is_not_pressed_again() {
    let mut keys = right_ctrl();
    keys.resync(|vk| vk == RCTRL);
    assert_eq!(keys.key(event(RCTRL, true, &[RCTRL])), []);
}

#[test]
fn busy_and_down_follow_the_bound_keys() {
    let keys = ctrl_space();
    assert!(!keys.busy(|vk| vk == LCTRL));
    assert!(keys.busy(|vk| vk == SPACE));
    assert_eq!(keys.is_down(DICTATE, |vk| vk == SPACE), Some(false));
    assert_eq!(
        keys.is_down(DICTATE, |vk| vk == SPACE || vk == RCTRL),
        Some(true)
    );
    assert_eq!(keys.is_down(CANCEL, |_| true), None);
}

const OTHER: Option<HotkeyEvent> = Some(HotkeyEvent::OtherKey { at_ms: 9 });

#[test]
fn another_key_during_a_lone_modifier_is_reported_once_for_each_hold() {
    let mut keys = right_ctrl();
    assert_eq!(keys.other_key(9), None);
    keys.key(event(RCTRL, true, &[]));
    assert_eq!(keys.other_key(9), OTHER);
    assert_eq!(keys.other_key(9), None);
    keys.key(event(RCTRL, false, &[RCTRL]));
    assert_eq!(keys.other_key(9), None);
    keys.key(event(RCTRL, true, &[]));
    assert_eq!(keys.other_key(9), OTHER);
}

#[test]
fn a_bound_key_cancels_and_is_not_another_key() {
    let mut keys = right_ctrl();
    keys.key(event(RCTRL, true, &[]));
    assert_eq!(keys.key(event(ESCAPE, true, &[RCTRL])), pressed(CANCEL));
    assert_eq!(keys.other_key(9), OTHER);
}

#[test]
fn a_shortcut_with_a_normal_key_reports_no_other_key() {
    let mut keys = ctrl_space();
    keys.key(event(SPACE, true, &[LCTRL]));
    assert_eq!(keys.other_key(9), None);
}

#[test]
fn the_hook_looks_for_other_keys_only_around_modifiers_only() {
    assert_eq!(right_ctrl().modifiers_only().collect::<Vec<_>>(), [RCTRL]);
    assert_eq!(ctrl_space().modifiers_only().count(), 0);
}

#[test]
fn the_cancel_key_is_swallowed_only_while_dictation_is_held() {
    let mut keys = right_ctrl();
    assert_eq!(keys.swallow(), None);
    keys.key(event(ESCAPE, true, &[]));
    assert_eq!(keys.swallow(), None);
    keys.key(event(ESCAPE, false, &[]));
    keys.key(event(RCTRL, true, &[]));
    assert_eq!(keys.swallow(), Some(ESCAPE));
    keys.key(event(RCTRL, false, &[RCTRL]));
    assert_eq!(keys.swallow(), None);
}

#[test]
fn a_swallowed_key_is_not_a_missed_event() {
    let mut keys = right_ctrl();
    let escape = |down| KeyEvent {
        swallowed: true,
        ..event(ESCAPE, down, &[])
    };
    assert_eq!(keys.key(escape(true)), pressed(CANCEL));
    assert!(!keys.poll(&[(ESCAPE, false)], 0));
    assert!(!keys.poll(&[(ESCAPE, false)], 10_000));
    assert_eq!(keys.is_down(CANCEL, |_| false), None);
    assert!(keys.busy(|_| false));
    assert_eq!(keys.key(escape(false)), released(CANCEL));
    assert!(!keys.busy(|_| false));
}

#[test]
fn the_state_is_checked_often_only_while_something_is_open() {
    let mut keys = right_ctrl();
    assert!(!keys.unsettled());
    keys.poll(&[(RCTRL, true)], 0);
    assert!(keys.unsettled());
    keys.key(event(RCTRL, true, &[]));
    assert!(keys.unsettled());
    keys.key(event(RCTRL, false, &[RCTRL]));
    assert!(!keys.unsettled());
}

const BACK: u16 = 0x05;
const LSHIFT: u16 = 0xA0;

fn back_button(modifiers: &[Modifier]) -> Tracker {
    tracker(vec![
        bound(DICTATE, BACK, modifiers, true),
        bound(CANCEL, ESCAPE, &[], true),
    ])
}

fn kept(down: bool) -> KeyEvent {
    KeyEvent {
        swallowed: true,
        ..event(BACK, down, &[])
    }
}

#[test]
fn a_mouse_button_is_pressed_and_released_once() {
    let mut keys = back_button(&[]);
    assert_eq!(keys.key(kept(true)), pressed(DICTATE));
    assert_eq!(keys.swallow(), Some(ESCAPE));
    assert_eq!(keys.is_down(DICTATE, |_| false), None);
    assert!(keys.busy(|_| false));
    assert!(!keys.poll(&[(BACK, false)], 0));
    assert!(!keys.poll(&[(BACK, false)], 10_000));
    assert_eq!(keys.key(kept(false)), released(DICTATE));
    assert!(!keys.busy(|_| false));
    assert!(!keys.unsettled());
}

#[test]
fn a_mouse_button_wants_exactly_its_modifiers() {
    let mut keys = back_button(&[Modifier::Ctrl]);
    for held in [&[][..], &[LCTRL, LSHIFT]] {
        assert_eq!(keys.key(event(BACK, true, held)), [], "{held:?}");
        assert_eq!(keys.key(event(BACK, false, held)), [], "{held:?}");
    }
    assert_eq!(keys.key(event(BACK, true, &[RCTRL])), pressed(DICTATE));
    assert_eq!(keys.key(event(RCTRL, false, &[RCTRL])), released(DICTATE));
    assert_eq!(keys.key(event(BACK, false, &[])), []);
}

#[test]
fn an_injected_mouse_button_is_ignored() {
    let mut keys = back_button(&[]);
    let injected = KeyEvent {
        injected: true,
        ..event(BACK, true, &[])
    };
    assert_eq!(keys.key(injected), []);
    assert!(!keys.poll(&[(BACK, true)], 0));
    assert!(!keys.poll(&[(BACK, true)], 10_000));
}

#[test]
fn pressing_again_after_a_missed_release_ends_the_recording() {
    let mut keys = back_button(&[]);
    keys.key(kept(true));
    let lost = vec![HotkeyEvent::Lost {
        reason: LostReason::HookRemoved,
    }];
    assert_eq!(keys.key(kept(true)), lost);
    assert_eq!(keys.key(kept(false)), []);
    assert_eq!(keys.key(kept(true)), pressed(DICTATE));
}

#[test]
fn a_kept_button_that_reads_as_down_has_got_past_the_hook() {
    let mut keys = back_button(&[]);
    keys.key(kept(true));
    assert!(!keys.poll(&[(BACK, true)], 0));
    assert!(keys.poll(&[(BACK, true)], HOOK_GRACE_MS));
}

#[test]
fn losing_the_desktop_ends_a_mouse_press() {
    let mut keys = back_button(&[]);
    keys.key(kept(true));
    assert_eq!(
        keys.desktop(false),
        lost(LostReason::InputDesktopUnavailable)
    );
    assert!(!keys.busy(|_| false));
}

#[test]
fn only_a_button_with_win_or_alt_needs_the_menu_masked() {
    assert!(back_button(&[Modifier::Meta]).needs_mask(DICTATE));
    assert!(back_button(&[Modifier::Alt]).needs_mask(DICTATE));
    assert!(!back_button(&[Modifier::Ctrl]).needs_mask(DICTATE));
    assert!(!right_ctrl().needs_mask(DICTATE));
    assert_eq!(back_button(&[]).buttons().collect::<Vec<_>>().len(), 1);
    assert_eq!(right_ctrl().buttons().count(), 0);
}

const LWIN: u16 = 0x5B;
const RWIN: u16 = 0x5C;
const LALT: u16 = 0xA4;
const LEFT: u16 = 0x25;

fn pair(modifiers: &[Modifier]) -> Tracker {
    let dictate = Bound {
        modifiers_only: true,
        ..bound(DICTATE, 0, modifiers, true)
    };
    tracker(vec![dictate, bound(CANCEL, ESCAPE, &[], true)])
}

fn ctrl_win() -> Tracker {
    pair(&[Modifier::Ctrl, Modifier::Meta])
}

#[test]
fn two_modifiers_start_in_either_order_on_either_side() {
    for (first, second) in [(LCTRL, LWIN), (LWIN, LCTRL), (RCTRL, RWIN), (RWIN, LCTRL)] {
        let mut keys = ctrl_win();
        assert_eq!(keys.key(event(first, true, &[])), []);
        assert_eq!(keys.key(event(second, true, &[first])), pressed(DICTATE));
        assert_eq!(keys.key(event(second, true, &[first, second])), []);
        assert_eq!(
            keys.is_down(DICTATE, |vk| vk == first || vk == second),
            Some(true)
        );
        keys.resync(|vk| vk == first);
        assert_eq!(keys.is_down(DICTATE, |vk| vk == first), Some(false));
    }
}

#[test]
fn letting_go_of_either_of_the_two_ends_it_once() {
    for (gone, left) in [(LCTRL, LWIN), (LWIN, LCTRL)] {
        let mut keys = ctrl_win();
        keys.key(event(LCTRL, true, &[]));
        keys.key(event(LWIN, true, &[LCTRL]));
        assert_eq!(
            keys.key(event(gone, false, &[LCTRL, LWIN])),
            released(DICTATE)
        );
        assert_eq!(keys.key(event(left, false, &[left])), []);
        assert!(!keys.busy(|_| false));
    }
}

#[test]
fn a_third_modifier_or_one_of_the_two_is_not_the_pair() {
    let mut keys = ctrl_win();
    assert_eq!(keys.key(event(LCTRL, true, &[])), []);
    assert_eq!(keys.key(event(RCTRL, true, &[LCTRL])), []);
    assert_eq!(keys.key(event(LWIN, true, &[LSHIFT, LCTRL])), []);
    keys.key(event(LWIN, false, &[LWIN]));
    assert_eq!(keys.key(event(LWIN, true, &[LALT, LCTRL])), []);
}

#[test]
fn the_hook_looks_for_other_keys_around_both_modifiers() {
    let watched: Vec<_> = ctrl_win().modifiers_only().collect();
    assert_eq!(watched, [LCTRL, RCTRL, LWIN, RWIN]);
    assert_eq!(ctrl_win().watched().collect::<Vec<_>>()[0], ESCAPE);
}

#[test]
fn another_key_with_the_two_is_reported_and_nothing_is_masked() {
    let mut keys = ctrl_win();
    keys.key(event(LCTRL, true, &[]));
    keys.key(event(LWIN, true, &[LCTRL]));
    assert!(keys.needs_mask_after(DICTATE, LCTRL));
    assert_eq!(keys.other_key(9), OTHER);
    assert_eq!(keys.other_key(9), None);
    keys.key(event(LCTRL, false, &[LCTRL, LWIN]));
    assert!(!keys.needs_mask_after(DICTATE, LCTRL));
    assert_eq!(keys.swallow(), None);
    assert_eq!(keys.key(event(LEFT, true, &[LWIN])), []);
}

#[test]
fn only_win_or_alt_left_down_needs_the_mask() {
    assert!(ctrl_win().needs_mask_after(DICTATE, RCTRL));
    assert!(!ctrl_win().needs_mask_after(DICTATE, LWIN));
    assert!(pair(&[Modifier::Ctrl, Modifier::Alt]).needs_mask_after(DICTATE, LCTRL));
    assert!(!pair(&[Modifier::Ctrl, Modifier::Shift]).needs_mask_after(DICTATE, LCTRL));
    assert!(!right_ctrl().needs_mask_after(DICTATE, RCTRL));
}
