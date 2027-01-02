//! The program itself, as the app runs it.
#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::Duration;

use loosetype_contracts::protocol::{
    HostMessage, PROTOCOL_VERSION, WorkerMessage, read_frame, samples_to_bytes, write_frame,
};
use loosetype_contracts::{EngineFile, ErrorCode, LanguageTag};
use loosetype_testkit::samples::{silence, speech_like};
use loosetype_testkit::{MARKER, assert_unmarked};

const FILES: [(&str, &str); 4] = [
    ("encoder", "encoder.int8.onnx"),
    ("decoder", "decoder.int8.onnx"),
    ("joiner", "joiner.int8.onnx"),
    ("tokens", "tokens.txt"),
];

fn start() -> Child {
    Command::new(env!("CARGO_BIN_EXE_loosetype-worker-sherpa"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// Closes the input and returns the exit state, what was left on stdout and all of stderr.
fn close(mut worker: Child) -> (ExitStatus, Vec<u8>, Vec<u8>) {
    drop(worker.stdin.take());
    let output = worker.wait_with_output().unwrap();
    (output.status, output.stdout, output.stderr)
}

fn ask(worker: &mut Child, message: &HostMessage, payload: &[u8]) -> WorkerMessage {
    write_frame(worker.stdin.as_mut().unwrap(), message, payload).unwrap();
    read_frame(worker.stdout.as_mut().unwrap())
        .unwrap()
        .unwrap()
        .message
}

fn load(dir: &Path) -> HostMessage {
    HostMessage::Load {
        id: 1,
        pack: "parakeet".into(),
        files: FILES
            .iter()
            .map(|(role, name)| EngineFile {
                role: (*role).to_owned(),
                path: dir.join(name),
            })
            .collect(),
        threads: 0,
    }
}

#[test]
fn answers_hello_and_ends_when_stdin_closes() {
    let mut worker = start();
    let hello = HostMessage::Hello {
        protocol: PROTOCOL_VERSION,
    };
    assert!(matches!(
        ask(&mut worker, &hello, &[]),
        WorkerMessage::Ready { .. }
    ));
    let (status, rest, _) = close(worker);
    assert!(status.success());
    assert!(rest.is_empty());
}

#[test]
fn reports_a_damaged_pack_without_printing_its_path() {
    let mut worker = start();
    let missing = PathBuf::from(MARKER);
    assert_eq!(
        ask(&mut worker, &load(&missing), &[]),
        WorkerMessage::Error {
            id: Some(1),
            code: ErrorCode::PackDamaged
        }
    );
    let (status, _, stderr) = close(worker);
    assert!(status.success());
    assert_unmarked(&stderr);
}

#[test]
fn refuses_input_that_is_not_the_protocol() {
    let mut worker = start();
    worker
        .stdin
        .as_mut()
        .unwrap()
        .write_all(MARKER.as_bytes())
        .unwrap();
    let mut answer = Vec::new();
    worker
        .stdout
        .as_mut()
        .unwrap()
        .read_to_end(&mut answer)
        .unwrap();
    let frame = read_frame::<WorkerMessage>(&mut answer.as_slice())
        .unwrap()
        .unwrap();
    assert_eq!(
        frame.message,
        WorkerMessage::Error {
            id: None,
            code: ErrorCode::EngineProtocol
        }
    );
    let (status, _, stderr) = close(worker);
    assert!(!status.success());
    assert_unmarked(&stderr);
}

#[test]
#[cfg_attr(
    not(model_tests),
    ignore = "needs the model: set LOOSETYPE_SHERPA_MODEL_DIR to its folder"
)]
fn transcribes_with_the_model_and_keeps_stdout_for_frames() {
    let dir = PathBuf::from(std::env::var_os("LOOSETYPE_SHERPA_MODEL_DIR").unwrap());
    let mut worker = start();
    assert!(matches!(
        ask(&mut worker, &load(&dir), &[]),
        WorkerMessage::Loaded { id: 1, .. }
    ));
    let language = LanguageTag::parse("en").unwrap();
    // Nothing, a few samples, silence, a voice-like buzz and a long recording.
    let recordings = [
        Vec::new(),
        vec![0.0; 10],
        silence(3_000),
        speech_like(2_000),
        silence(75_000),
    ];
    for (id, samples) in (2..).zip(recordings) {
        let request = HostMessage::Transcribe {
            id,
            languages: vec![language.clone()],
            phrases: vec![MARKER.into()],
        };
        let answer = ask(&mut worker, &request, &samples_to_bytes(&samples));
        assert!(
            matches!(answer, WorkerMessage::Result { .. }),
            "{id}: {answer:?}"
        );
    }
    let (status, rest, stderr) = close(worker);
    assert!(status.success());
    assert!(rest.is_empty());
    assert_unmarked(&stderr);
}

#[test]
#[cfg_attr(
    not(model_tests),
    ignore = "needs the model: set LOOSETYPE_SHERPA_MODEL_DIR to its folder"
)]
fn ends_cleanly_when_stdin_closes_while_the_library_is_busy() {
    let dir = PathBuf::from(std::env::var_os("LOOSETYPE_SHERPA_MODEL_DIR").unwrap());
    let mut worker = start();
    write_frame(worker.stdin.as_mut().unwrap(), &load(&dir), &[]).unwrap();
    thread::sleep(Duration::from_secs(1));
    assert!(close(worker).0.success(), "closed during a load");

    let mut worker = start();
    ask(&mut worker, &load(&dir), &[]);
    let request = HostMessage::Transcribe {
        id: 2,
        languages: vec![LanguageTag::parse("en").unwrap()],
        phrases: Vec::new(),
    };
    let samples = samples_to_bytes(&speech_like(60_000));
    write_frame(worker.stdin.as_mut().unwrap(), &request, &samples).unwrap();
    thread::sleep(Duration::from_millis(500));
    assert!(close(worker).0.success(), "closed during a transcription");
}
