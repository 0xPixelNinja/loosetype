//! Starting with the computer. Only Windows and macOS have it.

#[cfg(any(windows, test))]
mod entry;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
pub use mac::SystemStartup;
#[cfg(windows)]
pub use windows::SystemStartup;

/// Windows passes this when it starts the app, which then opens no window. macOS cannot pass
/// arguments to a login item.
pub const HIDDEN_ARGUMENT: &str = "--hidden";
