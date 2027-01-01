use std::fmt;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::Private;

macro_rules! error_codes {
    ($($variant:ident = $text:literal),+ $(,)?) => {
        /// Stable names. Add new ones at the end; never rename or reuse one.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
        pub enum ErrorCode {
            $(#[serde(rename = $text)] $variant),+
        }

        impl ErrorCode {
            pub const ALL: &[Self] = &[$(Self::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }
        }
    };
}

error_codes! {
    MicrophoneMissing = "microphone_missing",
    MicrophoneDenied = "microphone_denied",
    MicrophoneBusy = "microphone_busy",
    MicrophoneLost = "microphone_lost",
    NoSpeech = "no_speech",
    PasswordField = "password_field",
    LanguageMissing = "language_missing",
    PackDamaged = "pack_damaged",
    PackTooNew = "pack_too_new",
    EngineMissing = "engine_missing",
    EngineStartFailed = "engine_start_failed",
    EngineCrashed = "engine_crashed",
    EngineTimeout = "engine_timeout",
    EngineProtocol = "engine_protocol",
    ShortcutTaken = "shortcut_taken",
    ShortcutUnsupported = "shortcut_unsupported",
    PermissionDenied = "permission_denied",
    ClipboardUnavailable = "clipboard_unavailable",
    DiskFull = "disk_full",
    StorageFailed = "storage_failed",
    StorageTooNew = "storage_too_new",
    Offline = "offline",
    DownloadFailed = "download_failed",
    DownloadStalled = "download_stalled",
    HashMismatch = "hash_mismatch",
    NotFound = "not_found",
    InvalidInput = "invalid_input",
    Busy = "busy",
    Cancelled = "cancelled",
    Internal = "internal",
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Only the code is ever printed or sent to a window. Messages from the system or from SQLite can
/// quote user text, so they stay in `detail`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Error {
    pub code: ErrorCode,
    #[serde(skip)]
    detail: Private<String>,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(code: ErrorCode) -> Self {
        Self {
            code,
            detail: Private::default(),
        }
    }

    pub fn with_detail(code: ErrorCode, detail: impl fmt::Display) -> Self {
        Self {
            code,
            detail: Private::new(detail.to_string()),
        }
    }

    pub fn detail(&self) -> &Private<String> {
        &self.detail
    }
}

impl From<ErrorCode> for Error {
    fn from(code: ErrorCode) -> Self {
        Self::new(code)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.code.fmt(f)
    }
}

impl std::error::Error for Error {}
