//! Window fixes for the floating bar on macOS.

#[cfg(target_os = "macos")]
mod announce;
#[cfg(target_os = "macos")]
mod host;
#[cfg(target_os = "macos")]
mod panel;
#[cfg(any(target_os = "macos", test))]
mod placement;
#[cfg(target_os = "macos")]
mod watch;

#[cfg(target_os = "macos")]
pub use host::MacOverlay;
