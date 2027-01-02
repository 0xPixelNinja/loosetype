use std::panic::{self, AssertUnwindSafe};
use std::thread;
use std::time::Duration;

use loosetype_contracts::*;

use crate::message::Msg;

pub(crate) type Job = Box<dyn FnOnce() + Send>;

/// Where work that can wait is done.
pub(crate) trait Runtime: Send {
    /// Microphone calls run one at a time, in order.
    fn microphone(&mut self, job: Job);
    /// So do writes of recordings: spool, save, delete.
    fn disk(&mut self, job: Job);
    fn work(&mut self, job: Job);
    fn listen(&mut self, run: u64, events: Receiver<AudioEvent>);
}

/// How long quitting waits for the microphone, whose driver may hang.
const MICROPHONE_CLOSE: Duration = Duration::from_secs(1);

/// A thread that runs its jobs in order. Dropping it waits for the last one, at most `patience`.
struct Lane {
    jobs: Option<Sender<Job>>,
    /// Disconnects when the thread is done.
    ended: Receiver<()>,
    patience: Option<Duration>,
}

impl Lane {
    fn new(patience: Option<Duration>) -> Self {
        let (jobs, queue) = unbounded::<Job>();
        let (running, ended) = bounded::<()>(0);
        thread::spawn(move || {
            let _running = running;
            for job in queue {
                // The job reports its own panic; the next one must still run.
                let _ = panic::catch_unwind(AssertUnwindSafe(job));
            }
        });
        Self {
            jobs: Some(jobs),
            ended,
            patience,
        }
    }

    fn run(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }
}

impl Drop for Lane {
    fn drop(&mut self) {
        self.jobs = None;
        // Either returns at once when the thread is done, as nothing is ever sent.
        match self.patience {
            Some(patience) => drop(self.ended.recv_timeout(patience)),
            None => drop(self.ended.recv()),
        }
    }
}

pub(crate) struct Threads {
    inbox: Sender<Msg>,
    microphone: Lane,
    disk: Lane,
}

impl Threads {
    pub fn new(inbox: Sender<Msg>) -> Self {
        Self {
            inbox,
            microphone: Lane::new(Some(MICROPHONE_CLOSE)),
            disk: Lane::new(None),
        }
    }
}

impl Runtime for Threads {
    fn microphone(&mut self, job: Job) {
        self.microphone.run(job);
    }

    fn disk(&mut self, job: Job) {
        self.disk.run(job);
    }

    fn work(&mut self, job: Job) {
        thread::spawn(job);
    }

    fn listen(&mut self, run: u64, events: Receiver<AudioEvent>) {
        let inbox = self.inbox.clone();
        thread::spawn(move || {
            for event in events {
                let last = matches!(event, AudioEvent::Ended { .. } | AudioEvent::Failed { .. });
                if inbox.send(Msg::Audio { run, event }).is_err() || last {
                    return;
                }
            }
            let _ = inbox.send(Msg::AudioClosed { run });
        });
    }
}
