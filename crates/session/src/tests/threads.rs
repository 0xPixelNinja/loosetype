//! The real session with its threads. Nothing sleeps: the tests wait for its events.

use loosetype_contracts::*;
use loosetype_testkit::*;

use super::rig::*;
use crate::Session;

pub struct Running {
    pub session: Session,
    pub keys: FakeHotkeys,
    pub audio: FakeAudio,
    pub clock: FakeClock,
    pub parts: Parts,
    events: Receiver<AppEvent>,
}

pub fn running() -> Running {
    let (keys, audio, packs, clock, parts) = fakes("hello");
    let (mut devices, services) = wiring(&keys, &audio, &packs, &clock, &parts);
    devices.audio = Box::new(Hanging(audio.clone(), parts.stall.clone()));
    let (sender, events) = unbounded();
    let session = Session::start(devices, services, sender).unwrap();
    Running {
        session,
        keys,
        audio,
        clock,
        parts,
        events,
    }
}

impl Running {
    pub fn wait_for(&self, wanted: impl Fn(&BarState) -> bool) {
        for event in &self.events {
            if matches!(&event, AppEvent::Bar { state } if wanted(state)) {
                return;
            }
        }
        panic!("the session ended");
    }

    /// Starts with the button, which answers only once the session has taken it.
    pub fn listen(&self) {
        self.session.start_dictation(true).unwrap();
        self.play();
    }

    fn play(&self) {
        // The microphone opens on its own thread.
        while !self.audio.is_open() {
            std::thread::yield_now();
        }
        self.audio.play(&samples::speech_like(500));
        self.wait_for(|state| matches!(state, BarState::Listening { .. }));
    }
}

/// A driver that can fail to come back from opening or stopping the microphone.
struct Hanging(FakeAudio, Stall);

impl AudioSource for Hanging {
    fn devices(&self) -> Result<Vec<Device>> {
        self.0.devices()
    }

    fn start(&mut self, config: &CaptureConfig) -> Result<Receiver<AudioEvent>> {
        self.1.pass("open");
        self.0.start(config)
    }

    fn stop(&mut self) {
        self.1.pass("stop");
        self.0.stop();
    }

    fn abort(&mut self) {
        self.0.abort();
    }
}

#[test]
fn a_held_key_becomes_typed_text() {
    let app = running();
    app.keys.press(BindingId::Dictate, 0);
    app.play();
    app.clock.advance(NO_TAP_MS);
    app.keys.release(BindingId::Dictate, NO_TAP_MS);
    app.wait_for(|state| matches!(state, BarState::Typed { .. }));
    assert_eq!(app.parts.desktop.typed().len(), 1);
}

#[test]
fn the_loop_asks_about_the_key_when_nothing_else_happens() {
    let app = running();
    app.keys.press(BindingId::Dictate, 0);
    app.play();
    app.clock.advance(NO_TAP_MS);
    app.keys.release_unseen(BindingId::Dictate);
    app.wait_for(|state| matches!(state, BarState::Typed { .. }));
    assert!(!app.audio.is_open());
}

#[test]
fn a_slow_part_never_blocks_the_keys_or_the_buttons() {
    for point in ["front", "save", "transcribe", "clean", "deliver"] {
        let app = running();
        let (reached, release) = app.parts.stall.arm(point);
        if point == "front" {
            app.session.start_dictation(true).unwrap();
        } else {
            app.listen();
            app.session.stop_dictation().unwrap();
        }
        reached.recv().unwrap();
        // These are answered while the part is still busy.
        app.session.bar_state().unwrap();
        app.session.cancel_dictation().unwrap();
        release.send(()).unwrap();
    }
}

#[test]
fn a_hung_audio_driver_does_not_keep_the_session_open() {
    let app = running();
    let (reached, release) = app.parts.stall.arm("open");
    app.session.start_dictation(true).unwrap();
    reached.recv().unwrap();
    // Would never return if it waited for the driver.
    drop(app.session);
    release.send(()).unwrap();
}

#[test]
fn closing_the_session_closes_the_microphone() {
    let app = running();
    app.listen();
    drop(app.session);
    assert!(!app.audio.is_open());
}
