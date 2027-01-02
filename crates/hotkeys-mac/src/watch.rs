//! A modifier held alone or a mouse button, which only an event tap sees: what its events mean.

use loosetype_contracts::{LostReason, Modifier, Shortcut};

pub(crate) struct ModifierKey {
    name: &'static str,
    pub code: u16,
    modifier: Modifier,
    /// This side's bit in the event flags, `NX_DEVICE…KEYMASK` of `IOLLEvent.h`.
    side: u64,
}

const fn key(name: &'static str, code: u16, modifier: Modifier, side: u64) -> ModifierKey {
    ModifierKey {
        name,
        code,
        modifier,
        side,
    }
}

const MODIFIER_KEYS: [ModifierKey; 8] = [
    key("ControlLeft", 0x3B, Modifier::Ctrl, 0x0001),
    key("ShiftLeft", 0x38, Modifier::Shift, 0x0002),
    key("ShiftRight", 0x3C, Modifier::Shift, 0x0004),
    key("MetaLeft", 0x37, Modifier::Meta, 0x0008),
    key("MetaRight", 0x36, Modifier::Meta, 0x0010),
    key("AltLeft", 0x3A, Modifier::Alt, 0x0020),
    key("AltRight", 0x3D, Modifier::Alt, 0x0040),
    key("ControlRight", 0x3E, Modifier::Ctrl, 0x2000),
];

const MODIFIERS: [Modifier; 4] = [
    Modifier::Ctrl,
    Modifier::Alt,
    Modifier::Shift,
    Modifier::Meta,
];

/// `CGEventFlags`: on while either side is down.
fn either_side(modifier: Modifier) -> u64 {
    match modifier {
        Modifier::Shift => 0x2_0000,
        Modifier::Ctrl => 0x4_0000,
        Modifier::Alt => 0x8_0000,
        Modifier::Meta => 0x10_0000,
    }
}

#[derive(Clone)]
pub(crate) enum Watch {
    Modifier(&'static ModifierKey),
    /// `number` is the `CGMouseButton`: 2 is the middle one, 3 and 4 are back and forward.
    Button {
        number: u8,
        modifiers: Vec<Modifier>,
    },
}

impl Watch {
    /// `None` when the shortcut is nothing that has to be watched here.
    pub fn of(shortcut: &Shortcut) -> Option<Self> {
        let number = match shortcut.key.as_str() {
            "MouseMiddle" => 2,
            "MouseBack" => 3,
            "MouseForward" => 4,
            name => {
                let key = MODIFIER_KEYS.iter().find(|key| key.name == name)?;
                return shortcut.modifiers.is_empty().then_some(Self::Modifier(key));
            }
        };
        Some(Self::Button {
            number,
            modifiers: shortcut.modifiers.clone(),
        })
    }

    /// The modifiers that are down while the shortcut is held.
    pub fn held_modifiers(shortcut: &Shortcut) -> Vec<Modifier> {
        match Self::of(shortcut) {
            Some(Self::Modifier(key)) => vec![key.modifier],
            _ => shortcut.modifiers.clone(),
        }
    }

    /// A button press is kept from other programs, which takes a tap that can stop events. A
    /// modifier is only watched.
    pub fn keeps_events(&self) -> bool {
        matches!(self, Self::Button { .. })
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Input {
    /// A modifier went down or up.
    Modifier {
        code: u16,
        flags: u64,
    },
    /// A key that is no modifier went down. Which one is not looked at.
    Key,
    Button {
        number: i64,
        down: bool,
        flags: u64,
    },
    /// The system turned the tap off, so events may be missing.
    Disabled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Signal {
    Down,
    Up,
    OtherKey,
    Lost(LostReason),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Answer {
    pub signal: Option<Signal>,
    /// The event must not reach other programs.
    pub keep: bool,
}

/// Looks in a row that must find the key up before its release counts as missed.
const LOOKS_UP: u8 = 2;

pub(crate) struct Tracker {
    watch: Watch,
    held: bool,
    other_sent: bool,
    /// The key state showed this press, so it can be trusted to show the release.
    seen: bool,
    looks_up: u8,
}

impl Tracker {
    pub fn new(watch: Watch) -> Self {
        Self {
            watch,
            held: false,
            other_sent: false,
            seen: false,
            looks_up: 0,
        }
    }

    pub fn handle(&mut self, input: Input) -> Answer {
        let mut answer = Answer::default();
        answer.signal = match (&self.watch, input) {
            (_, Input::Disabled) => self.lose(LostReason::HookRemoved),
            (&Watch::Modifier(key), Input::Modifier { code, flags }) if code == key.code => {
                if !is_down(key, flags) {
                    self.release()
                } else if is_alone(key, flags) {
                    self.press()
                } else {
                    None
                }
            }
            (Watch::Modifier(_), Input::Modifier { code, flags }) => {
                let other = MODIFIER_KEYS.iter().find(|key| key.code == code);
                other
                    .filter(|key| is_down(key, flags))
                    .and_then(|_| self.other_key())
            }
            (Watch::Modifier(_), Input::Key) => self.other_key(),
            (
                Watch::Button { number, modifiers },
                Input::Button {
                    number: button,
                    down,
                    flags,
                },
            ) if i64::from(*number) == button => {
                let exact = MODIFIERS
                    .iter()
                    .all(|m| modifiers.contains(m) == (flags & either_side(*m) != 0));
                if down && exact {
                    answer.keep = true;
                    self.press()
                } else if !down && self.held {
                    answer.keep = true;
                    self.release()
                } else {
                    None
                }
            }
            _ => None,
        };
        answer
    }

    /// Looks whether a release was missed, as after sleep or a locked screen. `down` is what
    /// the key state says now.
    pub fn look(&mut self, down: bool) -> Option<Signal> {
        if !self.held {
            return None;
        }
        if down {
            self.seen = true;
            self.looks_up = 0;
            return None;
        }
        if !self.seen {
            return None;
        }
        self.looks_up += 1;
        (self.looks_up >= LOOKS_UP).then(|| self.release())?
    }

    /// Forgets a press whose release may never arrive.
    pub fn lose(&mut self, reason: LostReason) -> Option<Signal> {
        std::mem::take(&mut self.held).then_some(Signal::Lost(reason))
    }

    /// Neither modifiers nor buttons repeat, so a second press means the release was missed.
    fn press(&mut self) -> Option<Signal> {
        self.held = true;
        self.other_sent = false;
        self.seen = false;
        self.looks_up = 0;
        Some(Signal::Down)
    }

    fn release(&mut self) -> Option<Signal> {
        std::mem::take(&mut self.held).then_some(Signal::Up)
    }

    fn other_key(&mut self) -> Option<Signal> {
        if !self.held || self.other_sent {
            return None;
        }
        self.other_sent = true;
        Some(Signal::OtherKey)
    }
}

/// Some keyboards and remapping tools send no bit for the side.
fn is_down(key: &ModifierKey, flags: u64) -> bool {
    let sides = MODIFIER_KEYS
        .iter()
        .filter(|other| other.modifier == key.modifier)
        .fold(0, |bits, other| bits | other.side);
    flags & either_side(key.modifier) != 0 && (flags & sides == 0 || flags & key.side != 0)
}

/// With another modifier down already, this one is part of a shortcut.
fn is_alone(key: &ModifierKey, flags: u64) -> bool {
    MODIFIER_KEYS
        .iter()
        .filter(|other| other.code != key.code)
        .all(|other| {
            flags & other.side == 0
                && (other.modifier == key.modifier || flags & either_side(other.modifier) == 0)
        })
}

#[cfg(test)]
mod tests;
