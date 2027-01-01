//! Crash reports built from an allow-list.

mod event;
mod queue;
mod reporter;
mod send;

pub use reporter::CrashReporter;
