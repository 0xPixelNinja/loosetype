use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{ErrorCode, Result, Sender};

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type,
)]
#[serde(rename_all = "snake_case")]
pub enum Modifier {
    Ctrl,
    Alt,
    Shift,
    Meta,
}

/// `key` is a W3C `KeyboardEvent.code` value, so the screens and the system listeners use one
/// set of names. A modifier held alone is the key itself: `ControlRight`, `MetaRight`, `Fn`.
///
/// Two modifiers held together have an empty `key` and both in `modifiers`, such as `Ctrl` and
/// `Meta`. Either side of the keyboard counts, in either order, and no third modifier may be
/// down. The press is when both are down, the release when either is let go. Only Windows can
/// bind them; elsewhere `bind` answers `ShortcutUnsupported`. Nothing is taken from other
/// programs, so the system's own shortcuts that start with the same two go on working.
///
/// Three names are ours, for mouse buttons: `MouseMiddle`, `MouseBack` and `MouseForward`. Windows
/// and the Mac can bind them; elsewhere `bind` answers `ShortcutUnsupported`. They want exactly
/// their modifiers, and the press does not reach other programs. Left and right are never
/// shortcuts.
///
/// On the Mac a mouse button and a modifier alone need full access, without it `bind` answers
/// `PermissionDenied`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
pub struct Shortcut {
    pub modifiers: Vec<Modifier>,
    pub key: String,
}

impl Shortcut {
    pub fn new(modifiers: impl IntoIterator<Item = Modifier>, key: &str) -> Self {
        let mut modifiers: Vec<_> = modifiers.into_iter().collect();
        modifiers.sort();
        modifiers.dedup();
        Self {
            modifiers,
            key: key.to_owned(),
        }
    }

    /// A modifier alone, or two together. Only for these does the source send
    /// `HotkeyEvent::OtherKey`: they also start the system's own shortcuts.
    pub fn is_modifiers_only(&self) -> bool {
        self.is_modifier_pair()
            || (self.modifiers.is_empty() && self.key != "CapsLock" && self.needs_listener())
    }

    pub fn is_modifier_pair(&self) -> bool {
        self.key.is_empty() && self.modifiers.len() == 2
    }

    /// True when the system's own shortcut service cannot do it and a key listener is needed.
    pub fn needs_listener(&self) -> bool {
        const PREFIXES: [&str; 4] = ["Control", "Alt", "Shift", "Meta"];
        self.is_modifier_pair()
            || matches!(self.key.as_str(), "Fn" | "CapsLock")
            || PREFIXES.iter().any(|p| self.key.starts_with(p))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum BindingId {
    Dictate,
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Binding {
    pub id: BindingId,
    pub shortcut: Shortcut,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct BindOutcome {
    pub id: BindingId,
    pub error: Option<ErrorCode>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum LostReason {
    HookRemoved,
    PermissionRemoved,
    SecureInput,
    Sleep,
    /// See `StopReason::InputDesktopUnavailable`.
    InputDesktopUnavailable,
}

/// `at_ms` is `Clock::mono_ms`. Repeats and our own injected keys are never reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HotkeyEvent {
    Pressed {
        id: BindingId,
        at_ms: u64,
    },
    Released {
        id: BindingId,
        at_ms: u64,
    },
    /// Another key went down while a shortcut of modifiers only is held. Sent at most once
    /// for each hold, and never says which key. Within `limits::OTHER_KEY_CANCEL_MS` of the press
    /// the session cancels without a message and saves nothing; later it ignores this.
    OtherKey {
        at_ms: u64,
    },
    /// A release may have been missed. The recorder must stop.
    Lost {
        reason: LostReason,
    },
}

pub trait HotkeySource: Send {
    /// Starts sending events. A second call replaces the first sender.
    fn listen(&mut self, events: Sender<HotkeyEvent>) -> Result<()>;
    /// Replaces all bindings, one outcome each. Fails with `Busy` while a bound key is down.
    fn bind(&mut self, bindings: &[Binding]) -> Result<Vec<BindOutcome>>;
    /// Asks the system whether the key is down now. `None` when the system cannot tell.
    fn poll_down(&self, id: BindingId) -> Option<bool>;
    /// Says when a dictation starts and stops recording. A source that can take the cancel key
    /// from other programs for just that long does so, which `press on, press off` needs.
    fn set_recording(&mut self, _recording: bool) {}
}
