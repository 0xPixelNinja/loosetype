//! The program with a real model. `LOOSETYPE_TINYASR_MODELS` names a folder that holds
//! `en-ru-uk.tzf`, `tinylid.bin` and `silero_vad.onnx`.

#![allow(clippy::unwrap_used)]

mod support;

use std::path::PathBuf;

use loosetype_contracts::protocol::{HostMessage, WorkerMessage, samples_to_bytes};
use loosetype_contracts::{ErrorCode, LanguageTag};
use support::Worker;

fn loaded() -> Worker {
    let dir = PathBuf::from(std::env::var_os("LOOSETYPE_TINYASR_MODELS").unwrap());
    let mut worker = Worker::start();
    let answer = worker.load(1, &dir.join("en-ru-uk.tzf"), &dir.join("silero_vad.onnx"));
    assert!(matches!(answer, WorkerMessage::Loaded { id: 1, .. }));
    worker
}

#[test]
#[cfg_attr(
    not(speech_model),
    ignore = "needs a speech model: set LOOSETYPE_TINYASR_MODELS"
)]
fn silence_gives_no_text_in_the_first_language_the_model_has() {
    let mut worker = loaded();
    worker.transcribe(2, &["de", "en-US", "ru"], &[0.0; 16_000]);
    let WorkerMessage::Result { text, language, .. } = worker.receive() else {
        panic!("no result");
    };
    assert_eq!(text.expose(), "");
    assert_eq!(language.as_str(), "en-US");

    worker.transcribe(3, &["de", "ja"], &[0.0; 16_000]);
    let missing = WorkerMessage::Error {
        id: Some(3),
        code: ErrorCode::LanguageMissing,
    };
    assert_eq!(worker.receive(), missing);
    assert!(worker.close().success());
}

#[test]
#[cfg_attr(
    not(speech_model),
    ignore = "needs a speech model: set LOOSETYPE_TINYASR_MODELS"
)]
fn cancels_and_still_works() {
    let mut worker = loaded();
    worker.transcribe(2, &["en"], &vec![0.0; 16_000 * 600]);
    worker.send(&HostMessage::Cancel { id: 2 }, &[]);
    let cancelled = WorkerMessage::Error {
        id: Some(2),
        code: ErrorCode::Cancelled,
    };
    assert_eq!(worker.receive(), cancelled);
    worker.transcribe(3, &["en"], &[0.0; 16_000]);
    assert!(matches!(
        worker.receive(),
        WorkerMessage::Result { id: 3, .. }
    ));
    assert!(worker.close().success());
}

#[test]
#[cfg_attr(
    not(speech_model),
    ignore = "needs a speech model: set LOOSETYPE_TINYASR_MODELS"
)]
fn the_detector_hears_no_language_in_silence() {
    let dir = PathBuf::from(std::env::var_os("LOOSETYPE_TINYASR_MODELS").unwrap());
    let mut worker = Worker::start();
    let lid = dir.join("tinylid.bin");
    let answer = worker.load_as(1, "lid", &lid, &dir.join("silero_vad.onnx"));
    assert!(matches!(answer, WorkerMessage::Loaded { id: 1, .. }));
    let languages = ["en", "de"].map(|l| LanguageTag::parse(l).unwrap());
    let detect = HostMessage::Detect {
        id: 2,
        languages: languages.to_vec(),
    };
    worker.send(&detect, &samples_to_bytes(&[0.0; 16_000]));
    assert!(matches!(
        worker.receive(),
        WorkerMessage::Detected {
            id: 2,
            guess: None,
            ..
        }
    ));
    assert!(worker.close().success());
}
