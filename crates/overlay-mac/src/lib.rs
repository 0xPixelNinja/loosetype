//! Window fixes for the floating bar on macOS, and the guide beside System Settings.

#[cfg(target_os = "macos")]
mod announce;
#[cfg(target_os = "macos")]
mod dock;
#[cfg(target_os = "macos")]
mod drag;
#[cfg(target_os = "macos")]
mod fullscreen;
#[cfg(target_os = "macos")]
mod guide;
#[cfg(target_os = "macos")]
mod host;
#[cfg(target_os = "macos")]
mod panel;
#[cfg(any(target_os = "macos", test))]
mod placement;
#[cfg(any(target_os = "macos", test))]
mod stand;
#[cfg(target_os = "macos")]
mod watch;

#[cfg(target_os = "macos")]
pub use guide::{MacGuide, is_split};
#[cfg(target_os = "macos")]
pub use host::MacOverlay;
#[cfg(target_os = "macos")]
pub use stand::Points;
