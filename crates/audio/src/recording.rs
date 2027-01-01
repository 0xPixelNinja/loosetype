//! One dictation's events, shared by the microphone's thread, the worker and the caller.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use loosetype_contracts::limits::SAMPLE_RATE;
use loosetype_contracts::{
    AudioEvent, DeviceId, EndReason, ErrorCode, Private, Receiver, Sender, unbounded,
};

use crate::meter;
use crate::microphones::Feed;
use crate::speech::SpeechCheck;

#[derive(Clone)]
pub struct Recording(Arc<Mutex<State>>);

struct State {
    /// `None` once ended or cancelled.
    events: Option<Sender<AudioEvent>>,
    /// To take back what was sent but not yet read.
    unread: Receiver<AudioEvent>,
    /// Events wait here until the microphone is confirmed to be the right one.
    held: Option<Vec<AudioEvent>>,
    limit: usize,
    /// The key is up and the tail is over, so later audio is not part of this.
    deaf: bool,
    audio: Audio,
}

#[derive(Default)]
struct Audio {
    device: Option<DeviceId>,
    samples: usize,
    window: Vec<f32>,
    speech: SpeechCheck,
}

impl Recording {
    pub fn new(max_ms: u32) -> (Self, Receiver<AudioEvent>) {
        let (events, receiver) = unbounded();
        let state = State {
            events: Some(events),
            unread: receiver.clone(),
            held: Some(Vec::new()),
            limit: (u64::from(max_ms) * u64::from(SAMPLE_RATE) / 1000) as usize,
            deaf: false,
            audio: Audio::default(),
        };
        (Self(Arc::new(Mutex::new(state))), receiver)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Audio from now on comes from `device`. Drops anything still held.
    pub fn listen_to(&self, device: DeviceId) {
        let mut state = self.state();
        if let Some(held) = &mut state.held {
            held.clear();
            state.audio = Audio {
                device: Some(device),
                ..Audio::default()
            };
        }
    }

    pub fn confirm(&self) {
        self.state().release();
    }

    pub fn feed(&self) -> Feed {
        let recording = self.clone();
        let device = self.state().audio.device.clone();
        Box::new(move |samples| {
            let mut state = recording.state();
            // A microphone that was given up on may still be delivering.
            if state.audio.device == device {
                state.push(samples);
            }
        })
    }

    pub fn is_full(&self) -> bool {
        let state = self.state();
        state.audio.samples >= state.limit
    }

    /// Takes no more audio.
    pub fn deafen(&self) {
        self.state().deaf = true;
    }

    /// The microphone did not open.
    pub fn fail(&self, code: ErrorCode) {
        let mut state = self.state();
        state.held = None;
        state.send(AudioEvent::Failed { code });
        state.events = None;
    }

    /// A device lost before it delivered anything counts as one that did not open.
    pub fn finish(&self, reason: EndReason, lost_ms: u32) {
        if self.state().audio.samples == 0
            && matches!(reason, EndReason::DeviceLost | EndReason::Stalled)
        {
            self.fail(ErrorCode::MicrophoneLost);
            return;
        }
        let mut state = self.state();
        state.release();
        if lost_ms > 0 {
            state.send(AudioEvent::Gap { ms: lost_ms });
        }
        let heard_speech = state.audio.speech.heard();
        state.send(AudioEvent::Ended {
            reason,
            heard_speech,
        });
        state.events = None;
    }

    pub fn cancel(&self) {
        let mut state = self.state();
        state.events = None;
        state.held = None;
        while state.unread.try_recv().is_ok() {}
    }
}

impl State {
    fn send(&mut self, event: AudioEvent) {
        match (&mut self.held, &self.events) {
            (Some(held), _) => held.push(event),
            (None, Some(events)) => {
                // The caller may have stopped listening.
                let _ = events.send(event);
            }
            (None, None) => {}
        }
    }

    fn release(&mut self) {
        for event in self.held.take().unwrap_or_default() {
            self.send(event);
        }
    }

    fn push(&mut self, samples: &[f32]) {
        let room = self.limit - self.audio.samples;
        let samples = &samples[..samples.len().min(room)];
        if self.deaf || self.events.is_none() || samples.is_empty() {
            return;
        }
        if self.audio.samples == 0
            && let Some(device) = self.audio.device.clone()
        {
            self.send(AudioEvent::Started { device });
        }
        self.audio.samples += samples.len();
        self.audio.speech.push(samples);
        self.send(AudioEvent::Frame(Private::new(samples.to_vec())));
        self.audio.window.extend_from_slice(samples);
        while self.audio.window.len() >= meter::WINDOW {
            let level = meter::level(&self.audio.window[..meter::WINDOW]);
            self.audio.window.drain(..meter::WINDOW);
            self.send(AudioEvent::Level(level));
        }
    }
}
