use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{ErrorCode, Private, Target};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CopyReason {
    WindowChanged,
    NoAccess,
    PasswordField,
    AdministratorWindow,
    NoTextField,
    /// Paste keys were sent, but nothing shows that the app took the text.
    Unconfirmed,
    /// The user asked for a copy, or this is a second try from history.
    Requested,
}

/// What happened to the text. Never report a stronger result than the evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Delivery {
    /// The field was read afterwards and holds the text.
    Verified,
    /// The target app itself read our clipboard after the paste keys. A read by any other program,
    /// such as a clipboard manager, is not evidence.
    Read,
    /// Keys were sent and nothing more is known. The text stays on the clipboard.
    SentUnconfirmed,
    /// Nothing was sent. The text is on the clipboard.
    CopiedOnly { reason: CopyReason },
    /// The text is neither pasted nor copied. It is only in history.
    Failed { code: ErrorCode },
}

impl Delivery {
    /// The bar may say "Typed" only when this is true.
    pub fn is_typed(self) -> bool {
        matches!(self, Self::Verified | Self::Read)
    }

    /// When this is true the old clipboard must not be put back.
    pub fn leaves_text_on_clipboard(self) -> bool {
        matches!(self, Self::SentUnconfirmed | Self::CopiedOnly { .. })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeliverMode {
    Paste,
    /// Types the characters one by one, for apps that refuse a paste.
    Type,
    CopyOnly {
        reason: CopyReason,
    },
}

pub trait TextDelivery: Send + Sync {
    /// Checks the window again right before sending. If it is no longer `to`, or a password field
    /// has focus, the text is copied and nothing is sent. Blocks until the result is known.
    fn deliver(&self, text: &Private<String>, to: &Target, mode: DeliverMode) -> Delivery;
    /// Presses Enter alone, once. In a chat this sends the message, so it is pressed only when the
    /// same window and field as in `to` surely have focus, no password field, and no modifier is
    /// down. False when nothing was pressed.
    fn press_enter(&self, to: &Target) -> bool;
}
