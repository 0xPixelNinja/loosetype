//! Runs one dictation from key press to delivered text.
//!
//! One thread owns the state. It handles keys, buttons and microphone events and never blocks:
//! the microphone has a thread of its own, and everything else that can wait runs as a job.
//!
//! Each dictation has its own `Phase`. A new one starts while earlier ones are processed; they
//! are transcribed one at a time and delivered in the order they were spoken. Only one records.
//! While a held key records it, nothing is pasted: the paste would meet the held keys.
//!
//! A press of the dictation key:
//! - while nothing records, starts a recording, unless `limits::MAX_WAITING` wait: the bar then
//!   says so;
//! - while listening with "press again to stop", ends the recording;
//! - while the same key is believed to be held, ends it too: its release was missed;
//! - while the pointer holds the bar, is ignored.
//!
//! A cancel takes the recording under way, or else the newest one being processed. It is ignored
//! once that text is on its way into the other app, so the bar never says "cancelled" about text
//! that was typed.

mod capture;
mod controls;
mod core;
mod cues;
mod gate;
mod handle;
mod hint;
mod language;
mod lookups;
mod message;
mod parts;
mod pipeline;
mod queue;
mod quit;
mod recovered;
mod report;
mod runtime;
mod save;

#[cfg(test)]
mod tests;

pub use handle::Session;
pub use parts::{Devices, Services};
