//! Help at the moment it is of use. Everything that decides whether the bar gives a hint is here.

use loosetype_contracts::*;

use crate::core::Core;

/// A key held this long was held to talk. A slow press is over by then.
pub(crate) const HELD_MS: u64 = 1_000;
/// Who ignored this many hints gets no more until the app starts again.
pub(crate) const MOST: u32 = 3;

impl Core {
    /// Set to hold, a single tap, and nothing was said.
    pub fn tapped_for_nothing(&mut self) -> bool {
        // An offer to undo is found nowhere else.
        let is_free = self.recording().is_none() && !matches!(self.bar, BarState::Cancelled { .. });
        is_free && self.settings.press_mode == PressMode::Hold && self.give(Hint::HoldToTalk)
    }

    /// Set to press on and press off, and the key went up.
    pub fn let_go_while_listening(&mut self, at_ms: u64) {
        let capture = self.recording().and_then(|d| d.capture.as_ref());
        let was_held = capture
            .and_then(|c| c.pressed_at)
            .is_some_and(|at| at_ms.saturating_sub(at) >= HELD_MS);
        if was_held
            && self.settings.press_mode == PressMode::Toggle
            && matches!(self.bar, BarState::Listening { .. })
        {
            self.give(Hint::StillListening);
        }
    }

    /// Another mode while a hint stands was most likely chosen on it.
    pub fn press_mode_changed(&mut self) {
        // While listening, a short message may hide the hint for a moment.
        let shown = self.listening_state();
        if matches!(
            shown.as_ref().unwrap_or(&self.bar),
            BarState::Hint { .. }
                | BarState::Listening {
                    hint: Some(ListeningHint::Help { .. }),
                    ..
                }
        ) {
            self.show_hint(match self.settings.press_mode {
                PressMode::Hold => Hint::NowHold,
                PressMode::Toggle => Hint::NowPress,
            });
        }
    }

    fn give(&mut self, hint: Hint) -> bool {
        if !self.settings.key_hints || self.hints_given >= MOST {
            return false;
        }
        self.hints_given += 1;
        self.show_hint(hint);
        true
    }

    fn show_hint(&mut self, hint: Hint) {
        let now = self.now();
        if self.listening_state().is_some()
            && let Some(run) = self.recording_run()
            && let Some(capture) = self.capture(run)
        {
            capture.help = Some((hint, now + u64::from(hint.shown_ms())));
            self.hint(run, now);
        } else {
            self.show(BarState::Hint { hint });
        }
    }
}
