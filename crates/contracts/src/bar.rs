use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{CopyReason, Delivery, DictationId, ErrorCode, LanguageTag, Private, Result, limits};

/// Help at the moment it is of use. The session decides when, in its `hint` module.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Hint {
    /// Set to hold, and the key was only tapped. Offers `PressMode::Toggle`.
    HoldToTalk,
    /// Set to press on and press off, and the key was held and let go. Offers `PressMode::Hold`.
    StillListening,
    /// The offer was taken, so the key works like this now.
    NowPress,
    NowHold,
}

impl Hint {
    pub fn shown_ms(self) -> u32 {
        match self {
            Self::HoldToTalk | Self::StillListening => limits::BAR_ACTION_MS,
            Self::NowPress | Self::NowHold => limits::BAR_DONE_MS,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ListeningHint {
    /// Nothing was heard for `limits::NO_SOUND_HINT_MS`.
    NoSound {
        /// The name of the microphone that is really open.
        microphone: Private<String>,
    },
    /// `limits::TIME_WARNING_MS` are left.
    TimeAlmostUp,
    Help {
        hint: Hint,
    },
}

/// What the floating bar shows. It carries no dictated text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BarState {
    #[default]
    Idle,
    /// `press_to_stop` is false while a key is held. Sent again with the new `language` when the
    /// user changes it during the recording.
    Listening {
        language: LanguageTag,
        press_to_stop: bool,
        hint: Option<ListeningHint>,
    },
    Working,
    Typed {
        id: DictationId,
        can_use_original: bool,
    },
    /// The user said "press enter", and whether that was safe could not be told. What they said
    /// before it was typed.
    EnterNotPressed,
    Copied {
        id: DictationId,
        reason: CopyReason,
    },
    /// Offers an undo, which calls `AppService::undo_cancel`.
    Cancelled {
        id: DictationId,
    },
    /// `limits::MAX_WAITING` recordings are still being processed.
    Busy,
    NoMicrophone,
    LanguageMissing {
        language: LanguageTag,
    },
    Downloading {
        language: LanguageTag,
        percent: u8,
    },
    Offline,
    PasswordField,
    /// The key or button went up before the microphone was open, so nothing was recorded.
    MicrophoneStarting,
    Hint {
        hint: Hint,
    },
    Failed {
        id: Option<DictationId>,
        code: ErrorCode,
    },
}

impl BarState {
    /// How long to show this before going back to idle. `None` for a state that ends by itself.
    pub fn shown_ms(&self) -> Option<u32> {
        match self {
            Self::Hint { hint } => Some(hint.shown_ms()),
            Self::Idle | Self::Listening { .. } | Self::Working | Self::Downloading { .. } => None,
            Self::Typed { .. }
            | Self::Busy
            | Self::Offline
            | Self::PasswordField
            | Self::MicrophoneStarting => Some(limits::BAR_DONE_MS),
            Self::Copied { .. }
            | Self::Cancelled { .. }
            | Self::Failed { .. }
            | Self::EnterNotPressed
            | Self::NoMicrophone
            | Self::LanguageMissing { .. } => Some(limits::BAR_ACTION_MS),
        }
    }

    pub fn after(delivery: Delivery, id: DictationId, can_use_original: bool) -> Self {
        match delivery {
            Delivery::Verified | Delivery::Read => Self::Typed {
                id,
                can_use_original,
            },
            Delivery::SentUnconfirmed => Self::Copied {
                id,
                reason: CopyReason::Unconfirmed,
            },
            Delivery::CopiedOnly { reason } => Self::Copied { id, reason },
            Delivery::Failed { code } => Self::Failed { id: Some(id), code },
        }
    }
}

/// Places on the physical screen. They do not mirror in right-to-left languages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum BarSpot {
    TopLeft,
    TopCenter,
    TopRight,
    MiddleLeft,
    MiddleRight,
    BottomLeft,
    #[default]
    BottomCenter,
    BottomRight,
}

/// Size in logical pixels, as measured by the bar's own page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct BarPlacement {
    pub spot: BarSpot,
    pub width: u32,
    pub height: u32,
}

/// Owns the bar's native window, not its content. No call may move the keyboard focus.
pub trait OverlayHost: Send + Sync {
    /// Shows the bar on the screen with the focused window, or moves and resizes it.
    fn show(&self, placement: BarPlacement) -> Result<()>;
    fn hide(&self) -> Result<()>;
    /// Lets the shown bar follow the pointer, also to another screen, for as long as the main
    /// button is down. Then it moves to the nearest place and answers with it. `None` when Escape
    /// or a lost pointer put it back, or when no bar is shown. Blocks, so never call it on the
    /// main thread.
    fn drag(&self) -> Result<Option<BarSpot>>;
    /// Reads a short message through the system's screen reader. Never dictated text.
    fn announce(&self, message: &str) -> Result<()>;
}
