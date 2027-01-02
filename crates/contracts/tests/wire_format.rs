//! Freezes the JSON of every type that is stored or sent. `just generate` updates the files; a
//! change in them is a contract change.
#![allow(clippy::unwrap_used)]

use std::fmt::Debug;
use std::path::PathBuf;

use loosetype_contracts::*;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

fn check<T>(name: &str, samples: Vec<T>)
where
    T: Serialize + DeserializeOwned + PartialEq + Debug,
{
    let text = serde_json::to_string_pretty(&samples).unwrap() + "\n";
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("fixtures/json/{name}.json"));
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    let stored = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        stored, text,
        "{name}: run `just generate` if this change is wanted"
    );
    assert_eq!(
        serde_json::from_str::<Vec<T>>(&stored).unwrap(),
        samples,
        "{name}"
    );
}

fn language(tag: &str) -> LanguageTag {
    LanguageTag::parse(tag).unwrap()
}

fn dictation() -> Dictation {
    Dictation {
        id: "0190a1b2-0000-7000-8000-000000000001".into(),
        started_at: 1_800_000_000_000,
        duration_ms: 4_200,
        state: DictationState::Delivered,
        language: Some(language("en")),
        engine: Some("example".into()),
        pack: Some("example-en-uk".into()),
        original: Some("um hello".into()),
        cleaned: Some("Hello.".into()),
        app_id: Some("org.example.mail".into()),
        app_name: Some("Mail".into()),
        delivery: Some(Delivery::Read),
        error: None,
        expires_at: 1_801_209_600_000,
        has_audio: true,
    }
}

fn code(name: &str) -> CodeName {
    CodeName::parse(name).unwrap()
}

#[test]
fn bar() {
    let id = dictation().id;
    check(
        "bar_state",
        vec![
            BarState::Idle,
            BarState::Listening {
                language: language("en"),
                press_to_stop: false,
                hint: Some(ListeningHint::NoSound {
                    microphone: "Built-in microphone".into(),
                }),
            },
            BarState::Working,
            BarState::Typed {
                id: id.clone(),
                can_use_original: true,
            },
            BarState::Copied {
                id: id.clone(),
                reason: CopyReason::WindowChanged,
            },
            BarState::EnterNotPressed,
            BarState::Cancelled { id: id.clone() },
            BarState::Busy,
            BarState::NoMicrophone,
            BarState::LanguageMissing {
                language: language("ja"),
            },
            BarState::Downloading {
                language: language("ja"),
                percent: 62,
            },
            BarState::Offline,
            BarState::PasswordField,
            BarState::Hint {
                hint: Hint::HoldToTalk,
            },
            BarState::Listening {
                language: language("en"),
                press_to_stop: true,
                hint: Some(ListeningHint::Help {
                    hint: Hint::StillListening,
                }),
            },
            BarState::Failed {
                id: Some(id),
                code: ErrorCode::EngineCrashed,
            },
        ],
    );
    check(
        "bar_placement",
        vec![BarPlacement {
            spot: BarSpot::BottomCenter,
            width: 240,
            height: 44,
        }],
    );
}

#[test]
fn delivery() {
    check(
        "delivery",
        vec![
            Delivery::Verified,
            Delivery::Read,
            Delivery::SentUnconfirmed,
            Delivery::CopiedOnly {
                reason: CopyReason::NoAccess,
            },
            Delivery::Failed {
                code: ErrorCode::ClipboardUnavailable,
            },
        ],
    );
    check(
        "deliver_mode",
        vec![
            DeliverMode::Paste,
            DeliverMode::Type,
            DeliverMode::CopyOnly {
                reason: CopyReason::Requested,
            },
        ],
    );
    check("target", vec![Target::default()]);
}

#[test]
fn input() {
    check(
        "hotkey_event",
        vec![
            HotkeyEvent::Pressed {
                id: BindingId::Dictate,
                at_ms: 10,
            },
            HotkeyEvent::Released {
                id: BindingId::Dictate,
                at_ms: 900,
            },
            HotkeyEvent::OtherKey { at_ms: 200 },
            HotkeyEvent::Lost {
                reason: LostReason::HookRemoved,
            },
        ],
    );
    check(
        "binding",
        vec![
            Binding {
                id: BindingId::Dictate,
                shortcut: Platform::Mac.default_shortcut(),
            },
            Binding {
                id: BindingId::Cancel,
                shortcut: Shortcut::new([], "Escape"),
            },
        ],
    );
    check(
        "bind_outcome",
        vec![BindOutcome {
            id: BindingId::Dictate,
            error: Some(ErrorCode::ShortcutTaken),
        }],
    );
    check("capture_config", vec![CaptureConfig::default()]);
    check(
        "device",
        vec![Device {
            id: "mic-1".into(),
            name: "Built-in microphone".into(),
            is_default: true,
            is_bluetooth: false,
            is_built_in: true,
        }],
    );
}

#[test]
fn context() {
    check(
        "context_result",
        vec![
            ContextResult::Text {
                before: "Dear ".into(),
                selected: "".into(),
                after: ", thanks".into(),
            },
            ContextResult::Skipped {
                reason: SkipReason::PasswordField,
            },
            ContextResult::Unavailable,
            ContextResult::TimedOut,
        ],
    );
}

#[test]
fn permissions() {
    check(
        "permission_status",
        vec![
            PermissionStatus {
                capability: Capability::Microphone,
                grant: Grant::Granted,
            },
            PermissionStatus {
                capability: Capability::SendPaste,
                grant: Grant::Limited {
                    apps: Some(vec!["org.example.mail".into()]),
                },
            },
            PermissionStatus {
                capability: Capability::ReadContext,
                grant: Grant::Denied,
            },
        ],
    );
}

#[test]
fn settings() {
    let changes = vec![
        SettingChange::SetupDone(true),
        SettingChange::InterfaceLanguage(Some(language("ar"))),
        SettingChange::Theme(Theme::Dark),
        SettingChange::Shortcut(Shortcut::new([], "F9")),
        SettingChange::PressMode(PressMode::Toggle),
        SettingChange::KeyHints(false),
        SettingChange::DictationLanguages(vec![language("en"), language("pt-BR")]),
        SettingChange::Model(ModelChoice::Pack {
            id: "example-en-uk".into(),
        }),
        SettingChange::Microphone(Some("mic-1".into())),
        SettingChange::Cleanup(Cleanup::Off),
        SettingChange::ReadNearbyText(false),
        SettingChange::RetentionDays(30),
        SettingChange::BarSpot(BarSpot::TopLeft),
        SettingChange::PressEnter(true),
        SettingChange::HideIdleBar(true),
        SettingChange::CrashReports(Consent::Yes),
        SettingChange::StartAtLogin(false),
        SettingChange::Sounds(false),
        SettingChange::AutoUpdate(false),
    ];
    let mut changed = Settings::for_platform(Platform::Windows);
    changes.iter().cloned().for_each(|c| changed.apply(c));
    check("setting_change", changes);
    check(
        "settings",
        vec![
            Settings::for_platform(Platform::Windows),
            Settings::for_platform(Platform::Mac),
            changed.clone(),
        ],
    );

    assert_eq!(
        Settings::from_json(&changed.to_json().unwrap()).unwrap(),
        changed
    );
    let newer = changed
        .to_json()
        .unwrap()
        .replace("\"schema_version\":1", "\"schema_version\":2");
    assert_eq!(
        Settings::from_json(&newer).unwrap_err().code,
        ErrorCode::StorageTooNew
    );
}

#[test]
fn stored_data() {
    check("dictation", vec![dictation()]);
    check("history_query", vec![HistoryQuery::default()]);
    check(
        "history_page",
        vec![HistoryPage {
            items: vec![dictation()],
            has_more: false,
        }],
    );
    check(
        "transcript",
        vec![Transcript {
            text: "um hello".into(),
            language: language("en"),
            took_ms: 150,
        }],
    );
    check(
        "dictionary_entry",
        vec![DictionaryEntry {
            id: 1,
            term: "Priya".into(),
            sounds_like: Some("pria".into()),
            language: None,
            source: EntrySource::User,
            created_at: 1_800_000_000_000,
        }],
    );
    check(
        "dictionary_draft",
        vec![DictionaryDraft {
            term: "Priya".into(),
            sounds_like: None,
            language: Some(language("en")),
        }],
    );
}

#[test]
fn packs() {
    check(
        "pack_status",
        vec![
            PackStatus::Available,
            PackStatus::Waiting,
            PackStatus::Downloading {
                done_bytes: 10,
                total_bytes: 20,
            },
            PackStatus::Checking,
            PackStatus::Stopped {
                code: ErrorCode::Offline,
                percent: 48,
                retrying: true,
            },
            PackStatus::Installed {
                update_available: false,
            },
        ],
    );
}

#[test]
fn session() {
    check(
        "phase",
        vec![
            Phase::Idle,
            Phase::Arming,
            Phase::Listening,
            Phase::Finishing,
            Phase::Transcribing,
            Phase::Cleaning,
            Phase::Delivering,
            Phase::Cancelled,
            Phase::Failed {
                code: ErrorCode::EngineTimeout,
            },
        ],
    );
}

#[test]
fn reports() {
    let report = CrashReport {
        kind: FaultKind::EngineExit,
        code: Some(ErrorCode::EngineCrashed),
        frames: vec![CodeFrame {
            function: Some(code("loosetype_session::run")),
            file: code("crates/session/src/lib.rs"),
            line: 42,
        }],
        app_version: code("0.1.0"),
        platform: Platform::Windows,
        system_version: code("10.0.26100"),
        architecture: code("x86_64"),
        interface_language: language("en"),
        engine: Some("example".into()),
        pack: Some("example-en-uk".into()),
        exit_code: Some(-1),
    };
    check(
        "sent_report",
        vec![SentReport {
            sent_at: 1_800_000_000_000,
            report,
        }],
    );
    assert!(serde_json::from_str::<CodeName>("\"what the user said\"").is_err());
}

#[test]
fn app() {
    check(
        "app_event",
        vec![
            AppEvent::Bar {
                state: BarState::Idle,
            },
            AppEvent::Level { percent: 50 },
            AppEvent::Settings {
                settings: Settings::for_platform(Platform::Mac),
            },
            AppEvent::HistoryChanged,
            AppEvent::DictionaryChanged,
            AppEvent::MicrophonesChanged,
            AppEvent::PermissionsChanged,
            AppEvent::Pack {
                progress: PackProgress {
                    id: "example-en-uk".into(),
                    status: PackStatus::Checking,
                },
            },
            AppEvent::Update {
                state: UpdateState::None,
            },
            AppEvent::Open {
                screen: Screen::Settings,
            },
        ],
    );
    check(
        "app_info",
        vec![AppInfo {
            version: "0.1.0".into(),
            api_version: APP_API_VERSION,
            platform: Platform::Mac,
            suggested_shortcuts: Platform::Mac.suggested_shortcuts(),
            memory_mb: 16_384,
        }],
    );
}

#[test]
fn errors() {
    check("error_code", ErrorCode::ALL.to_vec());
    let error = Error::with_detail(ErrorCode::StorageFailed, "near \"what the user said\"");
    assert_eq!(
        serde_json::to_value(&error).unwrap(),
        Value::from_iter([("code", "storage_failed")])
    );
    assert!(!format!("{error} {error:?}").contains("user"));
}

#[test]
fn updates() {
    check(
        "update_state",
        vec![
            UpdateState::None,
            UpdateState::Downloading { percent: 40 },
            UpdateState::Ready {
                version: "0.2.0".into(),
            },
            UpdateState::Failed {
                code: ErrorCode::DownloadFailed,
            },
        ],
    );
}
