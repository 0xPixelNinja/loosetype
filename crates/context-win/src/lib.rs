//! Text near the cursor on Windows.
#![cfg(any(windows, test))]

mod marks;
mod pool;
#[cfg(windows)]
mod reader;
mod text;
#[cfg(windows)]
mod uia;

#[cfg(windows)]
pub use reader::WindowsContextReader;
#[cfg(windows)]
pub use uia::start_ui_automation;
