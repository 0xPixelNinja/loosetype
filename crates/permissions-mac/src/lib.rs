//! Permission checks on macOS.

#[cfg(any(target_os = "macos", test))]
mod policy;

#[cfg(target_os = "macos")]
mod system;

#[cfg(target_os = "macos")]
pub use system::MacPermissions;
