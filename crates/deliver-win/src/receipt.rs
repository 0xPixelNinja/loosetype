//! When to stop waiting for the app to read the clipboard.

use std::time::{Duration, Instant};

/// One request for the promised text: when, and by which process if Windows says.
pub type Read = (Instant, Option<u32>);

/// `None` to wait on. Otherwise whether the process `app` read the text after the keys were sent.
/// A read by a clipboard manager, a remote desktop service or an unnamed program proves nothing.
pub fn settled(
    sent: Instant,
    now: Instant,
    reads: &[Read],
    app: u32,
    quiet: Duration,
    longest: Duration,
) -> Option<bool> {
    let last = reads
        .iter()
        .filter(|(at, reader)| *at >= sent && *reader == Some(app))
        .map(|(at, _)| *at)
        .max();
    let quiet_enough = last.is_some_and(|at| now.duration_since(at) >= quiet);
    (quiet_enough || now.duration_since(sent) >= longest).then_some(last.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUIET: Duration = Duration::from_millis(200);
    const LONGEST: Duration = Duration::from_secs(8);
    const APP: u32 = 7;

    fn at(now_ms: u64, reads_ms: &[(i64, Option<u32>)]) -> Option<bool> {
        let sent = Instant::now() + Duration::from_secs(60);
        let shift = |ms: i64| {
            if ms < 0 {
                sent - Duration::from_millis(ms.unsigned_abs())
            } else {
                sent + Duration::from_millis(ms as u64)
            }
        };
        let reads: Vec<_> = reads_ms.iter().map(|&(ms, by)| (shift(ms), by)).collect();
        settled(sent, shift(now_ms as i64), &reads, APP, QUIET, LONGEST)
    }

    #[test]
    fn waits_for_quiet_after_the_last_read_of_the_app() {
        assert_eq!(at(100, &[(10, Some(APP))]), None);
        assert_eq!(at(300, &[(10, Some(APP)), (150, Some(APP))]), None);
        assert_eq!(at(350, &[(10, Some(APP)), (150, Some(APP))]), Some(true));
    }

    #[test]
    fn reads_by_others_and_earlier_reads_prove_nothing() {
        let others = [(-50, Some(APP)), (10, Some(8)), (20, None)];
        assert_eq!(at(300, &others), None);
        assert_eq!(at(8_000, &others), Some(false));
        assert_eq!(at(8_000, &[(7_900, Some(APP))]), Some(true));
    }
}
