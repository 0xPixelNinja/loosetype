use serde::{Deserialize, Serialize};
use specta::Type;

use crate::ErrorCode;

/// Where one dictation is. A new one may start while earlier ones are processed, and each has its
/// own phase. Results are delivered in the order they were spoken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Phase {
    #[default]
    Idle,
    /// The microphone is opening and the field is being checked. Samples stay in memory and are
    /// dropped if the field turns out to be a password field.
    Arming,
    Listening,
    /// The tail is being recorded and the audio saved.
    Finishing,
    Transcribing,
    Cleaning,
    Delivering,
    Cancelled,
    Failed {
        code: ErrorCode,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    KeyUp,
    /// The system says the key is up although no release arrived.
    KeyFoundUp,
    PressedAgain,
    Button,
    TimeLimit,
    ShortcutLost,
    /// The screen is locked, or Windows shows its administrator prompt. They look the same.
    InputDesktopUnavailable,
    Sleep,
    MicrophoneLost,
    /// Focus moved into a password field. What came before is kept and only copied.
    PasswordField,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SessionInput {
    Start,
    /// Transcribe a saved recording again. The result is copied, never pasted.
    Retry,
    /// Real samples arrived and the field is not a password field.
    Ready,
    Stop(StopReason),
    /// The recording is on disk.
    AudioSaved,
    Transcribed,
    Cleaned,
    Delivered,
    /// A recording of `limits::CANCEL_KEEP_MS` or more is saved and then deleted, so that it can be
    /// undone.
    Cancel,
    Fail(ErrorCode),
    /// The result was shown long enough.
    Reset,
}

impl Phase {
    pub fn is_active(self) -> bool {
        !matches!(self, Self::Idle | Self::Cancelled | Self::Failed { .. })
    }

    /// The next phase, or `None` when the input does not belong here and must be ignored.
    pub fn next(self, input: SessionInput) -> Option<Self> {
        use SessionInput as In;
        Some(match (self, input) {
            (Self::Idle | Self::Cancelled | Self::Failed { .. }, In::Start) => Self::Arming,
            (Self::Idle | Self::Cancelled | Self::Failed { .. }, In::Retry) => Self::Transcribing,
            (Self::Arming, In::Ready) => Self::Listening,
            (Self::Arming, In::Stop(StopReason::PasswordField)) => Self::Failed {
                code: ErrorCode::PasswordField,
            },
            (Self::Arming, In::Stop(_)) => Self::Cancelled,
            (Self::Listening, In::Stop(_)) => Self::Finishing,
            (Self::Finishing, In::AudioSaved) => Self::Transcribing,
            (Self::Transcribing, In::Transcribed) => Self::Cleaning,
            (Self::Cleaning, In::Cleaned) => Self::Delivering,
            (Self::Delivering, In::Delivered) => Self::Idle,
            (Self::Cancelled | Self::Failed { .. }, In::Reset) => Self::Idle,
            (phase, In::Cancel) if phase.is_active() => Self::Cancelled,
            (phase, In::Fail(code)) if phase.is_active() => Self::Failed { code },
            _ => return None,
        })
    }
}
