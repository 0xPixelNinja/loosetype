//! Erases what has expired: at start, every hour, and when the time to undo a deletion is over.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use loosetype_contracts::{Clock, Store};

const EVERY: Duration = Duration::from_secs(3_600);
/// The store compares with the system's clock, which is not the one that wakes us.
const SPARE: Duration = Duration::from_millis(200);

#[derive(Clone)]
pub struct Cleaner(Sender<Instant>);

impl Cleaner {
    pub fn new() -> (Self, Receiver<Instant>) {
        let (sender, asked) = mpsc::channel();
        (Self(sender), asked)
    }

    /// Also clean up once this much time has passed.
    pub fn after(&self, time: Duration) {
        // Fails only when the app is ending, and the next start cleans up.
        let _ = self.0.send(Instant::now() + time + SPARE);
    }
}

/// `erased` is called when something is gone.
pub fn start(
    store: Arc<dyn Store>,
    clock: Arc<dyn Clock>,
    asked: Receiver<Instant>,
    erased: impl Fn() + Send + 'static,
) {
    thread::spawn(move || {
        let mut hourly = Instant::now();
        let mut due: Vec<Instant> = Vec::new();
        loop {
            let next = due.iter().copied().fold(hourly, Instant::min);
            match asked.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(at) => due.push(at),
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {
                    let now = Instant::now();
                    due.retain(|at| *at > now);
                    hourly = now + EVERY;
                    match store.purge(clock.now_ms()) {
                        Ok(0) => {}
                        Ok(_) => erased(),
                        Err(error) => tracing::warn!(code = %error.code, "history not cleaned up"),
                    }
                }
            }
        }
    });
}
