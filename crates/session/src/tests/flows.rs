//! What the user sees when things go as meant, and when a part says no.

use loosetype_contracts::*;
use loosetype_testkit::*;

use super::rig::*;
use crate::message::Command;

fn english() -> LanguageTag {
    LanguageTag::parse("en").unwrap()
}

fn listening(press_to_stop: bool) -> BarState {
    BarState::Listening {
        language: english(),
        press_to_stop,
        hint: None,
    }
}

fn copied(rig: &Rig, reason: CopyReason) -> BarState {
    BarState::Copied {
        id: rig.history()[0].id.clone(),
        reason,
    }
}

fn toggling() -> Rig {
    let mut rig = Rig::new();
    rig.core.settings = settings(PressMode::Toggle);
    rig
}

#[test]
fn holding_types_the_cleaned_text_and_keeps_the_original() {
    let mut rig = Rig::new();
    rig.press();
    assert_eq!(rig.phase(), Phase::Arming);
    assert!(rig.engine.is_loaded(), "the engine warms at key-down");
    rig.say(1_000);
    assert_eq!(rig.phase(), Phase::Listening);
    rig.release();

    let saved = rig.history().remove(0);
    assert_eq!(saved.state, DictationState::Delivered);
    assert_eq!(saved.original, Some("um hello there".into()));
    assert_eq!(saved.cleaned, Some("hello there".into()));
    assert_eq!(saved.duration_ms, 1_000);
    assert_eq!(
        rig.desktop.typed(),
        [(Some(1), Private::from("hello there"))]
    );
    let typed = BarState::Typed {
        id: saved.id,
        can_use_original: true,
    };
    assert_eq!(
        rig.bars(),
        [listening(false), BarState::Working, typed.clone()]
    );
    assert_eq!(rig.phase(), Phase::Idle);
    assert!(!rig.audio.is_open());
    assert!(rig.events().contains(&AppEvent::HistoryChanged));

    rig.advance(u64::from(limits::BAR_DONE_MS) - TICK_MS);
    assert_eq!(rig.bars().last(), Some(&typed));
    rig.advance(TICK_MS);
    assert_eq!(rig.bars().last(), Some(&BarState::Idle));
    assert!(!rig.core.needs_ticks());
}

#[test]
fn toggle_mode_stops_at_the_second_press() {
    let mut rig = toggling();
    rig.press();
    rig.say(500);
    rig.release();
    assert_eq!(rig.phase(), Phase::Listening);
    assert_eq!(rig.bars().last(), Some(&listening(true)));
    rig.press();
    assert_eq!(rig.desktop.typed().len(), 1);
    rig.release();
    assert_eq!(rig.phase(), Phase::Idle);
}

#[test]
fn a_second_press_while_arming_in_toggle_mode_cancels() {
    let mut rig = toggling();
    rig.press();
    rig.release();
    rig.press();
    assert_eq!(rig.phase(), Phase::Cancelled);
    assert!(!rig.audio.is_open());
    assert!(rig.history().is_empty());
}

#[test]
fn a_press_while_the_key_seems_held_ends_the_recording() {
    let mut rig = Rig::new();
    rig.press();
    rig.say(500);
    rig.press();
    assert_eq!(rig.desktop.typed().len(), 1);
    assert!(!rig.audio.is_open());
}

#[test]
fn the_bar_button_starts_and_stops() {
    let mut rig = Rig::new();
    rig.command(Command::Start {
        press_to_stop: false,
    })
    .unwrap();
    rig.say(500);
    assert_eq!(rig.bars().last(), Some(&listening(false)));
    // The key is not down, and the key's poll must not stop what the pointer holds.
    rig.advance(1_000);
    assert_eq!(rig.phase(), Phase::Listening);
    rig.press();
    rig.release();
    assert_eq!(rig.phase(), Phase::Listening);
    rig.command(Command::Stop).unwrap();
    assert_eq!(rig.desktop.typed().len(), 1);
}

#[test]
fn keep_listening_turns_a_hold_into_press_to_stop() {
    for press_early in [true, false] {
        let mut rig = Rig::new();
        rig.command(Command::Start {
            press_to_stop: false,
        })
        .unwrap();
        if press_early {
            rig.command(Command::KeepListening).unwrap();
        }
        rig.say(500);
        rig.command(Command::KeepListening).unwrap();
        assert_eq!(rig.bars().last(), Some(&listening(true)));
        rig.press();
        assert_eq!(rig.desktop.typed().len(), 1);
    }
}

#[test]
fn levels_follow_the_voice_only_while_listening() {
    let mut rig = Rig::new();
    rig.press();
    rig.say(500);
    rig.release();
    let levels: Vec<_> = rig
        .events()
        .iter()
        .filter_map(|e| match e {
            AppEvent::Level { percent } => Some(*percent),
            _ => None,
        })
        .collect();
    assert_eq!(levels.len(), 25);
    assert!(levels.iter().any(|p| (1..=100).contains(p)));
}

#[test]
fn a_changed_window_gets_nothing_typed() {
    let mut rig = Rig::new();
    rig.press();
    rig.say(500);
    rig.desktop.focus(FakeDesktop::window(2));
    rig.release();
    assert!(rig.desktop.typed().is_empty());
    assert_eq!(rig.desktop.clipboard(), Some("hello there".into()));
    assert_eq!(
        rig.bars().last(),
        Some(&copied(&rig, CopyReason::WindowChanged))
    );
    assert_eq!(
        rig.notes.lock().unwrap().deliveries,
        [(
            Some(1),
            DeliverMode::CopyOnly {
                reason: CopyReason::WindowChanged
            }
        )]
    );
}

#[test]
fn no_paste_permission_means_a_copy() {
    let mut rig = Rig::new();
    rig.desktop.set_grant(Capability::SendPaste, Grant::Denied);
    rig.dictate();
    assert_eq!(rig.bars().last(), Some(&copied(&rig, CopyReason::NoAccess)));
}

#[test]
fn typed_is_shown_only_with_evidence() {
    let mut rig = Rig::new();
    rig.desktop.set_evidence(Delivery::SentUnconfirmed);
    rig.dictate();
    assert!(
        !rig.bars()
            .iter()
            .any(|b| matches!(b, BarState::Typed { .. }))
    );
    assert_eq!(
        rig.bars().last(),
        Some(&copied(&rig, CopyReason::Unconfirmed))
    );
}

#[test]
fn context_is_read_at_key_down_with_its_deadline() {
    let mut rig = Rig::new();
    let context = ContextResult::Text {
        before: "Dear ".into(),
        selected: "".into(),
        after: "".into(),
    };
    rig.desktop.set_context(context.clone());
    rig.press();
    assert_eq!(
        rig.notes.lock().unwrap().context_deadlines,
        [limits::CONTEXT_DEADLINE_MS]
    );
    rig.say(500);
    rig.release();
    assert_eq!(
        rig.store.context(&rig.history()[0].id).unwrap(),
        Some(context)
    );
}

#[test]
fn context_stays_unread_when_turned_off() {
    let mut rig = Rig::new();
    rig.core.settings.read_nearby_text = false;
    rig.dictate();
    assert!(rig.notes.lock().unwrap().context_deadlines.is_empty());
    let skipped = ContextResult::Skipped {
        reason: SkipReason::TurnedOff,
    };
    assert_eq!(
        rig.store.context(&rig.history()[0].id).unwrap(),
        Some(skipped)
    );
}

#[test]
fn retry_copies_and_never_pastes() {
    let mut rig = Rig::new();
    rig.engine.fail_next(ErrorCode::EngineCrashed);
    rig.dictate();
    let failed = rig.history().remove(0);
    assert_eq!(failed.error, Some(ErrorCode::EngineCrashed));
    assert_eq!(
        rig.bars().last(),
        Some(&BarState::Failed {
            id: Some(failed.id.clone()),
            code: ErrorCode::EngineCrashed
        })
    );

    rig.retry(failed.id.clone());
    let saved = rig.store.dictation(&failed.id).unwrap();
    let delivery = Delivery::CopiedOnly {
        reason: CopyReason::Requested,
    };
    assert_eq!(saved.delivery, Some(delivery));
    assert!(rig.desktop.typed().is_empty());
    assert_eq!(rig.desktop.clipboard(), Some("hello there".into()));
    assert_eq!(
        rig.bars().last(),
        Some(&copied(&rig, CopyReason::Requested))
    );
}

#[test]
fn a_failed_retry_keeps_an_earlier_result() {
    let mut rig = Rig::new();
    rig.dictate();
    let first = rig.history().remove(0);
    rig.engine.fail_next(ErrorCode::EngineTimeout);
    rig.retry(first.id.clone());
    assert_eq!(rig.store.dictation(&first.id).unwrap(), first);
    assert!(!rig.phase().is_active());
}

#[test]
fn a_retry_of_nothing_fails() {
    let mut rig = Rig::new();
    rig.retry("missing".into());
    assert_eq!(
        rig.phase(),
        Phase::Failed {
            code: ErrorCode::NotFound
        }
    );
}

#[test]
fn with_nothing_kept_unfinished_recordings_are_only_offered_for_a_retry() {
    let (keys, audio, packs, clock, parts) = fakes("again");
    let keep_nothing = Settings {
        retention_days: 0,
        ..settings(PressMode::Hold)
    };
    parts.store.save_settings(&keep_nothing).unwrap();
    let new = NewDictation {
        id: "left".into(),
        started_at: FakeClock::START,
        app_id: None,
        app_name: None,
        error: None,
    };
    let recording = WavCodec.encode(&samples::speech_like(200)).unwrap();
    parts.store.save_recording(&new, &recording, 0).unwrap();
    let mut rig = Rig::start(keys, audio, packs, clock, parts);
    rig.settle();
    assert!(rig.store.unfinished().unwrap().is_empty());
    assert_eq!(rig.history()[0].state, DictationState::Failed);
    assert_eq!(rig.desktop.clipboard(), None);

    rig.retry(new.id);
    assert_eq!(rig.desktop.clipboard(), Some("again".into()));
}

#[test]
fn a_microphone_that_does_not_open_is_reported() {
    let mut rig = Rig::new();
    rig.audio.fail_next(ErrorCode::MicrophoneMissing);
    rig.press();
    assert_eq!(rig.bars().last(), Some(&BarState::NoMicrophone));
    rig.release();
    rig.audio.fail_next(ErrorCode::MicrophoneDenied);
    rig.press();
    assert_eq!(
        rig.bars().last(),
        Some(&BarState::Failed {
            id: None,
            code: ErrorCode::MicrophoneDenied
        })
    );
    assert!(rig.history().is_empty());
}

#[test]
fn a_missing_language_stops_before_the_user_talks() {
    let mut rig = Rig::new();
    rig.packs.remove(&"example-en-uk".into()).unwrap();
    rig.press();
    assert_eq!(
        rig.bars().last(),
        Some(&BarState::LanguageMissing {
            language: english()
        })
    );
    assert!(!rig.audio.is_open());
    assert!(rig.history().is_empty());
}

#[test]
fn nothing_said_is_kept_for_a_retry() {
    for silent in ["", "um"] {
        let mut rig = Rig::saying(silent);
        rig.dictate();
        let saved = rig.history().remove(0);
        assert_eq!(saved.error, Some(ErrorCode::NoSpeech));
        assert!(saved.has_audio);
        assert!(rig.desktop.typed().is_empty());
        assert_eq!(rig.desktop.clipboard(), None);
    }
}

#[test]
fn a_part_that_panics_does_not_leave_the_session_working() {
    let mut rig = Rig::new();
    rig.notes.lock().unwrap().transcribe_panics = true;
    rig.press();
    rig.say(500);
    rig.keys.release(BindingId::Dictate, 0);
    rig.deliver_messages();
    // The save, and then the recognition that breaks.
    rig.run_job();
    let job = rig.jobs.next_job().unwrap();
    assert!(std::thread::spawn(job).join().is_err());
    rig.settle();
    assert_eq!(
        rig.phase(),
        Phase::Failed {
            code: ErrorCode::Internal
        }
    );
}

#[test]
fn the_keys_hear_how_long_a_dictation_records() {
    let mut rig = toggling();
    assert!(!rig.keys.is_recording());
    rig.press();
    rig.release();
    assert!(rig.keys.is_recording(), "also after the key is up");
    rig.say(1_000);
    rig.cancel();
    assert!(!rig.keys.is_recording());
    assert_eq!(rig.phase(), Phase::Cancelled);
}
