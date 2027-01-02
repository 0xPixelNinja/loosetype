use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;

use crate::{
    BarSpot, Cleanup, DeviceId, LanguageTag, PackId, Platform, Shortcut, Versioned, limits,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PressMode {
    #[default]
    Hold,
    Toggle,
}

/// A question with no preselected answer. `NotAsked` counts as no.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Consent {
    #[default]
    NotAsked,
    Yes,
    No,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ModelChoice {
    #[default]
    Automatic,
    Pack {
        id: PackId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Settings {
    pub setup_done: bool,
    /// `None` follows the system.
    pub interface_language: Option<LanguageTag>,
    pub theme: Theme,
    pub shortcut: Shortcut,
    pub press_mode: PressMode,
    /// Whether the bar says so when the key is used the other way than `press_mode`. Off for good
    /// once the user changed the mode there.
    pub key_hints: bool,
    /// Most used first. A dictation uses the first one at the moment its recording ends, so it can
    /// be changed while talking.
    pub dictation_languages: Vec<LanguageTag>,
    pub model: ModelChoice,
    /// `None` picks one automatically.
    pub microphone: Option<DeviceId>,
    pub cleanup: Cleanup,
    /// A spoken "press enter" at the very end presses the key. It can send a message.
    pub press_enter: bool,
    pub read_nearby_text: bool,
    /// 0 keeps nothing, see `expires_at`.
    pub retention_days: u16,
    pub bar_spot: BarSpot,
    pub hide_idle_bar: bool,
    pub crash_reports: Consent,
    /// What the system really does, see `StartAtLogin`.
    pub start_at_login: bool,
    pub sounds: bool,
    /// When off, the app looks for updates only when the user asks.
    pub auto_update: bool,
}

impl Settings {
    pub fn for_platform(platform: Platform) -> Self {
        Self {
            setup_done: false,
            interface_language: None,
            theme: Theme::default(),
            shortcut: platform.default_shortcut(),
            press_mode: PressMode::default(),
            key_hints: true,
            dictation_languages: Vec::new(),
            model: ModelChoice::default(),
            microphone: None,
            cleanup: Cleanup::default(),
            press_enter: false,
            read_nearby_text: true,
            retention_days: limits::DEFAULT_RETENTION_DAYS,
            bar_spot: BarSpot::default(),
            hide_idle_bar: false,
            crash_reports: Consent::default(),
            start_at_login: true,
            sounds: true,
            auto_update: true,
        }
    }

    pub fn apply(&mut self, change: SettingChange) {
        match change {
            SettingChange::SetupDone(v) => self.setup_done = v,
            SettingChange::InterfaceLanguage(v) => self.interface_language = v,
            SettingChange::Theme(v) => self.theme = v,
            SettingChange::Shortcut(v) => self.shortcut = v,
            SettingChange::PressMode(v) => self.press_mode = v,
            SettingChange::KeyHints(v) => self.key_hints = v,
            SettingChange::DictationLanguages(v) => self.dictation_languages = v,
            SettingChange::Model(v) => self.model = v,
            SettingChange::Microphone(v) => self.microphone = v,
            SettingChange::Cleanup(v) => self.cleanup = v,
            SettingChange::PressEnter(v) => self.press_enter = v,
            SettingChange::ReadNearbyText(v) => self.read_nearby_text = v,
            SettingChange::RetentionDays(v) => {
                self.retention_days = v.min(limits::MAX_RETENTION_DAYS);
            }
            SettingChange::BarSpot(v) => self.bar_spot = v,
            SettingChange::HideIdleBar(v) => self.hide_idle_bar = v,
            SettingChange::CrashReports(v) => self.crash_reports = v,
            SettingChange::StartAtLogin(v) => self.start_at_login = v,
            SettingChange::Sounds(v) => self.sounds = v,
            SettingChange::AutoUpdate(v) => self.auto_update = v,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self::for_platform(Platform::current())
    }
}

impl Versioned for Settings {
    const VERSION: u16 = 1;

    /// A setting that is new since the file was written gets its default.
    fn upgrade(_from: u16, mut data: Value) -> Value {
        if let (Some(stored), Ok(Value::Object(defaults))) =
            (data.as_object_mut(), serde_json::to_value(Self::default()))
        {
            for (name, value) in defaults {
                stored.entry(name).or_insert(value);
            }
        }
        data
    }
}

/// One setting at a time, so two open windows cannot overwrite each other.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "name", content = "value", rename_all = "snake_case")]
pub enum SettingChange {
    SetupDone(bool),
    InterfaceLanguage(Option<LanguageTag>),
    Theme(Theme),
    Shortcut(Shortcut),
    PressMode(PressMode),
    KeyHints(bool),
    DictationLanguages(Vec<LanguageTag>),
    Model(ModelChoice),
    Microphone(Option<DeviceId>),
    Cleanup(Cleanup),
    PressEnter(bool),
    ReadNearbyText(bool),
    RetentionDays(u16),
    BarSpot(BarSpot),
    HideIdleBar(bool),
    CrashReports(Consent),
    StartAtLogin(bool),
    Sounds(bool),
    AutoUpdate(bool),
}
