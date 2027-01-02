use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{
    BarPlacement, BarState, Capability, ContextResult, Device, Dictation, DictationId,
    DictionaryDraft, DictionaryEntry, EncodedAudio, ErrorCode, HistoryPage, HistoryQuery,
    LanguageTag, Pack, PackId, PackProgress, PackStatus, PermissionStatus, Platform, Receiver,
    Result, ScreenFault, SentReport, SettingChange, Settings, Shortcut, UpdateState,
};

/// Raise it when a command or event changes shape after the first release.
pub const APP_API_VERSION: u16 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct AppInfo {
    pub version: String,
    pub api_version: u16,
    pub platform: Platform,
    /// Default first.
    pub suggested_shortcuts: Vec<Shortcut>,
    pub memory_mb: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Screen {
    Setup,
    History,
    Dictionary,
    Packs,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum TextVersion {
    Original,
    Cleaned,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PackView {
    pub pack: Pack,
    pub status: PackStatus,
    pub download_bytes: u64,
    /// The automatic choice for the user's languages and this computer.
    pub recommended: bool,
}

/// Sent to both windows. Events say what changed; the window then asks for it, so no dictated
/// text is broadcast.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AppEvent {
    Bar {
        state: BarState,
    },
    /// How loud the speech is, 0 to 100, about 20 times a second.
    Level {
        percent: u8,
    },
    Settings {
        settings: Settings,
    },
    HistoryChanged,
    DictionaryChanged,
    MicrophonesChanged,
    PermissionsChanged,
    Pack {
        progress: PackProgress,
    },
    Update {
        state: UpdateState,
    },
    /// The main window should open this screen.
    Open {
        screen: Screen,
    },
}

/// Every command the screens can call. Each method is one command with the same name.
pub trait AppService: Send + Sync {
    fn subscribe(&self) -> Receiver<AppEvent>;

    fn app_info(&self) -> Result<AppInfo>;
    fn settings(&self) -> Result<Settings>;
    fn change_setting(&self, change: SettingChange) -> Result<Settings>;
    /// The user wants the app to start at login, and the system has it switched off.
    fn login_blocked(&self) -> Result<bool>;
    /// Why the dictation shortcut does not work right now, such as `ShortcutTaken`. `None` while it
    /// works. Ask again after each `Settings` event.
    fn shortcut_problem(&self) -> Result<Option<ErrorCode>>;
    /// Keeps the shortcuts quiet while the user records a new one, so that the window gets every
    /// key. It ends after `limits::SHORTCUT_PAUSE_MS`, so that a window that closes or reloads
    /// cannot leave the app deaf: call it again each second, and with `false` to end it at once.
    fn pause_shortcuts(&self, paused: bool) -> Result<()>;

    fn bar_state(&self) -> Result<BarState>;
    /// The bar's page reports the size of what it drew.
    fn place_bar(&self, placement: BarPlacement) -> Result<()>;
    /// The user picked the bar up. Returns once it is let go, after the new place is saved.
    fn drag_bar(&self) -> Result<()>;
    /// Starts even while earlier dictations are processed. Fails with `Busy`, and the bar says so,
    /// when `limits::MAX_WAITING` wait. `press_to_stop` is false while the pointer holds the bar.
    fn start_dictation(&self, press_to_stop: bool) -> Result<()>;
    /// A short press on the bar turns holding into press-again-to-stop.
    fn keep_listening(&self) -> Result<()>;
    fn stop_dictation(&self) -> Result<()>;
    /// Cancels the running recording, or else the newest one being processed.
    fn cancel_dictation(&self) -> Result<()>;
    /// Brings a cancelled recording back and processes it. The text is copied, never pasted.
    fn undo_cancel(&self, id: DictationId) -> Result<()>;
    /// Replaces the text just typed with the original, or copies it when that is not safe. Works for
    /// the last dictation even when nothing is kept.
    fn use_original(&self, id: DictationId) -> Result<()>;
    /// Copies the final text of the newest dictation that has one, and the bar shows `Copied` with
    /// `Requested`. Like `use_original`, it remembers the last dictation of this run when nothing is
    /// kept, until the user deletes it or the history. `NotFound` when there is none.
    fn copy_last(&self) -> Result<()>;
    /// Shows the native menu at the pointer, for a right-click on the bar. It must never give our
    /// window the focus: the user is typing in another app.
    ///
    /// The tray shows the same entries: Microphone (each device), Language (each of
    /// `dictation_languages`; a choice moves it to the front), Copy last, History, Settings. The
    /// tray adds Update and Quit.
    fn open_bar_menu(&self) -> Result<()>;

    fn history(&self, query: HistoryQuery) -> Result<HistoryPage>;
    fn dictation(&self, id: DictationId) -> Result<Dictation>;
    fn copy_text(&self, id: DictationId, version: TextVersion) -> Result<()>;
    /// `language` overrides the user's languages for this try. The text is copied.
    fn retry_dictation(&self, id: DictationId, language: Option<LanguageTag>) -> Result<()>;
    fn delete_dictation(&self, id: DictationId) -> Result<()>;
    fn undo_delete(&self, id: DictationId) -> Result<()>;
    fn delete_history(&self) -> Result<()>;
    /// What was read near the cursor for one dictation.
    fn context_read(&self, id: DictationId) -> Result<Option<ContextResult>>;
    /// How many dictations a shorter retention would delete.
    fn count_expired(&self, retention_days: u16) -> Result<u32>;
    /// Not a command: served to the main window at `recording://localhost/<id>`.
    fn recording(&self, id: DictationId) -> Result<EncodedAudio>;

    fn dictionary(&self) -> Result<Vec<DictionaryEntry>>;
    fn add_word(&self, draft: DictionaryDraft) -> Result<DictionaryEntry>;
    fn change_word(&self, id: i64, draft: DictionaryDraft) -> Result<DictionaryEntry>;
    fn remove_word(&self, id: i64) -> Result<()>;
    /// Only for the word removed last, which returns to its old place.
    fn undo_remove_word(&self, id: i64) -> Result<()>;

    fn packs(&self) -> Result<Vec<PackView>>;
    /// The packs to offer in setup for these languages on this computer.
    fn recommend_packs(&self, languages: Vec<LanguageTag>) -> Result<Vec<PackId>>;
    fn download_pack(&self, id: PackId) -> Result<()>;
    fn cancel_download(&self, id: PackId) -> Result<()>;
    /// Opens a file dialog. `None` when the user closes it.
    fn import_pack(&self) -> Result<Option<PackId>>;
    fn remove_pack(&self, id: PackId) -> Result<()>;

    fn microphones(&self) -> Result<Vec<Device>>;
    fn permissions(&self) -> Result<Vec<PermissionStatus>>;
    fn request_permission(&self, capability: Capability) -> Result<()>;
    fn open_permission_settings(&self, capability: Capability) -> Result<()>;

    fn open_screen(&self, screen: Screen) -> Result<()>;
    fn update_state(&self) -> Result<UpdateState>;
    /// Looks for an update now and returns when the answer is known: `None`, or `Downloading` while
    /// events report the rest. Fails with `Offline` without a connection.
    fn check_for_update(&self) -> Result<UpdateState>;
    /// Installs a `Ready` update and starts again. Fails with `Busy` during a dictation or while
    /// results wait, and with `NotFound` when no update is ready. Installing on quit also waits for
    /// those results.
    fn restart_to_update(&self) -> Result<()>;
    /// Starts the app again and installs nothing, for a permission the system only tells a new
    /// process about. Fails with `Busy` as `restart_to_update` does.
    fn restart(&self) -> Result<()>;
    /// Opens the public issue form in the browser, with the app version and the system filled in and
    /// nothing else. It sends nothing itself.
    fn report_problem(&self) -> Result<()>;
    fn sent_reports(&self) -> Result<Vec<SentReport>>;
    fn report_fault(&self, fault: ScreenFault) -> Result<()>;
}
