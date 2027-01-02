//! Fakes, sample audio and small servers for tests. The app also runs on `FakeApp` until the
//! real parts are joined.
#![allow(clippy::unwrap_used)]

mod app;
pub mod conformance;
mod desktop;
mod engine;
mod identifier;
mod input;
mod marker;
mod pack_server;
mod packs;
mod parts;
pub mod samples;
mod store;

pub use app::{FakeApp, Scene};
pub use desktop::FakeDesktop;
pub use engine::{EngineFault, FakeTranscriber, fake_engine, fake_engine_command};
pub use identifier::FakeIdentifier;
pub use input::{FakeAudio, FakeClock, FakeHotkeys};
pub use marker::{LogCapture, MARKER, assert_unmarked};
pub use pack_server::{PackServer, ServerFault};
pub use packs::{FakePacks, example_manifest, installed};
pub use parts::{FakeOverlay, FakeReporter, FakeSounds, FakeStartup, FakeText, WavCodec};
pub use store::MemoryStore;
