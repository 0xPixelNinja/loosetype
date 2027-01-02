//! When to stop waiting for the app to read the clipboard.
//!
//! `NSPasteboardItemDataProvider` does not say who reads, and is asked only once: after that the
//! pasteboard holds the data. So a read proves something only if it came after the paste keys.

use std::time::{Duration, Instant};

/// `None` to wait on. Otherwise whether the text was read after the keys were sent.
///
/// Quitting ends the wait. A read that is not yet `quiet` old then proves nothing: AppKit itself
/// asks for all offered data when the app is told to terminate.
pub(crate) fn settled(
    sent: Instant,
    now: Instant,
    read: Option<Instant>,
    quiet: Duration,
    longest: Duration,
    closing: bool,
) -> Option<bool> {
    let settled = match read {
        // Somebody else was first, and no later read can be seen.
        Some(at) if at < sent => Some(false),
        Some(at) => {
            (now.duration_since(at) >= quiet || now.duration_since(sent) >= longest).then_some(true)
        }
        None => (now.duration_since(sent) >= longest).then_some(false),
    };
    settled.or(closing.then_some(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUIET: Duration = Duration::from_millis(200);
    const LONGEST: Duration = Duration::from_secs(8);

    fn at(now_ms: u64, read_ms: Option<i64>) -> Option<bool> {
        look(now_ms, read_ms, false)
    }

    fn look(now_ms: u64, read_ms: Option<i64>, closing: bool) -> Option<bool> {
        let sent = Instant::now() + Duration::from_secs(60);
        let read = read_ms.map(|ms| {
            let shift = Duration::from_millis(ms.unsigned_abs());
            if ms < 0 { sent - shift } else { sent + shift }
        });
        let now = sent + Duration::from_millis(now_ms);
        settled(sent, now, read, QUIET, LONGEST, closing)
    }

    #[test]
    fn waits_for_quiet_after_the_read() {
        assert_eq!(at(100, Some(10)), None);
        assert_eq!(at(210, Some(10)), Some(true));
        assert_eq!(at(8_000, Some(7_900)), Some(true));
    }

    #[test]
    fn a_read_before_the_keys_proves_nothing_and_ends_the_wait() {
        assert_eq!(at(0, Some(-20)), Some(false));
    }

    #[test]
    fn without_a_read_it_waits_as_long_as_allowed() {
        assert_eq!(at(7_999, None), None);
        assert_eq!(at(8_000, None), Some(false));
    }

    #[test]
    fn quitting_ends_the_wait_and_keeps_only_what_was_proven() {
        assert_eq!(look(50, None, true), Some(false));
        assert_eq!(look(5_000, Some(4_990), true), Some(false));
        assert_eq!(look(5_000, Some(100), true), Some(true));
    }
}
