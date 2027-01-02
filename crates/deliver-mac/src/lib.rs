//! Clipboard, paste and target window on macOS. With full access the text is pasted; without it
//! the text is copied and the user presses Cmd+V.
//!
//! Of another app only the identity of its front windows and the role of the focused element are
//! asked for. Its text is read only where we have just typed, to see whether it arrived.
//!
//! The rules that need no Mac are also built for tests on other systems.

#[cfg(any(target_os = "macos", test))]
mod apps;
#[cfg(any(target_os = "macos", test))]
mod closing;
#[cfg(any(target_os = "macos", test))]
mod layout;
#[cfg(any(target_os = "macos", test))]
mod policy;
#[cfg(any(target_os = "macos", test))]
mod receipt;
#[cfg(any(target_os = "macos", test))]
mod text;

#[cfg(target_os = "macos")]
mod ax;
#[cfg(target_os = "macos")]
mod clipboard;
#[cfg(target_os = "macos")]
mod delivery;
#[cfg(target_os = "macos")]
mod keys;
#[cfg(target_os = "macos")]
mod main_thread;
#[cfg(target_os = "macos")]
mod probe;
#[cfg(target_os = "macos")]
mod windows;

#[cfg(target_os = "macos")]
pub use delivery::MacDelivery;
#[cfg(target_os = "macos")]
pub use probe::MacProbe;
