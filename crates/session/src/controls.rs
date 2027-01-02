//! What the user does: the keys, the bar's buttons and the buttons in history.

use loosetype_contracts::*;

use crate::capture::{Holder, QUIET_MS};
use crate::core::Core;
use crate::message::Command;

impl Core {
    pub fn key(&mut self, event: HotkeyEvent) {
        match event {
            HotkeyEvent::Pressed {
                id: BindingId::Dictate,
                at_ms,
            } => self.pressed(at_ms),
            HotkeyEvent::Pressed {
                id: BindingId::Cancel,
                ..
            } => self.cancel(),
            HotkeyEvent::Released {
                id: BindingId::Dictate,
                at_ms,
            } => self.released(at_ms, StopReason::KeyUp),
            HotkeyEvent::Released {
                id: BindingId::Cancel,
                ..
            } => {}
            HotkeyEvent::OtherKey { at_ms } => self.other_key(at_ms),
            HotkeyEvent::Lost { reason } => self.stop(match reason {
                LostReason::Sleep => StopReason::Sleep,
                LostReason::InputDesktopUnavailable => StopReason::InputDesktopUnavailable,
                LostReason::HookRemoved
                | LostReason::PermissionRemoved
                | LostReason::SecureInput => StopReason::ShortcutLost,
            }),
        }
    }

    pub fn command(&mut self, command: Command) -> Result<()> {
        match command {
            Command::Start { press_to_stop } => {
                if self.recording().is_some() {
                    return Err(ErrorCode::Busy.into());
                }
                self.room()?;
                let holder = if press_to_stop {
                    Holder::Nobody
                } else {
                    Holder::Bar
                };
                self.begin(holder, None);
            }
            Command::KeepListening => self.keep_listening(),
            Command::Stop => self.stop(StopReason::Button),
            Command::Cancel => self.cancel(),
            Command::Retry { id, language } => self.queue_saved(id, language)?,
            Command::UndoCancel(id) => self.restore(id)?,
            Command::Forget(only) => self.forget(only.as_ref()),
        }
        Ok(())
    }

    fn pressed(&mut self, at_ms: u64) {
        let holder = self.holder();
        if matches!(holder, Some(Holder::Tapped | Holder::Key { second: false }))
            && self.is_tap(at_ms)
        {
            return self.pressed_twice(at_ms);
        }
        // It came too late for a double tap, and before a tick could notice.
        if holder == Some(Holder::Tapped) {
            self.stop(StopReason::KeyUp);
        }
        if self.recording().is_none() {
            if self.room().is_ok() {
                let holder = match self.settings.press_mode {
                    PressMode::Hold => Holder::Key { second: false },
                    PressMode::Toggle => Holder::Nobody,
                };
                self.begin(holder, Some(at_ms));
            }
            return;
        }
        match self.holder() {
            Some(Holder::Nobody) => self.stop(StopReason::PressedAgain),
            // Repeats are never reported, so the release between the two presses was missed.
            Some(Holder::Key { .. }) => self.stop(StopReason::KeyFoundUp),
            Some(Holder::Tapped | Holder::Bar) | None => {}
        }
    }

    /// The same recording goes on, so nothing said between the taps is lost.
    fn pressed_twice(&mut self, at_ms: u64) {
        let Some(run) = self.recording_run() else {
            return;
        };
        if let Some(capture) = self.capture(run) {
            capture.holder = Holder::Key { second: true };
            capture.pressed_at = Some(at_ms);
            if capture.quiet_until.is_some() {
                capture.quiet_until = Some(at_ms + QUIET_MS);
            }
        }
    }

    /// The key went up, or was found up.
    pub fn released(&mut self, at_ms: u64, reason: StopReason) {
        let Some(Holder::Key { second }) = self.holder() else {
            return self.let_go_while_listening(at_ms);
        };
        if !self.is_tap(at_ms) {
            self.stop(reason);
        } else if second {
            self.keep_listening();
        } else if let Some(run) = self.recording_run()
            && let Some(capture) = self.capture(run)
        {
            capture.holder = Holder::Tapped;
        }
    }

    /// Whether `now` is soon enough after the press for a double tap.
    pub fn is_tap(&self, now: u64) -> bool {
        let capture = self.recording().and_then(|d| d.capture.as_ref());
        capture
            .and_then(|c| c.pressed_at)
            .is_some_and(|at| now.saturating_sub(at) <= u64::from(limits::DOUBLE_TAP_MS))
    }

    fn holder(&self) -> Option<Holder> {
        let capture = self.recording()?.capture.as_ref()?;
        Some(capture.holder)
    }

    /// The modifier was part of a normal shortcut: as if it had never been pressed.
    fn other_key(&mut self, at_ms: u64) {
        let Some(run) = self.recording_run() else {
            return;
        };
        let Some(dictation) = self.dictation(run) else {
            return;
        };
        let meant_as_shortcut = dictation.capture.as_ref().is_some_and(|capture| {
            capture.pressed_at.is_some_and(|at| {
                at_ms.saturating_sub(at) <= u64::from(limits::OTHER_KEY_CANCEL_MS)
            })
        });
        if !meant_as_shortcut {
            return;
        }
        let capture = dictation.capture.take();
        self.release_if_open_for(run);
        if let Some(capture) = capture {
            self.drop_spool(capture.id().clone());
        }
        self.step(run, SessionInput::Cancel);
        self.remove(run);
        // A message about an earlier dictation stays.
        if matches!(self.bar, BarState::Listening { .. }) {
            self.show_current();
        }
    }

    fn keep_listening(&mut self) {
        let Some(run) = self.recording_run() else {
            return;
        };
        if let Some(capture) = self.capture(run) {
            capture.holder = Holder::Nobody;
        }
        if let Some(state) = self.listening_state() {
            self.show(state);
        }
    }
}
