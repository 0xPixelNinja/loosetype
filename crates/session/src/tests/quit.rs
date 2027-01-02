//! Quitting the app with a dictation under way, on the real threads.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use loosetype_contracts::*;
use loosetype_testkit::*;

use super::rig::Parts;
use super::threads::{Running, running};
use crate::Session;

/// Half a second heard, and the bar says so.
fn listening() -> Running {
    let app = running();
    app.listen();
    app
}

/// Fails rather than waiting for ever.
fn quit(session: Session) {
    let (done, quitting) = bounded(1);
    thread::spawn(move || {
        drop(session);
        done.send(()).unwrap();
    });
    quitting
        .recv_timeout(Duration::from_secs(10))
        .expect("quitting hung");
}

/// What the next start finds, once the threads of this run are gone.
fn next_start(parts: Parts) -> MemoryStore {
    let mut store = Arc::clone(&parts.store);
    drop(parts);
    loop {
        match Arc::try_unwrap(store) {
            Ok(store) => return store.crash(),
            Err(shared) => store = shared,
        }
        thread::yield_now();
    }
}

/// The length of each recording waiting for the user.
fn recovered(store: &MemoryStore) -> Vec<u32> {
    let left = store.unfinished().unwrap();
    left.iter()
        .map(|id| store.audio(id).unwrap().duration_ms)
        .collect()
}

#[test]
fn quitting_while_listening_keeps_every_sample() {
    let app = listening();
    // Delivered by the microphone, perhaps not yet seen by the session.
    app.audio.play(&samples::speech_like(500));
    quit(app.session);
    assert!(!app.audio.is_open());
    assert_eq!(recovered(&next_start(app.parts)), [1_000]);
}

#[test]
fn a_microphone_that_hangs_at_the_stop_costs_no_audio() {
    let app = listening();
    let (_reached, release) = app.parts.stall.arm("stop");
    quit(app.session);
    release.send(()).unwrap();
    assert_eq!(recovered(&next_start(app.parts)), [500]);
}

#[test]
fn quitting_during_the_tail_keeps_the_recording() {
    let app = listening();
    let (reached, release) = app.parts.stall.arm("stop");
    app.session.stop_dictation().unwrap();
    reached.recv().unwrap();
    quit(app.session);
    release.send(()).unwrap();
    assert_eq!(recovered(&next_start(app.parts)), [500]);
}

#[test]
fn a_disk_that_hangs_does_not_hold_up_quitting() {
    let app = listening();
    let (reached, release) = app.parts.stall.arm("save");
    app.session.stop_dictation().unwrap();
    reached.recv().unwrap();
    quit(app.session);
    release.send(()).unwrap();
}

/// Quits while the part at `point` is busy, then lets it finish.
fn quit_at(point: &'static str) -> MemoryStore {
    let app = listening();
    let (reached, release) = app.parts.stall.arm(point);
    app.session.stop_dictation().unwrap();
    reached.recv().unwrap();
    quit(app.session);
    release.send(()).unwrap();
    let desktop = app.parts.desktop.clone();
    let store = next_start(app.parts);
    assert!(desktop.typed().is_empty(), "typed after quitting");
    assert_eq!(desktop.clipboard(), None);
    store
}

#[test]
fn quitting_while_transcribing_keeps_the_recording_and_types_nothing() {
    let store = quit_at("transcribe");
    let page = store.history(&HistoryQuery::default()).unwrap();
    assert!(page.items[0].has_audio);
    assert_eq!(page.items[0].delivery, None);
}

#[test]
fn an_engine_that_goes_with_the_app_marks_no_failure() {
    let app = listening();
    let (reached, release) = app.parts.stall.arm("transcribe");
    app.session.stop_dictation().unwrap();
    reached.recv().unwrap();
    quit(app.session);
    app.parts.engine.fail_next(ErrorCode::EngineCrashed);
    release.send(()).unwrap();
    assert_eq!(recovered(&next_start(app.parts)), [500]);
}

#[test]
fn quitting_just_before_the_paste_types_nothing() {
    // The look at the window that the delivery takes first.
    let store = quit_at("front");
    let page = store.history(&HistoryQuery::default()).unwrap();
    assert_eq!(page.items[0].delivery, None);
}

#[test]
fn quitting_while_arming_keeps_nothing() {
    let app = running();
    app.session.start_dictation(true).unwrap();
    quit(app.session);
    assert_eq!(recovered(&next_start(app.parts)), [0; 0]);
}

#[test]
fn quitting_in_a_password_field_keeps_nothing_unchecked() {
    let app = listening();
    app.parts.desktop.focus(Target {
        password: Known::Yes,
        ..FakeDesktop::window(1)
    });
    app.audio.play(&samples::speech_like(500));
    quit(app.session);
    assert_eq!(recovered(&next_start(app.parts)), [0; 0]);
}
