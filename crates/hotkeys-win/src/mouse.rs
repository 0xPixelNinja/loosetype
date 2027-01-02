//! What a mouse event means to the hook, which has to decide at once what other programs get.

use std::sync::atomic::{AtomicU8, AtomicU16, Ordering};

use loosetype_contracts::Modifier;

use crate::keys::{ALL_MODIFIERS, is_mouse, sides};

const MIDDLE: u16 = 0x04;

/// The button and whether it went down, for a low-level mouse message. Movement, the wheel and
/// the left and right buttons are nothing to us.
pub(crate) fn button(message: u32, data: u32) -> Option<(u16, bool)> {
    const MIDDLE_DOWN: u32 = 0x207;
    const MIDDLE_UP: u32 = 0x208;
    const X_DOWN: u32 = 0x20B;
    const X_UP: u32 = 0x20C;
    match message {
        MIDDLE_DOWN | MIDDLE_UP => Some((MIDDLE, message == MIDDLE_DOWN)),
        X_DOWN | X_UP => {
            let vk = match data >> 16 {
                1 => 0x05,
                2 => 0x06,
                _ => return None,
            };
            Some((vk, message == X_DOWN))
        }
        _ => None,
    }
}

/// One bit for each set of modifiers, whichever side of the keyboard they are on.
fn combination(has: impl Fn(Modifier) -> bool) -> u16 {
    let set = ALL_MODIFIERS
        .iter()
        .enumerate()
        .fold(0, |set, (n, m)| set | (u16::from(has(*m)) << n));
    1 << set
}

#[derive(Default)]
pub(crate) struct Buttons {
    /// For each button, the combinations of modifiers it is bound with.
    bound: [AtomicU16; 3],
    /// The buttons whose press was kept from other programs and whose release is still to come.
    swallowed: AtomicU8,
}

impl Buttons {
    pub fn set<'a>(&self, bound: impl Iterator<Item = (u16, &'a [Modifier])>) {
        let mut sets = [0_u16; 3];
        for (vk, modifiers) in bound.filter(|(vk, _)| is_mouse(*vk)) {
            sets[usize::from(vk - MIDDLE)] |= combination(|m| modifiers.contains(&m));
        }
        for (slot, set) in self.bound.iter().zip(sets) {
            slot.store(set, Ordering::Release);
        }
    }

    /// A button went down or up with these modifier keys held, as bits of `MODIFIER_KEYS`.
    /// True when other programs must not get the event.
    pub fn event(&self, vk: u16, down: bool, held: u8) -> bool {
        if !is_mouse(vk) {
            return false;
        }
        let bit = 1 << (vk - MIDDLE);
        if !down {
            // Also after the button was unbound: they never got the press.
            return self.swallowed.fetch_and(!bit, Ordering::AcqRel) & bit != 0;
        }
        // A press decides afresh, so a release that never came cannot linger.
        let combination = combination(|m| held & sides(m) != 0);
        let keep = self.bound[usize::from(vk - MIDDLE)].load(Ordering::Acquire) & combination != 0;
        if keep {
            self.swallowed.fetch_or(bit, Ordering::AcqRel);
        } else {
            self.swallowed.fetch_and(!bit, Ordering::AcqRel);
        }
        keep
    }

    /// The hook stays while a button is bound, and until a kept press has had its release.
    pub fn needs_hook(&self) -> bool {
        self.swallowed.load(Ordering::Acquire) != 0
            || self.bound.iter().any(|b| b.load(Ordering::Acquire) != 0)
    }
}

#[cfg(test)]
mod tests;
