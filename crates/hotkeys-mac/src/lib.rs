//! Keyboard shortcuts on macOS, as registered system shortcuts. They need no permission.
//!
//! `bind` answers `ShortcutTaken` when another program owns the shortcut, or when two bindings
//! are the same. It answers `PermissionDenied` for `Fn` and for a modifier as the key, which
//! only a key listener can see, and `ShortcutUnsupported` for `CapsLock` and any other name
//! that has no Mac key here.
//!
//! A registered key is taken from every program, so `Escape` bound alone as the cancel key is
//! registered only while the dictation key is held or a dictation records.
//!
//! `OtherKey` and `Lost` are never sent. A missed release shows in `poll_down`.

// The decisions are plain Rust, so their tests run on every system.
#[cfg(any(target_os = "macos", test))]
mod keys;
#[cfg(any(target_os = "macos", test))]
mod shortcuts;
#[cfg(target_os = "macos")]
mod system;

#[cfg(target_os = "macos")]
pub use system::{MacHotkeys, OnMain};

#[cfg(not(any(target_os = "macos", test)))]
use loosetype_contracts as _;
