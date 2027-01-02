use loosetype_contracts::*;

fn all_inputs() -> Vec<SessionInput> {
    use SessionInput::*;
    let stops = [
        StopReason::KeyUp,
        StopReason::KeyFoundUp,
        StopReason::PressedAgain,
        StopReason::Button,
        StopReason::TimeLimit,
        StopReason::ShortcutLost,
        StopReason::InputDesktopUnavailable,
        StopReason::Sleep,
        StopReason::MicrophoneLost,
        StopReason::PasswordField,
    ];
    let mut inputs = vec![
        Start,
        Retry,
        Ready,
        AudioSaved,
        Transcribed,
        Cleaned,
        Delivered,
        Cancel,
        Fail(ErrorCode::Internal),
        Reset,
    ];
    inputs.extend(stops.map(Stop));
    inputs
}

const ACTIVE: [Phase; 6] = [
    Phase::Arming,
    Phase::Listening,
    Phase::Finishing,
    Phase::Transcribing,
    Phase::Cleaning,
    Phase::Delivering,
];

#[test]
fn a_normal_dictation_passes_every_phase_in_order() {
    use SessionInput::*;
    let inputs = [
        Start,
        Ready,
        Stop(StopReason::KeyUp),
        AudioSaved,
        Transcribed,
        Cleaned,
        Delivered,
    ];
    let mut phase = Phase::Idle;
    let mut seen = Vec::new();
    for input in inputs {
        phase = phase.next(input).unwrap();
        seen.push(phase);
    }
    assert_eq!(seen[..6], ACTIVE);
    assert_eq!(phase, Phase::Idle);
}

#[test]
fn every_active_phase_can_be_cancelled_and_can_fail() {
    for phase in ACTIVE {
        assert_eq!(phase.next(SessionInput::Cancel), Some(Phase::Cancelled));
        let code = ErrorCode::Internal;
        assert_eq!(
            phase.next(SessionInput::Fail(code)),
            Some(Phase::Failed { code })
        );
    }
}

#[test]
fn transcription_starts_only_from_saved_audio() {
    for phase in ACTIVE.into_iter().chain([Phase::Idle, Phase::Cancelled]) {
        for input in all_inputs() {
            if phase.next(input) == Some(Phase::Transcribing) {
                assert!(matches!(
                    input,
                    SessionInput::AudioSaved | SessionInput::Retry
                ));
            }
        }
    }
}

#[test]
fn a_password_field_stops_before_listening() {
    let phase = Phase::Arming.next(SessionInput::Stop(StopReason::PasswordField));
    assert_eq!(
        phase,
        Some(Phase::Failed {
            code: ErrorCode::PasswordField
        })
    );
    let field = Target {
        password: Known::Yes,
        ..Target::default()
    };
    assert_eq!(field.refuses_listening(), Some(ErrorCode::PasswordField));
    assert_eq!(Target::default().refuses_listening(), None);
}

#[test]
fn pastes_only_into_the_same_allowed_window() {
    let app = Some(Private::from("org.example.mail"));
    let here = Target {
        app_id: app.clone(),
        window: Some(7),
        ..Target::default()
    };
    let mode = |now: &Target, same, grant| delivery_mode(&here, now, same, &grant);
    let copy = |reason| DeliverMode::CopyOnly { reason };
    let granted = Grant::Granted;

    assert_eq!(
        mode(&here, SameTarget::Same, granted.clone()),
        DeliverMode::Paste
    );
    for same in [SameTarget::Changed, SameTarget::Unknown] {
        assert_eq!(
            mode(&here, same, granted.clone()),
            copy(CopyReason::WindowChanged)
        );
    }
    let password = Target {
        password: Known::Yes,
        ..here.clone()
    };
    assert_eq!(
        mode(&password, SameTarget::Same, granted.clone()),
        copy(CopyReason::PasswordField)
    );
    let elevated = Target {
        elevated: true,
        ..here.clone()
    };
    assert_eq!(
        mode(&elevated, SameTarget::Same, granted),
        copy(CopyReason::AdministratorWindow)
    );

    let limited = |apps| Grant::Limited { apps };
    assert_eq!(
        mode(
            &here,
            SameTarget::Same,
            limited(Some(app.into_iter().collect()))
        ),
        DeliverMode::Paste
    );
    for grant in [
        limited(None),
        limited(Some(vec![])),
        Grant::Denied,
        Grant::Unknown,
    ] {
        assert_eq!(
            mode(&here, SameTarget::Same, grant),
            copy(CopyReason::NoAccess)
        );
    }
}

#[test]
fn the_bar_says_typed_only_with_evidence() {
    let id = DictationId::generate();
    for delivery in [
        Delivery::Verified,
        Delivery::Read,
        Delivery::SentUnconfirmed,
        Delivery::CopiedOnly {
            reason: CopyReason::NoAccess,
        },
        Delivery::Failed {
            code: ErrorCode::ClipboardUnavailable,
        },
    ] {
        let typed = matches!(
            BarState::after(delivery, id.clone(), true),
            BarState::Typed { .. }
        );
        assert_eq!(typed, delivery.is_typed());
        assert!(!(typed && delivery.leaves_text_on_clipboard()));
    }
}

#[test]
fn default_keys() {
    assert_eq!(
        Platform::Windows.default_shortcut(),
        Shortcut::new([Modifier::Meta, Modifier::Ctrl], "")
    );
    assert!(Platform::Windows.default_shortcut().is_modifier_pair());
    assert!(Platform::Windows.default_shortcut().needs_listener());
    assert_eq!(
        Platform::Windows.suggested_shortcuts()[1..],
        [Shortcut::new([], "ControlRight"), Shortcut::new([], "F9")]
    );
    assert_eq!(
        Platform::Mac.default_shortcut(),
        Shortcut::new([Modifier::Alt], "Space")
    );
    assert!(!Platform::Mac.default_shortcut().needs_listener());
}

#[test]
fn nothing_is_agreed_before_the_user_answers() {
    let settings = Settings::default();
    assert_eq!(settings.crash_reports, Consent::NotAsked);
}

#[test]
fn a_file_with_a_removed_setting_still_loads() {
    let settings = Settings::default();
    let stored = settings.to_json().unwrap();
    let old = stored.replace(r#""sounds":"#, r#""usage_counts":"not_asked","sounds":"#);
    assert_ne!(old, stored);
    assert_eq!(Settings::from_json(&old).unwrap(), settings);
}

#[test]
fn language_tags() {
    for good in ["en", "pt-BR", "zh-Hant-TW", "fil"] {
        assert!(LanguageTag::parse(good).is_ok(), "{good}");
    }
    for bad in ["", "e", "EN", "en-", "en_US", "english", "en US"] {
        assert!(LanguageTag::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn only_modifiers_watch_for_other_keys() {
    for (shortcut, expected) in [
        (Shortcut::new([], "ControlRight"), true),
        (Shortcut::new([Modifier::Ctrl, Modifier::Meta], ""), true),
        (Shortcut::new([], "Fn"), true),
        (Shortcut::new([], "CapsLock"), false),
        (Shortcut::new([], "F9"), false),
        (Shortcut::new([Modifier::Alt], "Space"), false),
    ] {
        assert_eq!(shortcut.is_modifiers_only(), expected, "{}", shortcut.key);
    }
}

#[test]
fn messages_that_ask_for_something_stay_longer() {
    let id = DictationId::generate();
    let cancelled = BarState::Cancelled { id: id.clone() };
    let typed = BarState::Typed {
        id,
        can_use_original: true,
    };
    assert!(cancelled.shown_ms() > typed.shown_ms());
    assert!(cancelled.shown_ms() < Some(limits::UNDO_DELETE_MS));
    assert_eq!(BarState::Working.shown_ms(), None);
}

#[test]
fn line_breaks_are_dropped_only_where_one_line_is_known() {
    let terminal = Target {
        kind: AppKind::Terminal,
        ..Target::default()
    };
    let search_box = Target {
        multiline: Known::No,
        ..Target::default()
    };
    assert!(terminal.is_single_line() && search_box.is_single_line());
    assert!(!Target::default().is_single_line());
}
