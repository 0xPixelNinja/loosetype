//! What is said about the app in front, and why a text is only copied.

use loosetype_contracts::{AppKind, CopyReason, DeliverMode, Known, Private, SameTarget, Target};

use crate::apps;

/// The app in front, as far as the system tells it without any permission.
pub(crate) struct Front {
    pub pid: i32,
    pub bundle_id: Option<String>,
    pub name: Option<String>,
}

/// Without access the field cannot be seen, so only secure input says anything about a password.
/// It is on for the whole system, whichever app is in front.
pub(crate) fn target(front: Option<Front>, secure_input: bool) -> Target {
    let mut target = Target {
        password: if secure_input {
            Known::Yes
        } else {
            Known::Unknown
        },
        ..Target::default()
    };
    if let Some(front) = front {
        target.kind = front
            .bundle_id
            .as_deref()
            .map_or(AppKind::Normal, apps::kind);
        target.app_id = front.bundle_id.map(Private::new);
        target.app_name = front.name.map(Private::new);
        target.window = window(front.pid);
    }
    target
}

/// Windows of other apps cannot be told apart here, so the process stands for the window.
fn window(pid: i32) -> Option<u64> {
    u64::try_from(pid).ok().filter(|&pid| pid > 0)
}

pub(crate) fn same(front_pid: Option<i32>, to: &Target) -> SameTarget {
    match (front_pid.and_then(window), to.window) {
        (Some(now), Some(then)) if now == then => SameTarget::Same,
        (Some(_), Some(_)) => SameTarget::Changed,
        _ => SameTarget::Unknown,
    }
}

/// Keys are never sent, so a paste that was asked for ends as a copy too.
pub(crate) fn copy_reason(mode: DeliverMode, same: SameTarget, secure_input: bool) -> CopyReason {
    match mode {
        DeliverMode::CopyOnly { reason } => reason,
        DeliverMode::Paste | DeliverMode::Type if same != SameTarget::Same => {
            CopyReason::WindowChanged
        }
        DeliverMode::Paste | DeliverMode::Type if secure_input => CopyReason::PasswordField,
        DeliverMode::Paste | DeliverMode::Type => CopyReason::NoAccess,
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
            let target = target(app, true);
            assert_eq!(target.refuses_listening(), Some(ErrorCode::PasswordField));
        }
        let open = target(front(7, "com.apple.Safari"), false);
        assert_eq!(open.refuses_listening(), None);
        assert_eq!(open.password, Known::Unknown);
    }

    #[test]
    fn another_app_in_front_is_a_change() {
        let start = target(front(7, "com.apple.Notes"), false);
        assert_eq!(same(Some(7), &start), SameTarget::Same);
        assert_eq!(same(Some(8), &start), SameTarget::Changed);
        assert_eq!(same(None, &start), SameTarget::Unknown);
        assert_eq!(same(Some(-1), &start), SameTarget::Unknown);
        assert_eq!(same(Some(7), &target(None, false)), SameTarget::Unknown);
    }

    #[test]
    fn without_access_the_session_asks_for_a_copy_to_paste_by_hand() {
        let start = target(front(7, "com.apple.Terminal"), false);
        assert!(start.is_single_line());
        let mode = delivery_mode(&start, &start, SameTarget::Same, &Grant::Denied);
        assert_eq!(
            copy_reason(mode, SameTarget::Same, false),
            CopyReason::NoAccess
        );
    }

    #[test]
    fn a_paste_that_was_asked_for_says_why_it_became_a_copy() {
        let paste = DeliverMode::Paste;
        let changed = copy_reason(paste, SameTarget::Changed, true);
        assert_eq!(changed, CopyReason::WindowChanged);
        let secure = copy_reason(paste, SameTarget::Same, true);
        assert_eq!(secure, CopyReason::PasswordField);
        let typed = copy_reason(DeliverMode::Type, SameTarget::Same, false);
        assert_eq!(typed, CopyReason::NoAccess);
        let asked = DeliverMode::CopyOnly {
            reason: CopyReason::Requested,
        };
        let kept = copy_reason(asked, SameTarget::Changed, true);
        assert_eq!(kept, CopyReason::Requested);
    }

    #[test]
    fn the_app_in_front_cannot_be_printed() {
        let target = target(front(7, MARKER), false);
        assert_unmarked(format!("{target:?}").as_bytes());
    }
}
