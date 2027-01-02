//! Lets a delivery know that the app is quitting. The main thread then waits for the delivery, so
//! the delivery may no longer wait for the main thread or for another app.

use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

#[derive(Default)]
pub(crate) struct Closing {
    begun: Mutex<bool>,
    news: Condvar,
}

impl Closing {
    pub fn begin(&self) {
        *self.begun.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.news.notify_all();
    }

    pub fn begun(&self) -> bool {
        *self.begun.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sleeps, but not past the moment the app begins to quit.
    pub fn pause(&self, time: Duration) {
        let begun = self.begun.lock().unwrap_or_else(PoisonError::into_inner);
        drop(self.news.wait_timeout_while(begun, time, |begun| !*begun));
    }
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::Instant;

    use super::*;

    #[test]
    fn quitting_ends_every_pause() {
        let closing = Closing::default();
        let began = Instant::now();
        thread::scope(|scope| {
            scope.spawn(|| closing.pause(Duration::from_secs(60)));
            thread::sleep(Duration::from_millis(20));
            closing.begin();
        });
        closing.pause(Duration::from_secs(60));
        assert!(began.elapsed() < Duration::from_secs(30));
        assert!(closing.begun());
    }

    #[test]
    fn a_pause_lasts_while_the_app_runs() {
        let closing = Closing::default();
        let began = Instant::now();
        closing.pause(Duration::from_millis(30));
        assert!(began.elapsed() >= Duration::from_millis(30));
        assert!(!closing.begun());
    }
}
