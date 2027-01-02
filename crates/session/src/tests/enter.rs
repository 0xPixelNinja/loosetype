//! "Press enter" as the last words: when the key is pressed, and when it must not be.

use loosetype_contracts::*;
use loosetype_testkit::*;

use super::rig::*;

const SPOKEN: &str = "um hello there. press enter";

fn rig(text: &str) -> Rig {
    let mut rig = Rig::saying(text);
    rig.core.settings.press_enter = true;
    rig
}

fn typed(rig: &Rig) -> Vec<String> {
    let typed = rig.desktop.typed();
    typed.into_iter().map(|(_, t)| t.into_inner()).collect()
}

#[test]
fn enter_is_pressed_once_after_the_text_arrived() {
    for evidence in [Delivery::Read, Delivery::Verified] {
        let mut rig = rig(SPOKEN);
        rig.desktop.set_evidence(evidence);
        rig.dictate();
        assert_eq!(typed(&rig), ["hello there."]);
        assert_eq!(rig.desktop.enters(), [(Some(1), 1)]);
        let saved = rig.history().remove(0);
        assert_eq!(saved.cleaned, Some("hello there.".into()));
        assert!(matches!(rig.bars().last(), Some(BarState::Typed { .. })));
    }
}

#[test]
fn only_the_command_gone_is_no_reason_to_offer_the_original() {
    let mut rig = rig("hello. press enter");
    rig.dictate();
    assert!(matches!(
        rig.bars().last(),
        Some(BarState::Typed {
            can_use_original: false,
            ..
        })
    ));
}

#[test]
fn off_at_first_and_then_the_words_are_typed() {
    let mut rig = Rig::saying(SPOKEN);
    rig.dictate();
    assert_eq!(typed(&rig), ["hello there. press enter"]);
    assert!(rig.desktop.enters().is_empty());
}

#[test]
fn words_inside_a_sentence_are_typed() {
    let mut rig = rig("I told him to press enter");
    rig.dictate();
    assert_eq!(typed(&rig), ["I told him to press enter"]);
    assert!(rig.desktop.enters().is_empty());
}

#[test]
fn nothing_is_pressed_without_proof_that_the_text_arrived() {
    for evidence in [
        Delivery::SentUnconfirmed,
        Delivery::Failed {
            code: ErrorCode::ClipboardUnavailable,
        },
        Delivery::CopiedOnly {
            reason: CopyReason::NoAccess,
        },
    ] {
        let mut rig = rig(SPOKEN);
        rig.desktop.set_evidence(evidence);
        rig.dictate();
        assert!(rig.desktop.enters().is_empty(), "{evidence:?}");
        assert!(matches!(
            rig.bars().last(),
            Some(BarState::Copied { .. } | BarState::Failed { .. })
        ));
    }
}

/// Another window, another field of the same one, and a field the system does not name.
fn elsewhere() -> [Target; 4] {
    let here = FakeDesktop::window(1);
    [
        FakeDesktop::window(2),
        Target {
            field: Some(7),
            ..here.clone()
        },
        Target {
            field: None,
            ..here.clone()
        },
        Target {
            password: Known::Yes,
            ..here
        },
    ]
}

#[test]
fn focus_that_moved_while_talking_gets_no_enter() {
    for target in elsewhere() {
        for text in [SPOKEN, "press enter"] {
            let mut rig = rig(text);
            rig.press();
            rig.say(1_000);
            rig.let_go();
            rig.desktop.focus(target.clone());
            rig.settle();
            assert!(rig.desktop.enters().is_empty(), "{target:?}");
        }
    }
}

#[test]
fn focus_that_moved_after_the_paste_gets_no_enter_and_the_user_is_told() {
    for target in elsewhere() {
        let mut rig = rig(SPOKEN);
        rig.press();
        rig.say(1_000);
        rig.let_go();
        let delivering = rig.stall_job("delivered");
        rig.desktop.focus(target);
        delivering.finish(&mut rig);
        assert_eq!(typed(&rig), ["hello there."]);
        assert!(rig.desktop.enters().is_empty());
        assert_eq!(rig.bars().last(), Some(&BarState::EnterNotPressed));
        assert_eq!(rig.history()[0].delivery, Some(Delivery::Read));
    }
}

#[test]
fn said_alone_it_presses_enter_and_leaves_no_trace() {
    let mut rig = rig("press enter");
    rig.dictate();
    assert!(typed(&rig).is_empty());
    assert_eq!(rig.desktop.clipboard(), None);
    assert_eq!(rig.desktop.enters(), [(Some(1), 0)]);
    assert!(rig.history().is_empty());
    assert!(matches!(rig.bars().last(), Some(BarState::Typed { .. })));
    assert_eq!(rig.phase(), Phase::Idle);
}

#[test]
fn said_alone_it_needs_a_text_field_and_the_right_to_send_keys() {
    let mut button = rig("press enter");
    button.desktop.focus(Target {
        editable: Known::Unknown,
        ..FakeDesktop::window(1)
    });
    let mut denied = rig("press enter");
    denied
        .desktop
        .set_grant(Capability::SendPaste, Grant::Denied);
    for rig in [&mut button, &mut denied] {
        rig.dictate();
        assert!(rig.desktop.enters().is_empty());
        assert_eq!(rig.desktop.clipboard(), None);
        assert_eq!(rig.bars().last(), Some(&BarState::EnterNotPressed));
    }
}

#[test]
fn a_retry_copies_without_the_command_and_presses_nothing() {
    for (spoken, copied) in [(SPOKEN, "hello there."), ("press enter", "press enter")] {
        let mut rig = rig(spoken);
        rig.engine.fail_next(ErrorCode::EngineCrashed);
        rig.dictate();
        let id = rig.history()[0].id.clone();
        rig.retry(id);
        assert_eq!(rig.desktop.clipboard(), Some(copied.into()));
        assert!(rig.desktop.enters().is_empty());
    }
}
