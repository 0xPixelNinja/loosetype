#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::Stdio;
use std::thread;
use std::time::{Duration, Instant};

use loosetype_contracts::protocol::*;
use loosetype_contracts::*;
use loosetype_testkit::*;

#[test]
fn the_memory_store_keeps_the_rules() {
    conformance::store(MemoryStore::default, MemoryStore::crash);
}

fn transcribe_message() -> HostMessage {
    let languages = vec![LanguageTag::parse("en").unwrap()];
    HostMessage::Transcribe {
        id: 2,
        languages,
        phrases: vec![],
    }
}

/// Runs one engine through hello and one transcription. Returns everything it answered.
fn talk(fault: EngineFault) -> Result<Vec<WorkerMessage>> {
    let mut child = fake_engine_command(fault, None)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let samples = samples_to_bytes(&samples::speech_like(1_000));
    let _ = write_frame(
        &mut input,
        &HostMessage::Hello {
            protocol: PROTOCOL_VERSION,
        },
        &[],
    );
    let _ = write_frame(&mut input, &transcribe_message(), &samples);
    let mut output = child.stdout.take().unwrap();
    let mut answers = Vec::new();
    let result = loop {
        match read_frame(&mut output) {
            Ok(Some(frame)) => answers.push(frame.message),
            Ok(None) => break Ok(answers),
            Err(error) => break Err(error),
        }
        if answers.len() == 2 {
            break Ok(answers);
        }
    };
    drop(input);
    child.wait().unwrap();
    result
}

#[test]
fn a_good_engine_answers_and_ends_with_its_input() {
    let answers = talk(EngineFault::None).unwrap();
    assert!(matches!(
        answers[0],
        WorkerMessage::Ready {
            protocol: PROTOCOL_VERSION,
            ..
        }
    ));
    let WorkerMessage::Result { text, .. } = &answers[1] else {
        unreachable!()
    };
    assert_eq!(text.expose(), "um fake text from 1000 ms");
}

#[test]
fn engine_faults_look_like_real_ones() {
    assert!(talk(EngineFault::CrashAtStart).unwrap().is_empty());
    assert_eq!(talk(EngineFault::CrashOnTranscribe).unwrap().len(), 1);
    for fault in [EngineFault::Rubbish, EngineFault::CutAnswer] {
        assert_eq!(
            talk(fault).unwrap_err().code,
            ErrorCode::EngineProtocol,
            "{fault:?}"
        );
    }
    let answers = talk(EngineFault::WrongVersion).unwrap();
    assert!(!matches!(
        answers[0],
        WorkerMessage::Ready {
            protocol: PROTOCOL_VERSION,
            ..
        }
    ));
}

#[test]
fn a_slow_engine_can_be_cancelled() {
    let mut child = fake_engine_command(EngineFault::Slow(30_000), None)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    let input = child.stdin.as_mut().unwrap();
    write_frame(input, &transcribe_message(), &[]).unwrap();
    write_frame(input, &HostMessage::Cancel { id: 2 }, &[]).unwrap();
    let answer: protocol::Frame<WorkerMessage> =
        read_frame(child.stdout.as_mut().unwrap()).unwrap().unwrap();
    let cancelled = WorkerMessage::Error {
        id: Some(2),
        code: ErrorCode::Cancelled,
    };
    assert_eq!(answer.message, cancelled);
    assert!(started.elapsed() < Duration::from_secs(10));
    drop(child.stdin.take());
    child.wait().unwrap();
}

#[test]
fn a_hanging_engine_still_dies_with_its_input() {
    let mut child = fake_engine_command(EngineFault::Hang, None)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    write_frame(child.stdin.as_mut().unwrap(), &transcribe_message(), &[]).unwrap();
    thread::sleep(Duration::from_millis(100));
    assert!(child.try_wait().unwrap().is_none());
    drop(child.stdin.take());
    child.wait().unwrap();
}

fn get(url: &str, range: &str) -> Vec<u8> {
    let (host, path) = url
        .strip_prefix("http://")
        .unwrap()
        .split_once('/')
        .unwrap();
    let mut stream = TcpStream::connect(host).unwrap();
    write!(
        stream,
        "GET /{path} HTTP/1.1\r\nHost: {host}\r\n{range}\r\n"
    )
    .unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).unwrap();
    answer
}

#[test]
fn the_pack_server_resumes_and_misbehaves_on_request() {
    let server = PackServer::start();
    let url = server.serve("/a.gz", b"0123456789".to_vec());
    assert!(get(&url, "").ends_with(b"\r\n\r\n0123456789"));
    let part = get(&url, "Range: bytes=4-\r\n");
    assert!(part.starts_with(b"HTTP/1.1 206") && part.ends_with(b"\r\n\r\n456789"));
    server.then(ServerFault::CutAfter(3));
    assert!(get(&url, "").ends_with(b"\r\n\r\n012"));
    server.then(ServerFault::IgnoreRange);
    assert!(get(&url, "Range: bytes=4-\r\n").ends_with(b"\r\n\r\n0123456789"));
    server.then(ServerFault::Corrupt);
    assert!(!get(&url, "").ends_with(b"0123456789"));
    server.then(ServerFault::Status(503));
    assert!(get(&url, "").starts_with(b"HTTP/1.1 503"));
    assert_eq!(server.ranges()[1], Some(4));
}

#[test]
fn wav_survives_a_round_trip() {
    let samples = samples::speech_like(500);
    let audio = WavCodec.encode(&samples).unwrap();
    assert_eq!(audio.duration_ms, 500);
    let back = WavCodec.decode(&audio).unwrap();
    assert!(
        samples
            .iter()
            .zip(back.expose())
            .all(|(a, b)| (a - b).abs() < 0.001)
    );
}

fn next_bar(events: &Receiver<AppEvent>) -> BarState {
    loop {
        if let AppEvent::Bar { state } = events.recv_timeout(Duration::from_secs(10)).unwrap() {
            return state;
        }
    }
}

#[test]
fn the_fake_app_runs_a_dictation() {
    let app = FakeApp::new(Scene::Normal);
    let events = app.subscribe();
    app.start_dictation(false).unwrap();
    assert!(matches!(
        next_bar(&events),
        BarState::Listening {
            press_to_stop: false,
            ..
        }
    ));
    assert_eq!(
        app.start_dictation(false).unwrap_err().code,
        ErrorCode::Busy
    );
    app.stop_dictation().unwrap();
    assert_eq!(next_bar(&events), BarState::Working);
    let BarState::Typed { id, .. } = next_bar(&events) else {
        unreachable!()
    };
    let newest = app
        .history(HistoryQuery::default())
        .unwrap()
        .items
        .remove(0);
    assert_eq!(newest.id, id);
}

#[test]
fn the_fake_app_shows_each_refusal() {
    for (scene, expected) in [
        (Scene::PasswordField, BarState::PasswordField),
        (Scene::NoMicrophone, BarState::NoMicrophone),
    ] {
        let app = FakeApp::new(scene);
        app.start_dictation(false).unwrap();
        assert_eq!(app.bar_state().unwrap(), expected);
    }
}

#[test]
fn a_new_recording_starts_while_others_are_processed() {
    let app = FakeApp::new(Scene::Normal);
    for _ in 0..limits::MAX_WAITING {
        app.start_dictation(false).unwrap();
        app.stop_dictation().unwrap();
    }
    assert_eq!(
        app.start_dictation(false).unwrap_err().code,
        ErrorCode::Busy
    );
    assert_eq!(app.bar_state().unwrap(), BarState::Busy);
}

#[test]
fn a_long_recording_can_be_brought_back_after_a_cancel() {
    let app = FakeApp::new(Scene::Normal);
    let count = || app.history(HistoryQuery::default()).unwrap().items.len();
    let before = count();
    app.start_dictation(false).unwrap();
    app.cancel_dictation().unwrap();
    assert!(!matches!(
        app.bar_state().unwrap(),
        BarState::Cancelled { .. }
    ));

    app.start_dictation(false).unwrap();
    thread::sleep(Duration::from_millis(limits::CANCEL_KEEP_MS.into()));
    app.cancel_dictation().unwrap();
    let BarState::Cancelled { id } = app.bar_state().unwrap() else {
        unreachable!()
    };
    assert_eq!(count(), before);
    app.undo_cancel(id).unwrap();
    assert!(matches!(app.bar_state().unwrap(), BarState::Copied { .. }));
    assert_eq!(count(), before + 1);
}

#[test]
fn another_key_is_reported_once_and_only_for_modifiers() {
    let count = |shortcut: Shortcut| {
        let keys = FakeHotkeys::default();
        let (sender, events) = unbounded();
        let mut source = keys.clone();
        source.listen(sender).unwrap();
        let id = BindingId::Dictate;
        source.bind(&[Binding { id, shortcut }]).unwrap();
        keys.press_other(1);
        keys.press(id, 2);
        keys.press_other(3);
        keys.press_other(4);
        let other = |e: &HotkeyEvent| matches!(e, HotkeyEvent::OtherKey { .. });
        events.try_iter().filter(other).count()
    };
    assert_eq!(count(Platform::Windows.default_shortcut()), 1);
    assert_eq!(count(Platform::Linux.default_shortcut()), 1);
    assert_eq!(count(Platform::Mac.default_shortcut()), 0);
}

#[test]
fn a_microphone_can_fail_after_start() {
    let mic = FakeAudio::default();
    mic.fail_opening(ErrorCode::MicrophoneDenied);
    let events = mic.clone().start(&CaptureConfig::default()).unwrap();
    let all: Vec<_> = events.iter().collect();
    let code = ErrorCode::MicrophoneDenied;
    assert_eq!(all, [AudioEvent::Failed { code }]);
}

#[test]
fn the_language_can_change_while_talking() {
    let app = FakeApp::new(Scene::Normal);
    let events = app.subscribe();
    app.start_dictation(false).unwrap();
    next_bar(&events);
    let german = LanguageTag::parse("de").unwrap();
    app.change_setting(SettingChange::DictationLanguages(vec![german.clone()]))
        .unwrap();
    let BarState::Listening { language, .. } = next_bar(&events) else {
        unreachable!()
    };
    assert_eq!(language, german);
    app.stop_dictation().unwrap();
    let english = LanguageTag::parse("en").unwrap();
    app.change_setting(SettingChange::DictationLanguages(vec![english]))
        .unwrap();
    assert_eq!(next_bar(&events), BarState::Working);
    let BarState::Typed { id, .. } = next_bar(&events) else {
        unreachable!()
    };
    assert_eq!(app.dictation(id).unwrap().language, Some(german));
}

#[test]
fn the_last_text_can_be_copied_even_when_nothing_is_kept() {
    let app = FakeApp::new(Scene::FirstRun);
    assert_eq!(app.copy_last().unwrap_err().code, ErrorCode::NotFound);
    app.change_setting(SettingChange::RetentionDays(0)).unwrap();
    let events = app.subscribe();
    app.start_dictation(false).unwrap();
    app.stop_dictation().unwrap();
    let id = loop {
        if let BarState::Typed { id, .. } = next_bar(&events) {
            break id;
        }
    };
    assert_eq!(
        app.dictation(id.clone()).unwrap_err().code,
        ErrorCode::NotFound
    );
    app.use_original(id.clone()).unwrap();
    app.copy_last().unwrap();
    let reason = CopyReason::Requested;
    assert_eq!(app.bar_state().unwrap(), BarState::Copied { id, reason });
    let copied = app.desktop().clipboard().unwrap();
    assert!(copied.expose().starts_with("The meeting with Priya"));

    app.delete_history().unwrap();
    assert_eq!(app.copy_last().unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn the_last_text_comes_from_history_after_a_start() {
    let app = FakeApp::new(Scene::Normal);
    let newest = app
        .history(HistoryQuery::default())
        .unwrap()
        .items
        .remove(0);
    app.copy_last().unwrap();
    assert_eq!(app.desktop().clipboard(), newest.cleaned);
}

fn next_update(events: &Receiver<AppEvent>) -> UpdateState {
    loop {
        if let AppEvent::Update { state } = events.recv_timeout(Duration::from_secs(10)).unwrap() {
            return state;
        }
    }
}

#[test]
fn an_update_waits_for_the_dictation() {
    let app = FakeApp::new(Scene::Update);
    let events = app.subscribe();
    assert_eq!(
        app.restart_to_update().unwrap_err().code,
        ErrorCode::NotFound
    );
    let first = app.check_for_update().unwrap();
    assert!(matches!(first, UpdateState::Downloading { .. }));
    while !matches!(next_update(&events), UpdateState::Ready { .. }) {}

    app.start_dictation(false).unwrap();
    assert_eq!(app.restart_to_update().unwrap_err().code, ErrorCode::Busy);
    app.stop_dictation().unwrap();
    assert_eq!(app.restart_to_update().unwrap_err().code, ErrorCode::Busy);
    while !matches!(next_bar(&events), BarState::Typed { .. }) {}
    app.restart_to_update().unwrap();
}

#[test]
fn a_check_reports_no_update_or_a_failed_one() {
    let app = FakeApp::new(Scene::Normal);
    assert_eq!(app.check_for_update().unwrap(), UpdateState::None);
    let app = FakeApp::new(Scene::UpdateFailed);
    let events = app.subscribe();
    app.check_for_update().unwrap();
    while !matches!(next_update(&events), UpdateState::Failed { .. }) {}
}

#[test]
fn the_system_switch_for_starting_at_login_wins() {
    let app = FakeApp::new(Scene::Normal);
    let turn_on = || {
        app.change_setting(SettingChange::StartAtLogin(true))
            .unwrap()
    };
    assert!(turn_on().start_at_login);
    app.startup().switch_in_system(false);
    assert!(!turn_on().start_at_login);
}
