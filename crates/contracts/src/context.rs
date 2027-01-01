use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{Private, Target};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SkipReason {
    TurnedOff,
    PasswordField,
    Terminal,
    PasswordManager,
    UnknownField,
    NoAccess,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ContextResult {
    Text {
        before: Private<String>,
        selected: Private<String>,
        after: Private<String>,
    },
    Skipped {
        reason: SkipReason,
    },
    /// The app offers no text. This is normal.
    Unavailable,
    TimedOut,
}

pub trait ContextReader: Send + Sync {
    /// Reads at most `limits::CONTEXT_CHARS_EACH_SIDE` on each side of the cursor. Returns within
    /// the deadline even when the other app hangs.
    fn read(&self, target: &Target, deadline_ms: u32) -> ContextResult;
}
