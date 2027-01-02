//! The sounds that tell the user what the microphone does.

use std::sync::Arc;

use loosetype_contracts::*;

use crate::capture::Holder;
use crate::core::Core;

impl Core {
    /// Once for a recording, when it listens. After a lone modifier it waits a moment, as the
    /// press can still turn out to be part of a normal shortcut.
    pub fn cue_started(&mut self, run: u64, now: u64) {
        if !self.settings.sounds {
            return;
        }
        let Some(capture) = self.capture(run) else {
            return;
        };
        // After one tap the recording may be over at once.
        if capture.holder == Holder::Tapped
            || capture.sounded
            || capture.quiet_until.is_some_and(|until| now <= until)
        {
            return;
        }
        capture.sounded = true;
        self.play(Cue::Started);
    }

    pub fn play(&mut self, cue: Cue) {
        if !self.settings.sounds {
            return;
        }
        let sounds = Arc::clone(&self.services.sounds);
        // On the microphone's lane, which keeps the two cues in order.
        self.runtime.microphone(Box::new(move || sounds.play(cue)));
    }
}
