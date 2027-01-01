//! Clipboard, paste and target window on Windows.
//!
//! # What is read from other apps
//!
//! * Never anything from a password field.
//! * To prove that text arrived: the text just before the caret (before the start of a selection),
//!   about one length of the delivered text, and up to 10,000 characters more when that much only
//!   repeats the text. A field with a value but no text ranges gives its whole value, at most
//!   200,000 characters. A terminal gives what is on its screen.
//! * The clipboard, to put it back.
//!
//! This happens even when reading nearby text is turned off, because what is read is only compared
//! in memory. It is never stored or logged.
//!
//! The rules that need no Windows are also built for tests on other systems.

#[cfg(any(windows, test))]
mod apps;
#[cfg(any(windows, test))]
mod field;
#[cfg(any(windows, test))]
mod proof;
#[cfg(any(windows, test))]
mod receipt;
#[cfg(any(windows, test))]
mod text;

#[cfg(windows)]
mod clipboard;
#[cfg(windows)]
mod delivery;
#[cfg(windows)]
mod keys;
#[cfg(windows)]
mod probe;
#[cfg(windows)]
mod process;
#[cfg(windows)]
mod uia;

#[cfg(windows)]
pub use delivery::WindowsDelivery;
#[cfg(windows)]
pub use probe::WindowsProbe;
