use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{Modifier, Shortcut};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Windows,
    Mac,
    Linux,
}

impl Platform {
    pub const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::Mac
        } else {
            Self::Linux
        }
    }

    /// The key to hold until the user picks another one.
    pub fn default_shortcut(self) -> Shortcut {
        match self {
            Self::Mac => Shortcut::new([Modifier::Alt], "Space"),
            Self::Windows => Shortcut::new([Modifier::Ctrl, Modifier::Meta], ""),
            Self::Linux => Shortcut::new([], "ControlRight"),
        }
    }

    /// The keys offered in settings, default first.
    pub fn suggested_shortcuts(self) -> Vec<Shortcut> {
        let others: &[&str] = match self {
            Self::Mac => &["MetaRight", "F5"],
            Self::Windows => &["ControlRight", "F9"],
            Self::Linux => &["F9", "CapsLock"],
        };
        std::iter::once(self.default_shortcut())
            .chain(others.iter().map(|key| Shortcut::new([], key)))
            .collect()
    }
}
