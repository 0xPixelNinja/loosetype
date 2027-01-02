//! What the key events, the key state and the system mean. Only bound keys are ever kept.

use loosetype_contracts::{BindingId, HotkeyEvent, LostReason, Modifier};

use crate::keys::{ALL_MODIFIERS, MODIFIER_KEYS, is_mouse, modifier_bit, sides};

/// How long the key state may disagree with the events before the hook counts as gone.
/// The hook runs before the state changes, so a working hook is never this far behind.
const HOOK_GRACE_MS: u64 = 60;
/// The same right after an event. The state changes only when the hooks of other programs, such as
/// a screen reader, are done with it too, and Windows gives each of them up to a second.
const SLOW_HOOK_MS: u64 = 1_000;

pub(crate) struct Bound {
    pub id: BindingId,
    /// Zero for two modifiers held together.
    pub vk: u16,
    pub modifiers: Vec<Modifier>,
    pub listen_only: bool,
    /// A modifier alone or two together, which also start other shortcuts.
    pub modifiers_only: bool,
}

impl Bound {
    /// The keys to watch: the key itself and both sides of each modifier.
    pub fn keys(&self) -> impl Iterator<Item = u16> + '_ {
        let modifiers = self.modifiers.iter().fold(0, |set, m| set | sides(*m));
        MODIFIER_KEYS
            .into_iter()
            .filter(move |k| modifier_bit(*k) & modifiers != 0)
            .chain((self.vk != 0).then_some(self.vk))
    }
}

#[derive(Clone, Copy)]
pub(crate) struct KeyEvent {
    pub vk: u16,
    pub down: bool,
    /// Made by a program, or the false left Ctrl that comes with AltGr.
    pub injected: bool,
    /// Kept from other programs, so the key state never shows it.
    pub swallowed: bool,
    /// The modifier keys that were down, as bits of `MODIFIER_KEYS`.
    pub modifiers: u8,
    pub at_ms: u64,
}

struct Key {
    vk: u16,
    down: bool,
    injected: bool,
    swallowed: bool,
    /// The key state has not shown the last event yet.
    lags: bool,
    differs_since: Option<u64>,
}

#[derive(Default)]
pub(crate) struct Tracker {
    bound: Vec<Bound>,
    keys: Vec<Key>,
    pressed: Vec<BindingId>,
    /// `OtherKey` was already sent for this hold.
    other_sent: bool,
    desktop_away: bool,
    asleep: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Nothing,
    Lost(HotkeyEvent),
    /// The hook has to be installed again.
    Back,
}

impl Tracker {
    /// `down` is the key state now, so a key that is already held does not count as a press.
    pub fn set(&mut self, bound: Vec<Bound>, down: impl Fn(u16) -> bool) {
        let mut watched: Vec<u16> = bound.iter().flat_map(Bound::keys).collect();
        watched.sort_unstable();
        watched.dedup();
        self.keys = watched
            .into_iter()
            .map(|vk| Key {
                vk,
                down: down(vk),
                injected: false,
                swallowed: false,
                lags: false,
                differs_since: None,
            })
            .collect();
        self.bound = bound;
        self.pressed.clear();
    }

    pub fn watched(&self) -> impl Iterator<Item = u16> + '_ {
        self.keys.iter().map(|k| k.vk)
    }

    fn available(&self) -> bool {
        !self.desktop_away && !self.asleep
    }

    pub fn key(&mut self, event: KeyEvent) -> Vec<HotkeyEvent> {
        let mut out = Vec::new();
        if !self.available() {
            return out;
        }
        let Some(key) = self.keys.iter_mut().find(|k| k.vk == event.vk) else {
            return out;
        };
        // Cleared by the release itself, not by the key state, which can still be behind.
        key.injected = event.injected && event.down;
        if event.injected {
            key.lags = true;
            return out;
        }
        let mouse = is_mouse(event.vk);
        let repeat = event.down && key.down && !mouse;
        // A button does not repeat, so a second press means that its release went missing.
        let unreleased = event.down
            && key.down
            && mouse
            && self
                .bound
                .iter()
                .any(|b| b.vk == event.vk && self.pressed.contains(&b.id));
        key.down = event.down;
        key.swallowed = event.swallowed && event.down;
        key.differs_since = None;
        if repeat {
            return out;
        }
        key.lags = true;
        if unreleased {
            return vec![self.lose(LostReason::HookRemoved)];
        }
        let own = modifier_bit(event.vk);
        let held = event.modifiers & !own;
        let at_ms = event.at_ms;
        if event.down {
            for binding in &self.bound {
                let now = if binding.vk == 0 {
                    completes(binding, own, held)
                } else {
                    binding.vk == event.vk && matches(binding, held)
                };
                if now && !self.pressed.contains(&binding.id) {
                    self.pressed.push(binding.id);
                    if binding.modifiers_only {
                        self.other_sent = false;
                    }
                    out.push(HotkeyEvent::Pressed {
                        id: binding.id,
                        at_ms,
                    });
                }
            }
            if out.is_empty() {
                out.extend(self.other_key(at_ms));
            }
        } else {
            let bound = &self.bound;
            self.pressed.retain(|id| {
                let released = bound.iter().any(|b| {
                    b.id == *id
                        && (b.vk == event.vk
                            || b.modifiers
                                .iter()
                                .any(|m| sides(*m) & own != 0 && sides(*m) & held == 0))
                });
                if released {
                    out.push(HotkeyEvent::Released { id: *id, at_ms });
                }
                !released
            });
        }
        out
    }

    /// The bound mouse buttons, with their modifiers.
    pub fn buttons(&self) -> impl Iterator<Item = (u16, &[Modifier])> {
        self.bound
            .iter()
            .filter(|b| is_mouse(b.vk))
            .map(|b| (b.vk, b.modifiers.as_slice()))
    }

    /// With the press kept from other programs, Windows would take a `Win` or `Alt` let go
    /// afterwards for a tap, and open the Start menu or a program's menu.
    pub fn needs_mask(&self, id: BindingId) -> bool {
        self.bound.iter().any(|b| {
            b.id == id
                && is_mouse(b.vk)
                && (b.modifiers.contains(&Modifier::Meta) || b.modifiers.contains(&Modifier::Alt))
        })
    }

    /// A key that triggers nothing went down. Which one it is does not matter here.
    pub fn other_key(&mut self, at_ms: u64) -> Option<HotkeyEvent> {
        let held = self
            .bound
            .iter()
            .any(|b| b.modifiers_only && self.pressed.contains(&b.id));
        if !held || self.other_sent || !self.available() {
            return None;
        }
        self.other_sent = true;
        Some(HotkeyEvent::OtherKey { at_ms })
    }

    /// The keys of the shortcuts that are modifiers only.
    pub fn modifiers_only(&self) -> impl Iterator<Item = u16> + '_ {
        self.bound
            .iter()
            .filter(|b| b.modifiers_only)
            .flat_map(Bound::keys)
    }

    /// Asked when two modifiers stop being a press because `vk` was let go. `Win` or `Alt` left
    /// down and then let go would open the Start menu or a program's menu. Not after another
    /// key: the system then knows it was no tap, and nothing may go into its shortcut. Letting
    /// go of `Win` or `Alt` first needs nothing, as the other is still down.
    pub fn needs_mask_after(&self, id: BindingId, vk: u16) -> bool {
        let released = modifier_bit(vk);
        !self.other_sent
            && self.bound.iter().any(|b| {
                b.id == id
                    && b.vk == 0
                    && b.modifiers.iter().any(|m| {
                        matches!(m, Modifier::Meta | Modifier::Alt) && sides(*m) & released == 0
                    })
            })
    }

    /// The cancel key while the dictation key is held: `Escape` with `Ctrl` would open a system
    /// menu. A registered shortcut is kept by Windows already, and a modifier has to get through.
    pub fn swallow(&self) -> Option<u16> {
        if !self.pressed.contains(&BindingId::Dictate) {
            return None;
        }
        self.bound
            .iter()
            .find(|b| b.id == BindingId::Cancel && b.listen_only && modifier_bit(b.vk) == 0)
            .map(|b| b.vk)
    }

    /// True while a missed event would matter soon.
    pub fn unsettled(&self) -> bool {
        !self.pressed.is_empty() || self.keys.iter().any(|k| k.differs_since.is_some())
    }

    /// Compares the events with the key state. True when the hook missed something.
    pub fn poll(&mut self, state: &[(u16, bool)], now_ms: u64) -> bool {
        if !self.available() {
            return false;
        }
        let mut missed = false;
        for key in &mut self.keys {
            let Some(&(_, down)) = state.iter().find(|(vk, _)| *vk == key.vk) else {
                continue;
            };
            // A swallowed key that reads as down got past the hook.
            if key.swallowed && !down {
                key.differs_since = None;
                continue;
            }
            // A missed release is always checked: stopping is the safe direction.
            if key.swallowed || (key.down && !down) || (down && !key.down && !key.injected) {
                let since = *key.differs_since.get_or_insert(now_ms);
                let slow = key.lags && !key.swallowed;
                let grace = if slow { SLOW_HOOK_MS } else { HOOK_GRACE_MS };
                missed |= now_ms.saturating_sub(since) >= grace;
            } else {
                key.lags = false;
                key.differs_since = None;
            }
        }
        missed
    }

    pub fn lose(&mut self, reason: LostReason) -> HotkeyEvent {
        self.pressed.clear();
        HotkeyEvent::Lost { reason }
    }

    /// Takes the key state as the truth, after events may have been missed.
    pub fn resync(&mut self, down: impl Fn(u16) -> bool) {
        for key in &mut self.keys {
            key.down = down(key.vk);
            key.injected = false;
            key.swallowed = false;
            key.lags = false;
            key.differs_since = None;
        }
    }

    /// The administrator prompt, the lock screen and another user's session take the desktop.
    pub fn desktop(&mut self, available: bool) -> Change {
        if self.desktop_away != available {
            return Change::Nothing;
        }
        self.desktop_away = !available;
        if available {
            Change::Back
        } else {
            Change::Lost(self.lose(LostReason::InputDesktopUnavailable))
        }
    }

    pub fn suspend(&mut self) -> Change {
        if self.asleep {
            return Change::Nothing;
        }
        self.asleep = true;
        Change::Lost(self.lose(LostReason::Sleep))
    }

    /// Windows can report a wake without a sleep. The hook is installed again either way.
    pub fn resume(&mut self) -> Change {
        self.asleep = false;
        Change::Back
    }

    /// True while a bound key is down.
    pub fn busy(&self, down: impl Fn(u16) -> bool) -> bool {
        !self.pressed.is_empty() || self.bound.iter().any(|b| self.held(b.vk, &down))
    }

    /// `None` when the shortcut is not bound or the keyboard cannot be seen. The key state can be
    /// behind a press, so the events count too. `poll` notices when a release went missing.
    pub fn is_down(&self, id: BindingId, down: impl Fn(u16) -> bool) -> Option<bool> {
        let binding = self.bound.iter().find(|b| b.id == id)?;
        let unseen = self.keys.iter().any(|k| k.vk == binding.vk && k.swallowed);
        let held = |vk| self.held(vk, &down) || self.keys.iter().any(|k| k.vk == vk && k.down);
        (self.available() && !unseen).then(|| {
            (binding.vk == 0 || held(binding.vk))
                && binding.modifiers.iter().all(|m| {
                    MODIFIER_KEYS
                        .iter()
                        .any(|k| modifier_bit(*k) & sides(*m) != 0 && held(*k))
                })
        })
    }

    /// Down according to the system, and not only because a program says so.
    fn held(&self, vk: u16, down: &impl Fn(u16) -> bool) -> bool {
        down(vk)
            && self
                .keys
                .iter()
                .any(|k| k.vk == vk && (k.down || !k.injected))
    }
}

/// Whether this key makes the two modifiers of a pair complete, with no third one down. The
/// second side of one that is down already changes nothing.
fn completes(binding: &Bound, own: u8, held: u8) -> bool {
    own != 0
        && ALL_MODIFIERS.iter().all(|m| {
            let wanted = binding.modifiers.contains(m);
            wanted == ((held | own) & sides(*m) != 0)
        })
        && binding
            .modifiers
            .iter()
            .any(|m| sides(*m) & own != 0 && sides(*m) & held == 0)
}

/// A registered shortcut wants exactly its modifiers, as Windows does, and so does a mouse
/// button, which has to go on working with others. A watched key may have more held, so that
/// `Escape` still cancels while the dictation key is down.
fn matches(binding: &Bound, held: u8) -> bool {
    ALL_MODIFIERS.iter().all(|m| {
        let wanted = binding.modifiers.contains(m);
        let down = held & sides(*m) != 0;
        if binding.listen_only && !is_mouse(binding.vk) {
            down || !wanted
        } else {
            down == wanted
        }
    })
}

#[cfg(test)]
mod tests;
