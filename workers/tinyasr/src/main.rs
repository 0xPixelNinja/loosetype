//! Speech engine program for TinyASR.

use std::io;
use std::panic;
use std::process::{self, ExitCode};

mod detect;
mod engine;
mod text;

use loosetype_worker::{Identity, serve};

fn main() -> ExitCode {
    // A panic message can quote user text, and a dead engine thread must not leave a process
    // that never answers. The app restarts a worker that ends.
    panic::set_hook(Box::new(|_| process::exit(101)));
    let identity = Identity {
        engine: "tinyasr".into(),
        version: env!("CARGO_PKG_VERSION"),
    };
    let engine = engine::TinyAsr::default();
    match serve(identity, engine, io::stdin().lock(), io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
