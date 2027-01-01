//! Crash reports built from an allow-list.

mod event;
mod panic;
mod queue;
mod reporter;
mod send;

pub use panic::install_panic_hook;
pub use reporter::CrashReporter;
