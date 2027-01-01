//! Text near the cursor on macOS, through the Accessibility interface. Nothing is changed in
//! the other app.

#[cfg(any(target_os = "macos", test))]
mod deadline;
#[cfg(any(target_os = "macos", test))]
mod policy;
#[cfg(any(target_os = "macos", test))]
mod text;

#[cfg(target_os = "macos")]
mod ax;
#[cfg(target_os = "macos")]
mod reader;

#[cfg(target_os = "macos")]
pub use reader::MacContextReader;
