//! Quitting. Nothing is typed or copied any more, and what the microphone delivered goes to the
//! spool, so that the next start finds it as after a crash.

use std::time::{Duration, Instant};

use loosetype_contracts::*;

use crate::core::Core;
use crate::message::Msg;

/// How long the last audio of a recording is waited for.
const LAST_AUDIO: Duration = Duration::from_millis(limits::TAIL_MS as u64 + 750);

impl Core {
    pub fn quit(&mut self, messages: &Receiver<Msg>) {
        for dictation in &self.dictations {
            dictation.gate.shut();
        }
        // While arming the field is unchecked, so nothing of that is kept.
        let mut open: Vec<u64> = self
            .dictations
            .iter()
            .filter(|d| matches!(d.phase, Phase::Listening | Phase::Finishing))
            .filter(|d| d.capture.is_some())
            .map(|d| d.run)
            .collect();
        let kept = open.clone();
        if self.listening_state().is_some() {
            self.stop_microphone();
        }
        let deadline = Instant::now() + LAST_AUDIO;
        while !open.is_empty()
            && let Ok(message) = messages.recv_deadline(deadline)
        {
            match message {
                Msg::Audio {
                    run,
                    event: event @ AudioEvent::Frame(_),
                } => self.heard(run, event),
                Msg::Audio {
                    run,
                    event: AudioEvent::Ended { .. },
                }
                | Msg::AudioClosed { run } => open.retain(|o| *o != run),
                _ => {}
            }
        }
        for run in kept {
            self.spool_rest(run);
        }
        self.release_microphone();
    }
}
