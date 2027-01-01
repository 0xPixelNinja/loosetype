//! Speech engine program for sherpa-onnx. It runs Parakeet v3 on the processor and speaks
//! `contracts::protocol` on stdin and stdout.

mod chunks;
mod engine;
mod exit;
mod parakeet;
mod stdout;

use std::io;
use std::panic;

use loosetype_worker::{Identity, serve};

fn main() {
    // A panic message can quote user text, and a dead engine thread must not leave a process
    // that never answers. The app restarts a worker that ends.
    panic::set_hook(Box::new(|_| exit::now(101)));
    let identity = Identity {
        engine: "sherpa".into(),
        version: env!("CARGO_PKG_VERSION"),
    };
    // Before the first call into the native libraries, which print to stdout.
    let Ok(frames) = stdout::claim() else {
        exit::now(1);
    };
    let engine = engine::Sherpa::default();
    let served = serve(identity, engine, io::stdin().lock(), frames);
    exit::now(u8::from(served.is_err()));
}
