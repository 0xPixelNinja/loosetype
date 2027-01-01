//! Speech engine program for TinyASR.

use std::io;
use std::panic;
use std::process::{self, ExitCode};

mod engine;
mod serve;
mod text;

fn main() -> ExitCode {
    // A panic message can quote user text, and a dead engine thread must not leave a process
    // that never answers. The app restarts a worker that ends.
    panic::set_hook(Box::new(|_| process::exit(101)));
    let identity = serve::Identity {
        engine: "tinyasr".into(),
        version: env!("CARGO_PKG_VERSION"),
    };
    let engine = engine::TinyAsr::default();
    match serve::serve(identity, engine, io::stdin().lock(), io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
