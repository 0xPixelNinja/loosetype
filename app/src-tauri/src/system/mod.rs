//! The parts of this system.

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod maximize;
#[cfg(target_os = "macos")]
mod native_menu;
#[cfg(windows)]
mod popup;
#[cfg(windows)]
mod windows;

use std::sync::Arc;

use loosetype_contracts::{
    CodeName, ContextReader, HotkeySource, Permissions, TargetProbe, TextDelivery,
};

#[cfg(target_os = "macos")]
pub use mac::{Guide, about_to_quit, computer, guide, guide_view, open_address, overlay, parts};
#[cfg(windows)]
pub use maximize::cover_maximize;
#[cfg(target_os = "macos")]
pub use native_menu::Menus;
#[cfg(windows)]
pub use windows::{
    computer, is_in_front, is_zoomed, open_address, overlay, parts, show_bar_menu, show_tray_menu,
};

pub struct SystemParts {
    pub hotkeys: Box<dyn HotkeySource>,
    pub probe: Arc<dyn TargetProbe>,
    pub context: Arc<dyn ContextReader>,
    pub delivery: Arc<dyn TextDelivery>,
    pub permissions: Arc<dyn Permissions>,
}

/// For a fact that the system does not tell.
pub fn unknown() -> CodeName {
    match CodeName::parse("unknown") {
        Ok(name) => name,
        Err(_) => unreachable!("a plain word is a valid name"),
    }
}
