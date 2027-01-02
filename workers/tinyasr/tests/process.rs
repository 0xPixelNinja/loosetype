//! The program as a whole, without a speech model.

#![allow(clippy::unwrap_used)]

mod support;

use std::path::Path;

use loosetype_contracts::ErrorCode;
use loosetype_contracts::protocol::WorkerMessage;
use support::Worker;

fn failed(id: u32, code: ErrorCode) -> WorkerMessage {
    WorkerMessage::Error { id: Some(id), code }
}

#[test]
fn answers_failures_and_ends_when_stdin_closes() {
    let mut worker = Worker::start();
    worker.transcribe(1, &["en"], &[0.0; 16]);
    assert_eq!(worker.receive(), failed(1, ErrorCode::EngineProtocol));

    let missing = Path::new("no-such-file");
    let answer = worker.load(2, missing, missing);
    assert_eq!(answer, failed(2, ErrorCode::PackDamaged));

    let not_a_model = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let answer = worker.load(3, &not_a_model, &not_a_model);
    assert_eq!(answer, failed(3, ErrorCode::PackDamaged));

    let answer = worker.load_as(4, "lid", &not_a_model, &not_a_model);
    assert_eq!(answer, failed(4, ErrorCode::PackDamaged));

    assert!(worker.close().success());
}
