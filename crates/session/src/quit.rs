//! Quitting. Nothing more is typed or copied, and what the microphone delivered goes to the
//! spool, so that the next start finds it as after a crash. A paste under way is waited for.

use std::time::{Duration, Instant};

use loosetype_contracts::*;

use crate::core::Core;
use crate::message::{Msg, Step};

/// How long the last audio of a recording is waited for.
const LAST_AUDIO: Duration = Duration::from_millis(limits::TAIL_MS as u64 + 750);
/// How long a delivery under way is waited for, so that history is right and the old clipboard
/// comes back. Most take under a second; one whose app never reads can take
/// `limits::CLIPBOARD_MAX_MS`, which is more than Windows allows at sign-out, about 5 s.
const DELIVERY: Duration = Duration::from_secs(3);

impl Core {
    pub fn quit(&mut self, messages: &Receiver<Msg>) {
        let delivered_by = Instant::now() + DELIVERY;
        let mut pasting: Vec<u64> = self
            .dictations
            .iter()
            .filter(|d| d.gate.shut())
            .map(|d| d.run)
            .collect();
        // The engine ends with the app, and what it was at work on must not count as failed.
        if let Some(run) = self.processing
            && let Some(dictation) = self.dictation(run)
        {
            dictation.gate.cancel();
        }
        self.leave_recovery();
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
                message => delivered(&mut pasting, &message),
            }
        }
        for run in kept {
            self.spool_rest(run);
        }
        self.release_microphone();
        while !pasting.is_empty()
            && let Ok(message) = messages.recv_deadline(delivered_by)
        {
            delivered(&mut pasting, &message);
        }
    }
}

/// Crosses off the delivery that `message` says is over.
fn delivered(pasting: &mut Vec<u64>, message: &Msg) {
    if let Msg::Progress {
        run,
        step: Step::Delivered { .. } | Step::Failed { .. },
    } = message
    {
        pasting.retain(|p| p != run);
    }
}
