//! Keyboard shortcuts on macOS. A key with modifiers is a registered system shortcut and needs
//! no permission. A modifier alone, left and right told apart, and the middle, back and forward
//! mouse buttons are watched with an event tap.
//!
//! `bind` answers `ShortcutTaken` when another program owns the shortcut, or when two bindings
//! are the same. It answers `PermissionDenied` for a watched shortcut without full access, and
//! `ShortcutUnsupported` for a pair of modifiers, `CapsLock`, `Fn` and any other name that has
//! no Mac key here. `Fn` is left out because macOS does its own thing with it (emoji, input
//! source or Apple's dictation), and no documented way keeps it from doing so.
//!
//! A registered key is taken from every program, so `Escape` bound alone as the cancel key is
//! registered only while the dictation key is held or a dictation records.
//!
//! The press of a watched mouse button does not reach other programs. A watched modifier does,
//! with every shortcut it is part of.
//!
//! `OtherKey` is sent while a watched modifier is held. Secure input hides other keys, then it
//! stays away. `Lost` is sent with `HookRemoved` or `PermissionRemoved`, and the tap comes
//! back by itself with the permission. A missed release of a registered shortcut shows in
//! `poll_down`.

// The decisions are plain Rust, so their tests run on every system.
#[cfg(any(target_os = "macos", test))]
mod keys;
#[cfg(any(target_os = "macos", test))]
mod shortcuts;
#[cfg(target_os = "macos")]
mod system;
#[cfg(target_os = "macos")]
mod tap;
#[cfg(any(target_os = "macos", test))]
mod watch;

#[cfg(target_os = "macos")]
pub use system::{MacHotkeys, OnMain};

#[cfg(not(any(target_os = "macos", test)))]
use loosetype_contracts as _;
