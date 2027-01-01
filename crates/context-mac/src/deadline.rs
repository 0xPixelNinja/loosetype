//! Answers on time even when the other app never does.

use std::sync::mpsc::{RecvTimeoutError, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use crate::policy::Outcome;

/// Runs `work` on its own thread and gives up on it after `limit`. `work` is told when that is,
/// so that it can stop by itself soon after.
pub(crate) fn within(
    limit: Duration,
    work: impl FnOnce(Instant) -> Outcome + Send + 'static,
) -> Outcome {
    let end = Instant::now() + limit;
    let (answer, answered) = sync_channel(1);
    let worker = thread::Builder::new()
        .name("context-reader".into())
        // Nobody listens to a late answer, so it is dropped.
        .spawn(move || drop(answer.send(work(end))));
    if worker.is_err() {
        return Outcome::Unavailable;
    }
    match answered.recv_timeout(limit) {
        Ok(outcome) => outcome,
        Err(RecvTimeoutError::Timeout) => Outcome::TimedOut,
        Err(RecvTimeoutError::Disconnected) => Outcome::Unavailable,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::*;

    #[test]
    fn a_hanging_app_does_not_delay_the_answer() {
        let (release, hang) = channel::<()>();
        let started = Instant::now();
        let outcome = within(Duration::from_millis(20), move |_| {
            let _ = hang.recv();
            Outcome::Unavailable
        });
        assert_eq!(outcome, Outcome::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(5));
        drop(release);
    }

    #[test]
    fn a_quick_answer_comes_through() {
        let outcome = within(Duration::from_secs(5), |_| Outcome::UnknownField);
        assert_eq!(outcome, Outcome::UnknownField);
    }

    #[test]
    fn a_failed_worker_is_no_text() {
        let outcome = within(Duration::from_secs(5), |_| panic!("simulated"));
        assert_eq!(outcome, Outcome::Unavailable);
    }
}
