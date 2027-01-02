//! What is said about the app in front, and why a text is only copied.

use loosetype_contracts::{AppKind, CopyReason, DeliverMode, Known, Private, SameTarget, Target};

use crate::apps;

/// The app in front, as far as the system tells it without any permission.
pub(crate) struct Front {
    pub pid: i32,
    pub bundle_id: Option<String>,
    pub name: Option<String>,
    /// From [`in_front`].
    pub windows: Option<u32>,
}

/// What full access shows of the app in front. Everything is `None` without it.
#[derive(Default)]
pub(crate) struct Focus {
    /// A hash of the focused window's element: equal elements have equal hashes (`CFHash`).
    pub window: Option<u64>,
    /// The same of the focused field.
    pub field: Option<u64>,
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
    target.field = focus.field;
    if let Some(front) = front {
        target.kind = front
            .bundle_id
            .as_deref()
            .map_or(AppKind::Normal, apps::kind);
        target.app_id = front.bundle_id.map(Private::new);
        target.app_name = front.name.map(Private::new);
        target.window = window(front.pid, focus.window, front.windows);
    }
    target
}

/// Windows above this level are menus, tooltips and the like (`kCGDockWindowLevel`).
const LEVELS_WITH_FIELDS: std::ops::Range<i64> = 0..20;

/// One number for the front windows of an app, from the level and number of each of its windows,
/// front to back. A dialog or a floating panel may have the focus instead of the window behind it,
/// so the first window of every level counts. Full-screen games may have only a window far above.
pub(crate) fn in_front(windows: impl Iterator<Item = (i64, u32)>) -> Option<u32> {
    let windows: Vec<_> = windows.collect();
    let mut levels = Vec::new();
    let mut folded = None;
    for &(level, number) in &windows {
        if LEVELS_WITH_FIELDS.contains(&level) && !levels.contains(&level) {
            levels.push(level);
            let before: u32 = folded.unwrap_or(0);
            folded = Some(before.wrapping_mul(0x9E37_79B1) ^ number);
        }
    }
    folded.or(windows.first().map(|&(_, number)| number))
}

const HASH_BITS: u32 = 22;
const FRONT_BITS: u32 = 24;

/// The process, a hash of what the app calls its focused window, and the number from [`in_front`],
/// from the upper to the lower bits. Zero in either of the last two means that it is not known.
pub(crate) fn window(pid: i32, hash: Option<u64>, front: Option<u32>) -> Option<u64> {
    let pid = u64::try_from(pid).ok().filter(|&pid| pid > 0)?;
    // What is known must not look unknown. The multiplication brings every bit of the hash into
    // those that are kept.
    let hash = hash.map_or(0, |hash| {
        (hash.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (u64::BITS - HASH_BITS)).max(1)
    });
    let front = front.map_or(0, |front| {
        (u64::from(front) & ((1 << FRONT_BITS) - 1)).max(1)
    });
    // No process number on a Mac is above 99999.
    Some(pid << (HASH_BITS + FRONT_BITS) | hash << FRONT_BITS | front)
}

/// The process, the hash and the front number.
fn parts(window: u64) -> (u64, Option<u64>, Option<u64>) {
    let known = |bits: u64| (bits != 0).then_some(bits);
    (
        window >> (HASH_BITS + FRONT_BITS),
        known(window >> FRONT_BITS & ((1 << HASH_BITS) - 1)),
        known(window & ((1 << FRONT_BITS) - 1)),
    )
}

/// `now` comes from [`window`]. The app's own word decides. An app that was too busy to answer both
/// times is judged by its windows in front, and without those nothing is certain.
pub(crate) fn same(now: Option<u64>, to: &Target) -> SameTarget {
    let (Some(now), Some(then)) = (now, to.window) else {
        return SameTarget::Unknown;
    };
    let ((pid, hash, front), (old_pid, old_hash, old_front)) = (parts(now), parts(then));
    if pid != old_pid {
        return SameTarget::Changed;
    }
    match (hash.zip(old_hash), front.zip(old_front)) {
        (Some((now, then)), _) | (None, Some((now, then))) if now == then => SameTarget::Same,
        (None, None) => SameTarget::Unknown,
        _ => SameTarget::Changed,
    }
}

/// What to do when the old clipboard cannot be saved and would be lost by a paste.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Unsaved {
    /// Typing leaves the clipboard alone.
    Type,
    Paste,
    /// Only history keeps the text.
    Nothing,
}

/// Without a field that shows what was typed we could not say whether the text arrived. A copy
/// would then have to back it up, which costs the old content just the same. So nothing is done for
/// content that is only large or slow: it is soon replaced by something else. But whoever forbids
/// reading the clipboard does so for good, and would never get any text.
pub(crate) fn unsaved(forbidden: bool, can_check: bool) -> Unsaved {
    match (can_check, forbidden) {
        (true, _) => Unsaved::Type,
        (false, true) => Unsaved::Paste,
        (false, false) => Unsaved::Nothing,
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
            windows: None,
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
            field: Some(5),
            role: Some(role.to_owned()),
            subrole: subrole.map(str::to_owned),
        }
    }

    fn at(pid: i32, hash: Option<u64>, windows: Option<u32>) -> Target {
        let app = front(pid, "com.apple.Notes").map(|app| Front { windows, ..app });
        let shown = Focus {
            window: hash,
            ..Focus::default()
        };
        target(app, shown, false)
    }

    #[test]
    fn another_app_or_another_window_is_a_change() {
        let start = at(7, Some(100), Some(1));
        assert_eq!(
            same(window(7, Some(100), Some(1)), &start),
            SameTarget::Same
        );
        assert_eq!(
            same(window(7, Some(101), Some(1)), &start),
            SameTarget::Changed
        );
        assert_eq!(
            same(window(8, Some(100), Some(1)), &start),
            SameTarget::Changed
        );
        assert_eq!(same(None, &start), SameTarget::Unknown);
        assert_eq!(same(window(-1, None, Some(1)), &start), SameTarget::Unknown);
        let nowhere = target(None, Focus::default(), false);
        assert_eq!(
            same(window(7, None, Some(1)), &nowhere),
            SameTarget::Unknown
        );
        // The app says it is the same window; only something opened in front of it.
        assert_eq!(
            same(window(7, Some(100), Some(2)), &start),
            SameTarget::Same
        );
    }

    #[test]
    fn an_app_that_does_not_name_its_window_is_judged_by_the_one_in_front() {
        for (then, now) in [(None, None), (Some(1), None), (None, Some(1))] {
            let start = at(7, then, Some(40));
            assert_eq!(same(window(7, now, Some(40)), &start), SameTarget::Same);
            assert_eq!(same(window(7, now, Some(41)), &start), SameTarget::Changed);
            assert_eq!(same(window(7, now, None), &start), SameTarget::Unknown);
            let unseen = at(7, then, None);
            assert_eq!(same(window(7, now, None), &unseen), SameTarget::Unknown);
        }
    }

    #[test]
    fn the_largest_process_number_and_odd_hashes_keep_their_place() {
        let start = at(99_999, None, Some(u32::MAX));
        let same_now = same(window(99_999, None, Some(u32::MAX)), &start);
        assert_eq!(same_now, SameTarget::Same);
        assert_eq!(
            same(window(99_998, None, Some(u32::MAX)), &start),
            SameTarget::Changed
        );
        // Known, even when the bits that are kept are all zero.
        assert_ne!(window(7, Some(0), None), window(7, None, None));
        assert_ne!(window(7, None, Some(1 << 24)), window(7, None, None));
        // Hashes of neighbouring objects differ in few bits, wherever those are.
        assert_ne!(
            window(7, Some(1 << 40), None),
            window(7, Some(1 << 41), None)
        );
    }

    #[test]
    fn the_front_window_of_each_level_counts_and_menus_do_not() {
        let number = |windows: &[(i64, u32)]| in_front(windows.iter().copied());
        let plain = number(&[(0, 5), (0, 4)]);
        assert!(plain.is_some());
        assert_eq!(number(&[(101, 9), (0, 5), (0, 4)]), plain);
        assert_eq!(number(&[(0, 5), (0, 3)]), plain);
        assert_ne!(number(&[(0, 4), (0, 5)]), plain);
        let panel = number(&[(3, 8), (0, 5)]);
        assert_ne!(panel, plain);
        assert_ne!(number(&[(3, 8), (0, 4)]), panel);
        assert_ne!(number(&[(3, 7), (0, 5)]), panel);
        assert_eq!(number(&[(2_147_483_628, 6)]), Some(6));
        assert_eq!(number(&[]), None);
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
        assert_eq!(area.field, Some(5));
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
    fn what_cannot_be_saved_is_not_replaced_unless_it_never_can_be() {
        assert_eq!(unsaved(false, true), Unsaved::Type);
        assert_eq!(unsaved(true, true), Unsaved::Type);
        assert_eq!(unsaved(false, false), Unsaved::Nothing);
        assert_eq!(unsaved(true, false), Unsaved::Paste);
    }

    #[test]
    fn the_app_in_front_cannot_be_printed() {
        let target = target(front(7, MARKER), Focus::default(), false);
        assert_unmarked(format!("{target:?}").as_bytes());
    }
}
