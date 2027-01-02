//! What the guide beside System Settings and the setup page are told, on every system.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri_specta::Event;

/// Where the list of apps is, seen from the guide.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ListSide {
    Left,
    Right,
    Up,
    Down,
    #[default]
    Nowhere,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type)]
pub struct GuideView {
    /// macOS has two pages for what was one, and asks a longer question. From 27.3 on.
    pub is_split: bool,
    pub list_side: ListSide,
}

impl Default for GuideView {
    fn default() -> Self {
        Self {
            is_split: true,
            list_side: ListSide::default(),
        }
    }
}

/// Sent when the list is somewhere else, seen from the guide.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Event)]
#[serde(transparent)]
pub struct GuideNotice(pub GuideView);

/// Only a Mac has one. Elsewhere the commands do nothing.
pub trait AccessGuide: Send + Sync {
    fn view(&self) -> GuideView;
    /// Shows the guide and waits for the permission, or ends both.
    fn watch(&self, on: bool);
    /// The user closed the guide. The wait goes on.
    fn close(&self);
    /// The size of what the guide's page draws.
    fn resize(&self, width: u16, height: u16);
}

pub type Managed = Arc<dyn AccessGuide>;
