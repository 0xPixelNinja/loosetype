//! When to stop waiting for the app to read the clipboard.

use std::time::{Duration, Instant};

/// One request for the promised text: when, and by which process if Windows says.
pub type Read = (Instant, Option<u32>);

/// The app that should read the text.
#[derive(Clone, Copy)]
pub struct App {
    pub process: u32,
    /// A Chromium program opens the clipboard without a window, so Windows cannot name its read.
    /// Set only with a writable field in focus: it reads on the paste keys even when nothing can
    /// take the text.
    pub reads_unnamed: bool,
}

/// The reads after the keys that are the app's own. An unnamed one is taken for it only when nobody
/// at all read before the keys: a clipboard manager reads at once, and would have by then.
fn own(sent: Instant, reads: &[Read], app: App) -> impl Iterator<Item = &Read> {
    let read_early = reads.iter().any(|(at, _)| *at < sent);
    reads.iter().filter(move |(at, reader)| {
        *at >= sent
            && match reader {
                Some(process) => *process == app.process,
                None => app.reads_unnamed && !read_early,
            }
    })
}

/// Whether the text has been handed to somebody else, or before the keys. Windows then says
/// nothing about a later read by the app.
pub fn others_read(sent: Instant, reads: &[Read], app: App) -> bool {
    own(sent, reads, app).count() < reads.len()
}

/// `None` to wait on. Otherwise whether the app read the text after the keys were sent. A read by a
/// clipboard manager or a remote desktop service proves nothing.
pub fn settled(
    sent: Instant,
    now: Instant,
    reads: &[Read],
    app: App,
    quiet: Duration,
    longest: Duration,
) -> Option<bool> {
    let last = own(sent, reads, app).map(|(at, _)| *at).max();
    let quiet_enough = last.is_some_and(|at| now.duration_since(at) >= quiet);
    (quiet_enough || now.duration_since(sent) >= longest).then_some(last.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUIET: Duration = Duration::from_millis(200);
    const LONGEST: Duration = Duration::from_secs(8);
    const APP: App = App {
        process: 7,
        reads_unnamed: false,
    };
    const CHROMIUM: App = App {
        process: 7,
        reads_unnamed: true,
    };
    const OWN: Option<u32> = Some(7);

    fn sent() -> Instant {
        Instant::now() + Duration::from_secs(60)
    }

    /// Reads at these times, in milliseconds from the keys.
    fn reads(sent: Instant, reads_ms: &[(i64, Option<u32>)]) -> Vec<Read> {
        let shift = |ms: i64| {
            if ms < 0 {
                sent - Duration::from_millis(ms.unsigned_abs())
            } else {
                sent + Duration::from_millis(ms as u64)
            }
        };
        reads_ms.iter().map(|&(ms, by)| (shift(ms), by)).collect()
    }

    fn at(app: App, now_ms: u64, reads_ms: &[(i64, Option<u32>)]) -> Option<bool> {
        let sent = sent();
        let now = sent + Duration::from_millis(now_ms);
        settled(sent, now, &reads(sent, reads_ms), app, QUIET, LONGEST)
    }

    #[test]
    fn waits_for_quiet_after_the_last_read_of_the_app() {
        assert_eq!(at(APP, 100, &[(10, OWN)]), None);
        assert_eq!(at(APP, 300, &[(10, OWN), (150, OWN)]), None);
        assert_eq!(at(APP, 350, &[(10, OWN), (150, OWN)]), Some(true));
    }

    #[test]
    fn reads_by_others_and_earlier_reads_prove_nothing() {
        let others = [(-50, OWN), (10, Some(8)), (20, None)];
        assert_eq!(at(APP, 300, &others), None);
        assert_eq!(at(APP, 8_000, &others), Some(false));
        assert_eq!(at(APP, 8_000, &[(7_900, OWN)]), Some(true));
    }

    #[test]
    fn an_unnamed_read_is_the_apps_only_for_chromium() {
        assert_eq!(at(CHROMIUM, 300, &[(10, None)]), Some(true));
        assert_eq!(at(APP, 8_000, &[(10, None)]), Some(false));
    }

    #[test]
    fn an_unnamed_read_proves_nothing_once_anybody_read_before_the_keys() {
        for early in [None, OWN, Some(8)] {
            assert_eq!(
                at(CHROMIUM, 8_000, &[(-40, early), (10, None)]),
                Some(false)
            );
        }
        assert_eq!(at(CHROMIUM, 8_000, &[(10, Some(8))]), Some(false));
    }

    #[test]
    fn a_read_that_is_not_the_apps_is_noticed() {
        let sent = sent();
        assert!(!others_read(sent, &reads(sent, &[(10, None)]), CHROMIUM));
        assert!(others_read(sent, &reads(sent, &[(10, None)]), APP));
        assert!(others_read(sent, &reads(sent, &[(-10, OWN)]), APP));
    }
}
