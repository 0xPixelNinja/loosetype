//! Clipboard and target app on macOS, without full access: the text is copied and the user
//! presses Cmd+V. No keys are sent and no other app is looked into.
//!
//! The rules that need no Mac are also built for tests on other systems.

#[cfg(any(target_os = "macos", test))]
mod apps;
#[cfg(any(target_os = "macos", test))]
mod policy;
#[cfg(any(target_os = "macos", test))]
mod text;

#[cfg(target_os = "macos")]
mod ax;
#[cfg(target_os = "macos")]
mod clipboard;
#[cfg(target_os = "macos")]
mod delivery;
#[cfg(target_os = "macos")]
mod probe;

#[cfg(target_os = "macos")]
pub use delivery::MacDelivery;
#[cfg(target_os = "macos")]
pub use probe::MacProbe;
