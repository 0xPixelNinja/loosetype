use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{CopyReason, DeliverMode, ErrorCode, Grant, Private};

/// What a system can say about a field. Without permission a Mac often answers `Unknown`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Known {
    Yes,
    No,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum AppKind {
    #[default]
    Normal,
    Terminal,
    RemoteDesktop,
    PasswordManager,
}

/// The window and field that had focus. It never holds a window title or a web address.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Target {
    /// Bundle ID on a Mac, program file name on Windows. `None` when nothing has focus.
    pub app_id: Option<Private<String>>,
    pub app_name: Option<Private<String>>,
    /// Identifies the window for this run of the system only. Opaque outside the probe.
    pub window: Option<u64>,
    /// Identifies the field for as long as it has focus, in the same way. `None` when the system
    /// does not say.
    pub field: Option<u64>,
    pub kind: AppKind,
    pub elevated: bool,
    /// Marked as a password field, or the system's secure input is on.
    pub password: Known,
    /// Whether the focused element takes text. `No` stops a paste, so answer it only when certain:
    /// many web editors describe their text area wrongly. Otherwise answer `Unknown`.
    pub editable: Known,
    /// Whether the focused field keeps line breaks.
    pub multiline: Known,
}

impl Target {
    /// For `CleanOptions::single_line`. In a terminal a line break can run a command.
    pub fn is_single_line(&self) -> bool {
        self.kind == AppKind::Terminal || self.multiline == Known::No
    }

    /// Checked before the first sample is kept, and again while listening.
    pub fn refuses_listening(&self) -> Option<ErrorCode> {
        (self.password == Known::Yes).then_some(ErrorCode::PasswordField)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SameTarget {
    Same,
    Changed,
    Unknown,
}

/// Asks the system which window is in front (`GetForegroundWindow` on Windows). Focus events from
/// our own windows are not evidence: the bar can report focus while another app keeps it.
pub trait TargetProbe: Send + Sync {
    /// Must answer within 50 ms and never on the window thread.
    fn snapshot(&self) -> Target;
    /// Compares the window, not the field, with the one in front now.
    fn is_same(&self, target: &Target) -> SameTarget;
}

/// Decides between pasting and copying. `start` is where the user began to talk, `now` is what
/// has focus when the text is ready. Anything uncertain about the window means copy.
pub fn delivery_mode(start: &Target, now: &Target, same: SameTarget, paste: &Grant) -> DeliverMode {
    let reason = if same != SameTarget::Same {
        CopyReason::WindowChanged
    } else if now.password == Known::Yes {
        CopyReason::PasswordField
    } else if now.elevated {
        CopyReason::AdministratorWindow
    } else if !paste.covers(start.app_id.as_ref()) {
        CopyReason::NoAccess
    } else if now.editable == Known::No {
        CopyReason::NoTextField
    } else {
        return DeliverMode::Paste;
    };
    DeliverMode::CopyOnly { reason }
}
