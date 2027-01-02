//! The `.bin` files are complete byte streams. An engine in any language can be tested with them.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use loosetype_contracts::protocol::*;
use loosetype_contracts::*;
use proptest::prelude::*;
use serde::{Serialize, de::DeserializeOwned};

fn check<T>(name: &str, messages: Vec<(T, Vec<u8>)>)
where
    T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let mut bytes = Vec::new();
    for (message, payload) in &messages {
        write_frame(&mut bytes, message, payload).unwrap();
    }
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("fixtures/protocol/{name}"));
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        std::fs::write(&path, &bytes).unwrap();
    }
    let stored = std::fs::read(&path).unwrap();
    assert!(
        stored == bytes,
        "{name}: run `just generate` if this change is wanted"
    );

    let mut input = stored.as_slice();
    for (message, payload) in messages {
        let frame: Frame<T> = read_frame(&mut input).unwrap().unwrap();
        assert_eq!(frame.message, message);
        assert!(frame.payload.expose() == &payload);
    }
    assert!(read_frame::<T>(&mut input).unwrap().is_none());
}

#[test]
fn host_to_worker() {
    check(
        "host.bin",
        vec![
            (
                HostMessage::Hello {
                    protocol: PROTOCOL_VERSION,
                },
                vec![],
            ),
            (
                HostMessage::Load {
                    id: 1,
                    pack: "example-en-uk".into(),
                    files: vec![EngineFile {
                        role: "model".into(),
                        path: "packs/en-uk.bin".into(),
                    }],
                    threads: 4,
                },
                vec![],
            ),
            (
                HostMessage::Transcribe {
                    id: 2,
                    languages: vec![LanguageTag::parse("en").unwrap()],
                    phrases: vec!["Priya".into()],
                },
                samples_to_bytes(&[0.0, 0.5, -0.5, 1.0]),
            ),
            (
                HostMessage::Detect {
                    id: 3,
                    languages: vec![LanguageTag::parse("de").unwrap()],
                },
                samples_to_bytes(&[0.25]),
            ),
            (HostMessage::Cancel { id: 2 }, vec![]),
            (HostMessage::Shutdown, vec![]),
        ],
    );
}

#[test]
fn worker_to_host() {
    check(
        "worker.bin",
        vec![
            (
                WorkerMessage::Ready {
                    protocol: PROTOCOL_VERSION,
                    engine: "example".into(),
                    engine_version: "0.1.0".into(),
                },
                vec![],
            ),
            (WorkerMessage::Loaded { id: 1, took_ms: 80 }, vec![]),
            (
                WorkerMessage::Result {
                    id: 2,
                    text: "hello Priya".into(),
                    language: LanguageTag::parse("en").unwrap(),
                    took_ms: 150,
                },
                vec![],
            ),
            (
                WorkerMessage::Detected {
                    id: 3,
                    guess: Some(Guess {
                        language: LanguageTag::parse("de").unwrap(),
                        share_permille: 987,
                    }),
                    took_ms: 12,
                },
                vec![],
            ),
            (
                WorkerMessage::Error {
                    id: Some(2),
                    code: ErrorCode::Cancelled,
                },
                vec![],
            ),
            (
                WorkerMessage::Error {
                    id: None,
                    code: ErrorCode::EngineProtocol,
                },
                vec![],
            ),
        ],
    );
}

#[test]
fn stray_text_is_an_error_not_a_huge_read() {
    let error = read_frame::<WorkerMessage>(&mut &b"Loading model...\n"[..]).unwrap_err();
    assert_eq!(error.code, ErrorCode::EngineProtocol);
}

#[test]
fn a_cut_frame_is_an_error() {
    let mut bytes = Vec::new();
    write_frame(
        &mut bytes,
        &WorkerMessage::Loaded { id: 1, took_ms: 1 },
        &[],
    )
    .unwrap();
    for len in 1..bytes.len() {
        assert!(
            read_frame::<WorkerMessage>(&mut &bytes[..len]).is_err(),
            "cut at {len}"
        );
    }
}

#[test]
fn the_longest_dictation_fits() {
    let bytes = (limits::MAX_DICTATION_MS + limits::TAIL_MS) / 1000 * limits::SAMPLE_RATE * 4;
    assert!(bytes < MAX_PAYLOAD_BYTES);
}

proptest! {
    #[test]
    fn never_panics_on_any_bytes(bytes: Vec<u8>) {
        let _ = read_frame::<WorkerMessage>(&mut bytes.as_slice());
    }
}
