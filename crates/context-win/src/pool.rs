//! Calls that may never return, each on a thread that can be left behind.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

/// Builds, on the new thread, the function that thread will serve with.
type Start<Q, A> = dyn Fn() -> Box<dyn FnMut(Q) -> A> + Send + Sync;
type Jobs<Q, A> = Sender<(Q, Sender<A>)>;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Miss {
    /// No answer in time, or every thread allowed is still stuck.
    Late,
    /// The thread could not start or died.
    Gone,
}

pub(crate) struct Pool<Q, A> {
    start: Arc<Start<Q, A>>,
    idle: Mutex<Option<Jobs<Q, A>>>,
    alive: Arc<AtomicUsize>,
    limit: usize,
}

impl<Q: Send + 'static, A: Send + 'static> Pool<Q, A> {
    /// `limit` counts every thread that still runs, the stuck ones included.
    pub(crate) fn new(
        limit: usize,
        start: impl Fn() -> Box<dyn FnMut(Q) -> A> + Send + Sync + 'static,
    ) -> Self {
        let pool = Self {
            start: Arc::new(start),
            idle: Mutex::new(None),
            alive: Arc::new(AtomicUsize::new(0)),
            limit,
        };
        // Started ahead, so the first call does not pay for it. A failure shows at that call.
        if let Ok(jobs) = pool.spawn() {
            *pool.idle() = Some(jobs);
        }
        pool
    }

    pub(crate) fn run(&self, job: Q, wait: Duration) -> Result<A, Miss> {
        let idle = self.idle().take();
        let jobs = match idle {
            Some(jobs) => jobs,
            None => self.spawn()?,
        };
        let (reply, answer) = channel();
        jobs.send((job, reply)).map_err(|_| Miss::Gone)?;
        match answer.recv_timeout(wait) {
            Ok(answer) => {
                *self.idle() = Some(jobs);
                Ok(answer)
            }
            // Dropping `jobs` here ends the thread once its call returns.
            Err(RecvTimeoutError::Timeout) => Err(Miss::Late),
            Err(RecvTimeoutError::Disconnected) => Err(Miss::Gone),
        }
    }

    fn idle(&self) -> std::sync::MutexGuard<'_, Option<Jobs<Q, A>>> {
        self.idle.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn spawn(&self) -> Result<Jobs<Q, A>, Miss> {
        let counted = self
            .alive
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |alive| {
                (alive < self.limit).then_some(alive + 1)
            });
        if counted.is_err() {
            return Err(Miss::Late);
        }
        let place = Place(Arc::clone(&self.alive));
        let start = Arc::clone(&self.start);
        let (jobs, queue): (_, Receiver<(Q, Sender<A>)>) = channel();
        thread::Builder::new()
            .name("context-reader".into())
            .spawn(move || {
                let _place = place;
                let mut serve = start();
                for (job, reply) in queue {
                    // The caller may have given up already.
                    let _ = reply.send(serve(job));
                }
            })
            .map_err(|_| Miss::Gone)?;
        Ok(jobs)
    }
}

/// Gives the thread's place back however the thread ends.
struct Place(Arc<AtomicUsize>);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    const LONG: Duration = Duration::from_secs(5);
    const SHORT: Duration = Duration::from_millis(30);

    /// A job of `true` hangs until the gate opens.
    fn gated(limit: usize) -> (Pool<bool, u32>, Arc<Mutex<()>>, Arc<AtomicUsize>) {
        let gate = Arc::new(Mutex::new(()));
        let started = Arc::new(AtomicUsize::new(0));
        let (held, count) = (Arc::clone(&gate), Arc::clone(&started));
        let pool = Pool::new(limit, move || {
            let number = count.fetch_add(1, Ordering::SeqCst) as u32;
            let gate = Arc::clone(&held);
            Box::new(move |hang| {
                if hang {
                    drop(gate.lock());
                }
                number
            })
        });
        (pool, gate, started)
    }

    #[test]
    fn one_thread_serves_call_after_call() {
        let (pool, _gate, started) = gated(3);
        assert_eq!(pool.run(false, LONG), Ok(0));
        assert_eq!(pool.run(false, LONG), Ok(0));
        assert_eq!(started.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_hung_call_returns_in_time_and_the_next_one_gets_a_new_thread() {
        let (pool, gate, _started) = gated(3);
        let closed = gate.lock().unwrap();
        let begun = Instant::now();
        assert_eq!(pool.run(true, SHORT), Err(Miss::Late));
        assert!(begun.elapsed() < LONG);
        // Only a new thread can answer. Which number it drew depends on who ran first.
        assert!(pool.run(false, LONG).is_ok());
        drop(closed);
    }

    #[test]
    fn stuck_threads_are_bounded_and_their_places_come_back() {
        let (pool, gate, _started) = gated(2);
        let closed = gate.lock().unwrap();
        for _ in 0..5 {
            assert_eq!(pool.run(true, SHORT), Err(Miss::Late));
        }
        assert_eq!(pool.run(false, SHORT), Err(Miss::Late));
        // A thread counts from the moment it is asked for, whether or not it has run yet.
        assert_eq!(pool.alive.load(Ordering::SeqCst), 2);

        drop(closed);
        let until = Instant::now() + LONG;
        while pool.run(false, LONG).is_err() {
            assert!(Instant::now() < until);
            thread::sleep(SHORT);
        }
    }

    #[test]
    fn a_thread_that_dies_is_replaced() {
        let pool: Pool<bool, ()> = Pool::new(1, || Box::new(|die| assert!(!die)));
        assert_eq!(pool.run(true, LONG), Err(Miss::Gone));
        let until = Instant::now() + LONG;
        while pool.run(false, LONG).is_err() {
            assert!(Instant::now() < until);
            thread::sleep(SHORT);
        }
    }
}
