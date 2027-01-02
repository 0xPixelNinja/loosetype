//! What the system's answers mean. No system calls, so this is tested on every system.

use loosetype_contracts::{Capability, Grant};

/// `AVAuthorizationStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Microphone {
    NotAsked,
    Restricted,
    Denied,
    Authorized,
    Unrecognised,
}

impl Microphone {
    pub(crate) fn grant(self) -> Grant {
        match self {
            Self::Authorized => Grant::Granted,
            Self::Restricted | Self::Denied => Grant::Denied,
            Self::NotAsked | Self::Unrecognised => Grant::Unknown,
        }
    }

    /// The system asks only once. After that only the settings change the answer.
    pub(crate) fn can_ask(self) -> bool {
        self == Self::NotAsked
    }
}

/// A "no" is `Denied` from macOS 27.3 on too, although what the checks answer for access to
/// chosen apps only is not known. The screens and the session treat `Denied` and `Unknown` alike
/// (text is copied and access is offered), so there is nothing to gain from a case of its own.
pub(crate) fn access(allowed: bool) -> Grant {
    if allowed {
        Grant::Granted
    } else {
        Grant::Denied
    }
}

/// The page of System Settings. Apple does not document these addresses.
pub(crate) fn settings_address(capability: Capability) -> Option<&'static str> {
    match capability {
        Capability::Microphone => {
            Some("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone")
        }
        Capability::SendPaste | Capability::ReadContext => {
            Some("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        }
        Capability::GlobalShortcut | Capability::ModifierShortcut => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_authorized_microphone_is_granted() {
        use Microphone::{Authorized, Denied, NotAsked, Restricted, Unrecognised};
        assert_eq!(Authorized.grant(), Grant::Granted);
        assert_eq!(Denied.grant(), Grant::Denied);
        assert_eq!(Restricted.grant(), Grant::Denied);
        assert_eq!(NotAsked.grant(), Grant::Unknown);
        assert_eq!(Unrecognised.grant(), Grant::Unknown);
    }

    #[test]
    fn the_question_is_only_for_a_user_who_has_not_answered() {
        use Microphone::{Authorized, Denied, NotAsked, Restricted, Unrecognised};
        assert!(NotAsked.can_ask());
        for status in [Authorized, Denied, Restricted, Unrecognised] {
            assert!(!status.can_ask(), "{status:?}");
        }
    }

    #[test]
    fn the_microphone_and_full_access_have_their_own_pages() {
        let page = |capability| settings_address(capability).and_then(|a| a.split_once('?'));
        assert_eq!(
            page(Capability::Microphone).unwrap().1,
            "Privacy_Microphone"
        );
        assert_eq!(page(Capability::SendPaste), page(Capability::ReadContext));
        assert_eq!(
            page(Capability::SendPaste).unwrap().1,
            "Privacy_Accessibility"
        );
        assert_eq!(page(Capability::GlobalShortcut), None);
        assert_eq!(page(Capability::ModifierShortcut), None);
    }

    #[test]
    fn a_yes_is_granted_and_a_no_is_denied() {
        assert_eq!(access(true), Grant::Granted);
        assert_eq!(access(false), Grant::Denied);
    }
}
