use std::cell::RefCell;
use std::rc::Rc;

use loosetype_contracts::LostReason;

use super::*;

const SPACE: u16 = 0x31;

#[derive(Default)]
struct State {
    registered: Vec<Shortcut>,
    taken: Vec<Shortcut>,
    keys: Vec<u16>,
    modifiers: Vec<Modifier>,
    watching: bool,
    /// The user has not given full access.
    refuses_watching: bool,
}

#[derive(Clone, Default)]
struct Fake(Rc<RefCell<State>>);

impl Fake {
    fn hold(&self, modifiers: &[Modifier], keys: &[u16]) {
        let mut state = self.0.borrow_mut();
        state.modifiers = modifiers.to_vec();
        state.keys = keys.to_vec();
    }

    fn registered(&self) -> Vec<Shortcut> {
        self.0.borrow().registered.clone()
    }
}

fn number(shortcut: &Shortcut) -> u32 {
    let modifiers = shortcut.modifiers.iter().map(|m| 1 << (*m as u32 + 16));
    modifiers.sum::<u32>() + u32::from(crate::keys::code(&shortcut.key).unwrap())
}

impl Keyboard for Fake {
    fn register(&self, shortcut: &Shortcut) -> std::result::Result<u32, ErrorCode> {
        let mut state = self.0.borrow_mut();
        if state.taken.contains(shortcut) {
            return Err(ErrorCode::ShortcutTaken);
        }
        state.registered.push(shortcut.clone());
        Ok(number(shortcut))
    }

    fn unregister(&self, shortcut: &Shortcut) {
        self.0.borrow_mut().registered.retain(|s| s != shortcut);
    }

    fn key_down(&self, code: u16) -> bool {
        self.0.borrow().keys.contains(&code)
    }

    fn modifier_down(&self, modifier: Modifier) -> bool {
        self.0.borrow().modifiers.contains(&modifier)
    }

    fn button_down(&self, _number: u8) -> bool {
        false
    }

    fn watch(&self, _watch: Watch) -> std::result::Result<(), ErrorCode> {
        let mut state = self.0.borrow_mut();
        if state.refuses_watching {
            return Err(ErrorCode::PermissionDenied);
        }
        state.watching = true;
        Ok(())
    }

    fn unwatch(&self) {
        self.0.borrow_mut().watching = false;
    }
}

fn option_space() -> Shortcut {
    Shortcut::new([Modifier::Alt], "Space")
}

fn option_escape() -> Shortcut {
    Shortcut::new([Modifier::Alt], "Escape")
}

fn binding(id: BindingId, shortcut: Shortcut) -> Binding {
    Binding { id, shortcut }
}

fn bound() -> (Fake, Shortcuts<Fake>) {
    let fake = Fake::default();
    let mut shortcuts = Shortcuts::new(fake.clone());
    let outcomes = shortcuts
        .bind(&[
            binding(BindingId::Cancel, Shortcut::new([], "Escape")),
            binding(BindingId::Dictate, option_space()),
        ])
        .unwrap();
    assert!(outcomes.iter().all(|o| o.error.is_none()));
    (fake, shortcuts)
}

fn press(fake: &Fake, shortcuts: &mut Shortcuts<Fake>) {
    fake.hold(&[Modifier::Alt], &[SPACE]);
    assert_eq!(
        shortcuts.event(number(&option_space()), true, 1),
        Some(HotkeyEvent::Pressed {
            id: BindingId::Dictate,
            at_ms: 1
        })
    );
}

fn error_for(shortcut: Shortcut) -> Option<ErrorCode> {
    let mut shortcuts = Shortcuts::new(Fake::default());
    shortcuts
        .bind(&[binding(BindingId::Dictate, shortcut)])
        .unwrap()[0]
        .error
}

#[test]
fn escape_is_registered_only_while_dictation_is_held() {
    let (fake, mut shortcuts) = bound();
    assert_eq!(fake.registered(), [option_space()]);

    press(&fake, &mut shortcuts);
    assert_eq!(fake.registered(), [option_space(), option_escape()]);
    assert_eq!(
        shortcuts.event(number(&option_escape()), true, 2),
        Some(HotkeyEvent::Pressed {
            id: BindingId::Cancel,
            at_ms: 2
        })
    );

    assert_eq!(
        shortcuts.event(number(&option_space()), false, 3),
        Some(HotkeyEvent::Released {
            id: BindingId::Dictate,
            at_ms: 3
        })
    );
    assert_eq!(fake.registered(), [option_space()]);
}

#[test]
fn a_missed_release_shows_in_the_key_state_and_gives_escape_back() {
    let (fake, mut shortcuts) = bound();
    press(&fake, &mut shortcuts);
    assert_eq!(shortcuts.poll_down(BindingId::Dictate), Some(true));
    shortcuts.drop_stale_cancel();
    assert_eq!(fake.registered().len(), 2);

    fake.hold(&[], &[SPACE]);
    assert_eq!(shortcuts.poll_down(BindingId::Dictate), Some(false));
    shortcuts.drop_stale_cancel();
    assert_eq!(fake.registered(), [option_space()]);
    assert!(shortcuts.bind(&[]).is_ok());
}

#[test]
fn a_key_state_that_hides_the_press_is_not_believed() {
    let (fake, mut shortcuts) = bound();
    shortcuts.event(number(&option_space()), true, 1);
    assert_eq!(shortcuts.poll_down(BindingId::Dictate), None);
    assert_eq!(shortcuts.bind(&[]).unwrap_err().code, ErrorCode::Busy);

    shortcuts.event(number(&option_space()), false, 2);
    assert!(shortcuts.bind(&[]).is_ok());
    assert!(fake.registered().is_empty());
}

#[test]
fn nothing_changes_while_a_bound_key_is_down() {
    let (fake, mut shortcuts) = bound();
    fake.hold(&[Modifier::Alt], &[SPACE]);
    assert_eq!(shortcuts.bind(&[]).unwrap_err().code, ErrorCode::Busy);
    assert_eq!(fake.registered(), [option_space()]);
}

#[test]
fn binding_nothing_frees_every_shortcut() {
    let (fake, mut shortcuts) = bound();
    assert!(shortcuts.bind(&[]).unwrap().is_empty());
    assert!(fake.registered().is_empty());
    assert_eq!(shortcuts.event(number(&option_space()), true, 1), None);
    assert_eq!(shortcuts.poll_down(BindingId::Dictate), None);
}

#[test]
fn a_function_key_works_alone_with_a_bare_escape() {
    let fake = Fake::default();
    let mut shortcuts = Shortcuts::new(fake.clone());
    let f5 = Shortcut::new([], "F5");
    shortcuts
        .bind(&[
            binding(BindingId::Cancel, Shortcut::new([], "Escape")),
            binding(BindingId::Dictate, f5.clone()),
        ])
        .unwrap();
    shortcuts.event(number(&f5), true, 1);
    assert_eq!(fake.registered(), [f5, Shortcut::new([], "Escape")]);
}

#[test]
fn refusals_say_why() {
    for (modifiers, key) in [
        (vec![], "Fn"),
        (vec![], "CapsLock"),
        (vec![Modifier::Ctrl], "ShiftLeft"),
        (vec![], "F21"),
        (vec![], "PrintScreen"),
        (vec![], ""),
        (vec![Modifier::Ctrl, Modifier::Meta], ""),
    ] {
        let error = error_for(Shortcut::new(modifiers, key));
        assert_eq!(error, Some(ErrorCode::ShortcutUnsupported), "{key}");
    }
}

#[test]
fn a_watched_shortcut_needs_full_access() {
    for key in ["MetaRight", "AltRight", "MouseMiddle", "MouseBack"] {
        let fake = Fake::default();
        fake.0.borrow_mut().refuses_watching = true;
        let mut shortcuts = Shortcuts::new(fake);
        let outcomes = shortcuts
            .bind(&[binding(BindingId::Dictate, Shortcut::new([], key))])
            .unwrap();
        assert_eq!(
            outcomes[0].error,
            Some(ErrorCode::PermissionDenied),
            "{key}"
        );
        assert_eq!(shortcuts.watched(Signal::Down, 1), None);
    }
}

fn watching(key: &str) -> (Fake, Shortcuts<Fake>) {
    let fake = Fake::default();
    let mut shortcuts = Shortcuts::new(fake.clone());
    let outcomes = shortcuts
        .bind(&[
            binding(BindingId::Cancel, Shortcut::new([], "Escape")),
            binding(BindingId::Dictate, Shortcut::new([], key)),
        ])
        .unwrap();
    assert!(outcomes.iter().all(|o| o.error.is_none()));
    (fake, shortcuts)
}

#[test]
fn a_held_modifier_takes_escape_with_it() {
    let (fake, mut shortcuts) = watching("MetaRight");
    assert!(fake.0.borrow().watching);
    assert_eq!(
        shortcuts.watched(Signal::Down, 1),
        Some(HotkeyEvent::Pressed {
            id: BindingId::Dictate,
            at_ms: 1
        })
    );
    assert_eq!(
        fake.registered(),
        [Shortcut::new([Modifier::Meta], "Escape")]
    );
    assert_eq!(
        shortcuts.watched(Signal::OtherKey, 2),
        Some(HotkeyEvent::OtherKey { at_ms: 2 })
    );
    assert_eq!(
        shortcuts.watched(Signal::Up, 3),
        Some(HotkeyEvent::Released {
            id: BindingId::Dictate,
            at_ms: 3
        })
    );
    assert!(fake.registered().is_empty());

    shortcuts.bind(&[]).unwrap();
    assert!(!fake.0.borrow().watching);
}

#[test]
fn a_lost_watch_frees_escape_and_allows_a_new_binding() {
    let (fake, mut shortcuts) = watching("MouseBack");
    shortcuts.watched(Signal::Down, 1);
    assert_eq!(shortcuts.bind(&[]).unwrap_err().code, ErrorCode::Busy);
    let reason = LostReason::PermissionRemoved;
    assert_eq!(
        shortcuts.watched(Signal::Lost(reason), 2),
        Some(HotkeyEvent::Lost { reason })
    );
    assert!(fake.registered().is_empty());
    assert!(shortcuts.bind(&[]).is_ok());
}

#[test]
fn a_shortcut_that_is_owned_or_bound_twice_is_taken() {
    let fake = Fake::default();
    fake.0.borrow_mut().taken.push(option_space());
    let mut shortcuts = Shortcuts::new(fake);
    let f5 = Shortcut::new([], "F5");
    let outcomes = shortcuts
        .bind(&[
            binding(BindingId::Dictate, option_space()),
            binding(BindingId::Cancel, f5.clone()),
            binding(BindingId::Dictate, f5),
        ])
        .unwrap();
    let errors: Vec<_> = outcomes.iter().map(|o| o.error).collect();
    assert_eq!(
        errors,
        [
            Some(ErrorCode::ShortcutTaken),
            None,
            Some(ErrorCode::ShortcutTaken)
        ]
    );
}

#[test]
fn escape_stays_while_a_dictation_records_with_no_key_held() {
    let (fake, mut shortcuts) = bound();
    press(&fake, &mut shortcuts);
    shortcuts.set_recording(true);
    assert_eq!(fake.registered(), [option_space(), option_escape()]);

    fake.hold(&[], &[]);
    shortcuts.event(number(&option_space()), false, 2);
    let escape = Shortcut::new([], "Escape");
    assert_eq!(fake.registered(), [option_space(), escape.clone()]);
    assert_eq!(
        shortcuts.event(number(&escape), true, 3),
        Some(HotkeyEvent::Pressed {
            id: BindingId::Cancel,
            at_ms: 3
        })
    );

    shortcuts.set_recording(false);
    assert_eq!(fake.registered(), [option_space()]);
}

#[test]
fn a_new_binding_during_a_recording_keeps_escape() {
    let (fake, mut shortcuts) = bound();
    shortcuts.set_recording(true);
    shortcuts.bind(&[]).unwrap();
    assert!(fake.registered().is_empty());
    shortcuts
        .bind(&[
            binding(BindingId::Cancel, Shortcut::new([], "Escape")),
            binding(BindingId::Dictate, option_space()),
        ])
        .unwrap();
    assert_eq!(
        fake.registered(),
        [option_space(), Shortcut::new([], "Escape")]
    );
}
