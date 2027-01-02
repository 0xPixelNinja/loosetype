//! The soft start and stop sounds. Empty on systems other than Windows and macOS.

#[cfg(any(windows, target_os = "macos"))]
mod device;
#[cfg(any(windows, target_os = "macos", test))]
mod player;
#[cfg(any(windows, target_os = "macos", test))]
mod tone;

#[cfg(any(windows, target_os = "macos"))]
pub use device::SystemSounds;
