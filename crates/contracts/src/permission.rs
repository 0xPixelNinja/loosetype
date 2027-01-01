use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{Private, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    Microphone,
    GlobalShortcut,
    /// A shortcut that is only a modifier key, or Fn.
    ModifierShortcut,
    SendPaste,
    ReadContext,
}

impl Capability {
    pub const ALL: [Self; 5] = [
        Self::Microphone,
        Self::GlobalShortcut,
        Self::ModifierShortcut,
        Self::SendPaste,
        Self::ReadContext,
    ];
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Grant {
    Granted,
    /// Only some apps. `apps` is `None` when the system does not say which.
    Limited {
        apps: Option<Vec<Private<String>>>,
    },
    Denied,
    Unknown,
}

impl Grant {
    /// Whether it is safe to rely on this grant for one app.
    pub fn covers(&self, app: Option<&Private<String>>) -> bool {
        match self {
            Self::Granted => true,
            Self::Limited { apps: Some(apps) } => app.is_some_and(|app| apps.contains(app)),
            Self::Limited { apps: None } | Self::Denied | Self::Unknown => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PermissionStatus {
    pub capability: Capability,
    pub grant: Grant,
}

pub trait Permissions: Send + Sync {
    /// For one app when `app` is given. A system that needs no permission answers `Granted`.
    fn check(&self, capability: Capability, app: Option<&Private<String>>) -> Grant;
    /// Shows the system's own question, if it has one. Returns before the user answers.
    fn request(&self, capability: Capability) -> Result<()>;
    fn open_settings(&self, capability: Capability) -> Result<()>;
}
