//! Keyboard shortcuts on Windows.
//!
//! `bind` answers `ShortcutTaken` when Windows or another program owns the shortcut, or when two
//! bindings are the same. It answers `ShortcutUnsupported` for `Fn`, `PrintScreen`, `Pause`,
//! `NumpadEnter`, `CapsLock` (holding it would keep switching capitals on and off), any other
//! name that has no Windows key here, and `Ctrl`+`Alt` with a key that types a character with
//! `AltGr` on the layout in use.
//!
//! While the dictation key is held, a cancel key such as `Escape` does not reach other programs.
//!
//! While a modifier that is bound alone is held, `OtherKey` says that another key went down,
//! never which one.
//!
//! `Lost` is sent with `HookRemoved`, `Sleep` or `InputDesktopUnavailable`. Windows has no
//! secure input and no permission to take away.

// The decisions are plain Rust, so their tests run on every system.
#[cfg(any(windows, test))]
mod keys;
#[cfg(any(windows, test))]
mod tracker;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use self::windows::WindowsHotkeys;

#[cfg(not(any(windows, test)))]
use loosetype_contracts as _;
