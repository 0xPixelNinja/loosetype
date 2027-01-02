//! What is said about the app in front, and why a text is only copied.

use loosetype_contracts::{AppKind, CopyReason, DeliverMode, Known, Private, SameTarget, Target};

use crate::apps;

/// The app in front, as far as the system tells it without any permission.
pub(crate) struct Front {
    pub pid: i32,
    pub bundle_id: Option<String>,
    pub name: Option<String>,
}

/// What full access shows of the app in front. Everything is `None` without it.
#[derive(Default)]
pub(crate) struct Focus {
    /// A hash of the focused window's element: equal elements have equal hashes (`CFHash`).
    pub window: Option<u64>,
    pub role: Option<String>,
    pub subrole: Option<String>,
}

/// Without access the field cannot be seen, so only secure input says anything about a password.
/// It is on for the whole system, whichever app is in front.
pub(crate) fn target(front: Option<Front>, focus: Focus, secure_input: bool) -> Target {
    let secure_field = focus.subrole.as_deref() == Some("AXSecureTextField");
    let mut target = Target {
        password: if secure_input || secure_field {
            Known::Yes
        } else {
            Known::Unknown
        },
        ..Target::default()
    };
    // Only these roles are certain. Web editors often give others, which say nothing.
    let (editable, multiline) = match focus.role.as_deref() {
        Some("AXTextField" | "AXComboBox") => (Known::Yes, Known::No),
        Some("AXTextArea") => (Known::Yes, Known::Yes),
        _ => (Known::Unknown, Known::Unknown),
    };
    target.editable = editable;
    target.multiline = multiline;
    if let Some(front) = front {
        target.kind = front
            .bundle_id
            .as_deref()
            .map_or(AppKind::Normal, apps::kind);
        target.app_id = front.bundle_id.map(Private::new);
        target.app_name = front.name.map(Private::new);
        target.window = window(front.pid, focus.window);
    }
    target
}

/// The process in the upper half, and the window's hash in the lower one. Zero there means that
/// the window is not known, and then the process stands for it.
pub(crate) fn window(pid: i32, hash: Option<u64>) -> Option<u64> {
    let pid = u64::try_from(pid).ok().filter(|&pid| pid > 0)?;
    // A known window must not look like an unknown one.
    let low = hash.map_or(0, |hash| (hash & u64::from(u32::MAX)).max(1));
    Some(pid << 32 | low)
}

/// `now` comes from [`window`]. When only one of the two windows of an app is known, they cannot
/// be told apart, and the answer is not `Same`.
pub(crate) fn same(now: Option<u64>, to: &Target) -> SameTarget {
    match (now, to.window) {
        (Some(now), Some(then)) if now == then => SameTarget::Same,
        (Some(now), Some(then)) if now >> 32 == then >> 32 => {
            if now as u32 == 0 || then as u32 == 0 {
                SameTarget::Unknown
            } else {
                SameTarget::Changed
            }
        }
        (Some(_), Some(_)) => SameTarget::Changed,
        _ => SameTarget::Unknown,
    }
}

/// Why nothing may be sent, if so.
pub(crate) fn refusal(
    mode: DeliverMode,
    same: SameTarget,
    password: Known,
    modifiers_held: bool,
    may_send: bool,
) -> Option<CopyReason> {
    match mode {
        DeliverMode::CopyOnly { reason } => Some(reason),
        _ if same != SameTarget::Same => Some(CopyReason::WindowChanged),
        _ if password == Known::Yes => Some(CopyReason::PasswordField),
        _ if modifiers_held || !may_send => Some(CopyReason::NoAccess),
        DeliverMode::Paste | DeliverMode::Type => None,
    }
}

#[cfg(test)]
mod tests {
    use loosetype_contracts::{ErrorCode, Grant, delivery_mode};
    use loosetype_testkit::{MARKER, assert_unmarked};

    use super::*;

    fn front(pid: i32, bundle_id: &str) -> Option<Front> {
        Some(Front {
            pid,
            bundle_id: Some(bundle_id.to_owned()),
            name: Some("Name".to_owned()),
        })
    }

    #[test]
    fn nothing_is_recorded_while_secure_input_is_on() {
        for app in [front(7, "com.apple.Safari"), None] {
            let target = target(app, Focus::default(), true);
            assert_eq!(target.refuses_listening(), Some(ErrorCode::PasswordField));
        }
        let open = target(front(7, "com.apple.Safari"), Focus::default(), false);
        assert_eq!(open.refuses_listening(), None);
        assert_eq!(open.password, Known::Unknown);
    }

    fn focus(window: Option<u64>, role: &str, subrole: Option<&str>) -> Focus {
        Focus {
            window,
            role: Some(role.to_owned()),
            subrole: subrole.map(str::to_owned),
        }
    }

    fn at(pid: i32, hash: Option<u64>) -> Target {
        let shown = Focus {
            window: hash,
            ..Focus::default()
        };
        target(front(pid, "com.apple.Notes"), shown, false)
    }

    #[test]
    fn another_app_or_another_window_is_a_change() {
        let start = at(7, Some(100));
        assert_eq!(same(window(7, Some(100)), &start), SameTarget::Same);
        assert_eq!(same(window(7, Some(101)), &start), SameTarget::Changed);
        assert_eq!(same(window(8, Some(100)), &start), SameTarget::Changed);
        assert_eq!(same(None, &start), SameTarget::Unknown);
        assert_eq!(same(window(-1, None), &start), SameTarget::Unknown);
        let nowhere = target(None, Focus::default(), false);
        assert_eq!(same(window(7, None), &nowhere), SameTarget::Unknown);
    }

    #[test]
    fn a_window_seen_only_once_is_not_taken_for_the_same() {
        assert_eq!(same(window(7, None), &at(7, None)), SameTarget::Same);
        assert_eq!(same(window(7, None), &at(7, Some(1))), SameTarget::Unknown);
        assert_eq!(same(window(7, Some(1)), &at(7, None)), SameTarget::Unknown);
        // A hash whose lower half is zero still counts as a window.
        assert_ne!(window(7, Some(1 << 32)), window(7, None));
    }

    #[test]
    fn a_password_field_and_the_lines_of_a_field_are_recognised() {
        let secure = focus(None, "AXTextField", Some("AXSecureTextField"));
        let secure = target(front(7, "com.apple.Safari"), secure, false);
        assert_eq!(secure.password, Known::Yes);
        let line = target(None, focus(None, "AXTextField", None), false);
        assert_eq!((line.editable, line.multiline), (Known::Yes, Known::No));
        let area = target(None, focus(None, "AXTextArea", None), false);
        assert_eq!(area.multiline, Known::Yes);
        let web = target(None, focus(None, "AXWebArea", None), false);
        assert_eq!(
            (web.editable, web.multiline),
            (Known::Unknown, Known::Unknown)
        );
    }

    #[test]
    fn without_access_the_session_asks_for_a_copy_to_paste_by_hand() {
        let start = target(front(7, "com.apple.Terminal"), Focus::default(), false);
        assert!(start.is_single_line());
        let mode = delivery_mode(&start, &start, SameTarget::Same, &Grant::Denied);
        let why = refusal(mode, SameTarget::Same, start.password, false, false);
        assert_eq!(why, Some(CopyReason::NoAccess));
    }

    #[test]
    fn a_paste_that_was_asked_for_says_why_it_became_a_copy() {
        use DeliverMode::{Paste, Type};
        use SameTarget::{Changed, Same};
        let why = |mode, same, password, held, may| refusal(mode, same, password, held, may);
        assert_eq!(why(Paste, Same, Known::Unknown, false, true), None);
        assert_eq!(why(Type, Same, Known::Unknown, false, true), None);
        let changed = why(Paste, Changed, Known::Yes, true, false);
        assert_eq!(changed, Some(CopyReason::WindowChanged));
        let secure = why(Paste, Same, Known::Yes, true, false);
        assert_eq!(secure, Some(CopyReason::PasswordField));
        for (held, may) in [(true, true), (false, false)] {
            let kept = why(Paste, Same, Known::Unknown, held, may);
            assert_eq!(kept, Some(CopyReason::NoAccess));
        }
        let asked = DeliverMode::CopyOnly {
            reason: CopyReason::Requested,
        };
        let kept = why(asked, Changed, Known::Yes, false, true);
        assert_eq!(kept, Some(CopyReason::Requested));
    }

    #[test]
    fn the_app_in_front_cannot_be_printed() {
        let target = target(front(7, MARKER), Focus::default(), false);
        assert_unmarked(format!("{target:?}").as_bytes());
    }
}
