use serde::{Deserialize, Serialize};
use specta::Type;

use crate::ErrorCode;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UpdateState {
    /// Nothing newer is known.
    #[default]
    None,
    Downloading {
        percent: u8,
    },
    /// Checked and waiting. It is installed on quit, or by `AppService::restart_to_update`.
    Ready {
        version: String,
    },
    Failed {
        code: ErrorCode,
    },
}
