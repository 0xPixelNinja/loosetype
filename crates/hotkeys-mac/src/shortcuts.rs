//! What is registered and what its events mean.

use loosetype_contracts::{
    BindOutcome, Binding, BindingId, ErrorCode, HotkeyEvent, Modifier, Result, Shortcut,
};

/// What the system does for us.
pub(crate) trait Keyboard {
    /// The number that the events of this shortcut carry.
    fn register(&self, shortcut: &Shortcut) -> std::result::Result<u32, ErrorCode>;
    fn unregister(&self, shortcut: &Shortcut);
    fn key_down(&self, code: u16) -> bool;
    fn modifier_down(&self, modifier: Modifier) -> bool;
}

struct Bound {
    id: BindingId,
    shortcut: Shortcut,
    code: u16,
    /// `None` for a bare `Escape`, which is registered only while it is wanted.
    number: Option<u32>,
    pressed: bool,
    /// The key state showed the last press, so it can be trusted to show the release.
    seen: bool,
}

pub(crate) struct Shortcuts<K> {
    keyboard: K,
    bound: Vec<Bound>,
    cancel: Option<(Shortcut, u32)>,
    /// A dictation is recording, so `Escape` is ours also with no key held.
    recording: bool,
}

impl<K: Keyboard> Shortcuts<K> {
    pub fn new(keyboard: K) -> Self {
        Self {
            keyboard,
            bound: Vec::new(),
            cancel: None,
            recording: false,
        }
    }

    pub fn bind(&mut self, bindings: &[Binding]) -> Result<Vec<BindOutcome>> {
        if self
            .bound
            .iter()
            .any(|b| self.down(b) || (b.pressed && !b.seen))
        {
            return Err(ErrorCode::Busy.into());
        }
        self.clear();
        let outcomes = bindings
            .iter()
            .map(|binding| BindOutcome {
                id: binding.id,
                error: self.add(binding).err(),
            })
            .collect();
        self.sync_cancel();
        Ok(outcomes)
    }

    pub fn set_recording(&mut self, recording: bool) {
        self.recording = recording;
        self.sync_cancel();
    }

    pub fn clear(&mut self) {
        self.drop_cancel();
        for bound in self.bound.drain(..) {
            if bound.number.is_some() {
                self.keyboard.unregister(&bound.shortcut);
            }
        }
    }

    fn add(&mut self, binding: &Binding) -> std::result::Result<(), ErrorCode> {
        let shortcut = &binding.shortcut;
        if shortcut.is_modifier_pair() {
            return Err(ErrorCode::ShortcutUnsupported);
        }
        if shortcut.needs_listener() && shortcut.key != "CapsLock" {
            return Err(ErrorCode::PermissionDenied);
        }
        let code = crate::keys::code(&shortcut.key).ok_or(ErrorCode::ShortcutUnsupported)?;
        if self.bound.iter().any(|b| b.shortcut == *shortcut) {
            return Err(ErrorCode::ShortcutTaken);
        }
        let held_only = binding.id == BindingId::Cancel
            && shortcut.key == "Escape"
            && shortcut.modifiers.is_empty();
        let number = if held_only {
            None
        } else {
            Some(self.keyboard.register(shortcut)?)
        };
        self.bound.push(Bound {
            id: binding.id,
            shortcut: shortcut.clone(),
            code,
            number,
            pressed: false,
            seen: false,
        });
        Ok(())
    }

    /// A registered shortcut went down or up.
    pub fn event(&mut self, number: u32, pressed: bool, at_ms: u64) -> Option<HotkeyEvent> {
        let id = if self.cancel.as_ref().is_some_and(|c| c.1 == number) {
            BindingId::Cancel
        } else {
            let index = self.bound.iter().position(|b| b.number == Some(number))?;
            let seen = pressed && self.down(&self.bound[index]);
            let bound = &mut self.bound[index];
            bound.pressed = pressed;
            if pressed {
                bound.seen = seen;
            }
            let id = bound.id;
            if id == BindingId::Dictate {
                self.sync_cancel();
            }
            id
        };
        Some(if pressed {
            HotkeyEvent::Pressed { id, at_ms }
        } else {
            HotkeyEvent::Released { id, at_ms }
        })
    }

    /// `None` when the shortcut is not bound or the key state did not show its press.
    pub fn poll_down(&self, id: BindingId) -> Option<bool> {
        let bound = self.bound.iter().find(|b| b.id == id)?;
        bound.seen.then(|| self.down(bound))
    }

    /// Gives `Escape` back when the release of the dictation key never came.
    pub fn drop_stale_cancel(&mut self) {
        if self.poll_down(BindingId::Dictate) == Some(false) {
            if let Some(bound) = self.bound.iter_mut().find(|b| b.id == BindingId::Dictate) {
                bound.pressed = false;
            }
            self.sync_cancel();
        }
    }

    fn down(&self, bound: &Bound) -> bool {
        self.keyboard.key_down(bound.code)
            && bound
                .shortcut
                .modifiers
                .iter()
                .all(|m| self.keyboard.modifier_down(*m))
    }

    /// Takes `Escape` while the dictation key is held or a dictation records, and gives it
    /// back otherwise.
    fn sync_cancel(&mut self) {
        let wanted = self.wanted_cancel();
        if self.cancel.as_ref().map(|(shortcut, _)| shortcut) == wanted.as_ref() {
            return;
        }
        self.drop_cancel();
        let Some(shortcut) = wanted else { return };
        match self.keyboard.register(&shortcut) {
            Ok(number) => self.cancel = Some((shortcut, number)),
            // The dictation still works without it.
            Err(_code) => {
                #[cfg(target_os = "macos")]
                tracing::warn!(code = %_code, "the cancel key does not work");
            }
        }
    }

    /// The system matches modifiers exactly, so `Escape` is registered with those that the
    /// dictation key keeps held.
    fn wanted_cancel(&self) -> Option<Shortcut> {
        let cancel = self.bound.iter().find(|b| b.number.is_none())?;
        let dictate = self.bound.iter().find(|b| b.id == BindingId::Dictate);
        let held = dictate.filter(|b| b.pressed);
        if held.is_none() && !self.recording {
            return None;
        }
        let modifiers = held.into_iter().flat_map(|b| &b.shortcut.modifiers);
        Some(Shortcut::new(modifiers.copied(), &cancel.shortcut.key))
    }

    fn drop_cancel(&mut self) {
        if let Some((shortcut, _)) = self.cancel.take() {
            self.keyboard.unregister(&shortcut);
        }
    }
}

#[cfg(test)]
mod tests;
