//! User text never comes out in a log, an error or what an engine prints.
#![allow(clippy::unwrap_used)]

use std::io::Read;
use std::process::Stdio;

use loosetype_contracts::protocol::*;
use loosetype_contracts::*;
use loosetype_testkit::*;
use tracing::{error, info};

fn marked() -> Private<String> {
    Private::from(MARKER)
}

#[test]
fn the_check_itself_finds_a_leak() {
    let logs = LogCapture::start();
    info!("{}", marked().expose());
    let output = logs.bytes();
    assert!(std::panic::catch_unwind(|| assert_unmarked(&output)).is_err());
}

#[test]
fn nothing_that_holds_user_text_can_be_logged() {
    let logs = LogCapture::start();
    let store = MemoryStore::default();
    let desktop = FakeDesktop::default();
    let target = Target {
        app_id: Some(marked()),
        app_name: Some(marked()),
        ..FakeDesktop::window(1)
    };
    desktop.focus(target.clone());
    let context = ContextResult::Text {
        before: marked(),
        selected: marked(),
        after: marked(),
    };
    let new = NewDictation {
        id: "a".into(),
        started_at: 0,
        app_id: Some(marked()),
        app_name: Some(marked()),
        error: None,
    };
    let audio = EncodedAudio {
        codec: Codec::Wav,
        duration_ms: 1,
        bytes: Private::new(MARKER.as_bytes().to_vec()),
    };
    let pack = installed(example_manifest().packs.remove(1));
    let request = TranscribeRequest {
        samples: Private::new(samples::speech_like(20)),
        languages: vec![LanguageTag::parse("en").unwrap()],
        phrases: vec![marked()],
    };
    let engine = FakeTranscriber::answering(MARKER);
    let transcript = engine.transcribe(&pack, &request).unwrap();
    store.save_recording(&new, &audio, 14).unwrap();
    store
        .save_transcript(&new.id, &transcript, Some(&marked()), &pack)
        .unwrap();
    store.save_context(&new.id, &context).unwrap();
    let draft = DictionaryDraft {
        term: marked(),
        sounds_like: Some(marked()),
        language: None,
    };
    let word = store.add_word(&draft, 0).unwrap();
    let repeated = store.add_word(&draft, 0).unwrap_err();
    let query = HistoryQuery {
        search: marked(),
        ..HistoryQuery::default()
    };
    let delivery = desktop.deliver(&marked(), &target, DeliverMode::Paste);
    let device = Device {
        name: marked(),
        ..FakeAudio::device()
    };
    let grant = Grant::Limited {
        apps: Some(vec![marked()]),
    };
    let failure = Error::with_detail(ErrorCode::StorageFailed, MARKER);
    let options = CleanOptions {
        language: transcript.language.clone(),
        cleanup: Cleanup::Light,
        dictionary: vec![word.clone()],
        before: Some(marked()),
        after: Some(marked()),
        single_line: false,
    };
    let message = WorkerMessage::Result {
        id: 1,
        text: marked(),
        language: transcript.language.clone(),
        took_ms: 1,
    };

    info!(
        ?new,
        ?audio,
        ?request,
        ?transcript,
        ?context,
        ?target,
        ?delivery
    );
    info!(?word, ?draft, ?query, ?device, ?grant, ?options, ?message);
    info!(history = ?store.history(&query).unwrap(), typed = ?desktop.typed());
    info!(frame = ?AudioEvent::Frame(Private::new(vec![0.1])));
    error!(%failure, ?failure, %repeated, "failed");
    assert!(!logs.bytes().is_empty());
    assert_unmarked(&logs.bytes());

    let panic = std::panic::catch_unwind(|| {
        panic!("{:?}", Error::with_detail(ErrorCode::Internal, MARKER));
    });
    let message = panic.unwrap_err().downcast::<String>().unwrap();
    assert_unmarked(message.as_bytes());
}

#[test]
fn an_engine_prints_no_user_text() {
    let mut child = fake_engine_command(EngineFault::CrashOnTranscribe, None)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let request = HostMessage::Transcribe {
        id: 1,
        languages: vec![LanguageTag::parse("en").unwrap()],
        phrases: vec![marked()],
    };
    write_frame(child.stdin.as_mut().unwrap(), &request, &[]).unwrap();
    let mut printed = Vec::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_end(&mut printed)
        .unwrap();
    child.wait().unwrap();
    assert_unmarked(&printed);
}
