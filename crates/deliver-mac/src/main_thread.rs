//! Running a step on the main thread and waiting for its answer.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::sync_channel;
use std::time::{Duration, Instant};

use objc2::MainThreadMarker;
use objc2::rc::autoreleasepool;

use crate::closing::Closing;

/// Hands work to the main run loop.
pub(crate) type OnMain = Box<dyn Fn(Box<dyn FnOnce() + Send>) + Send + Sync>;

/// A main thread that has not run a short step after this long is stuck.
const WAIT: Duration = Duration::from_secs(2);
const LOOK_AGAIN: Duration = Duration::from_millis(10);

/// `None` when the main thread did not get to it, also because the app is quitting. The work is then not done later either, unless
/// it had just begun.
pub(crate) fn run<T: Send + 'static>(
    on_main: &OnMain,
    closing: &Closing,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    if MainThreadMarker::new().is_some() {
        return Some(autoreleasepool(|_| work()));
    }
    let (answer, answered) = sync_channel(1);
    let given_up = Arc::new(AtomicBool::new(false));
    let late = Arc::clone(&given_up);
    on_main(Box::new(move || {
        if !late.load(Ordering::SeqCst) {
            drop(answer.send(autoreleasepool(|_| work())));
        }
    }));
    let began = Instant::now();
    while began.elapsed() < WAIT && !closing.begun() {
        if let Ok(result) = answered.recv_timeout(LOOK_AGAIN) {
            return Some(result);
        }
    }
    given_up.store(true, Ordering::SeqCst);
    // It may have been done just before.
    answered.try_recv().ok()
}
