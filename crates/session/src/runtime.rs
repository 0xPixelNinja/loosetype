use std::panic::{self, AssertUnwindSafe};
use std::thread::{self, JoinHandle};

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

/// A thread that runs its jobs in order. Dropping it waits for the last one.
struct Lane(Option<(Sender<Job>, JoinHandle<()>)>);

impl Lane {
    fn new() -> Self {
        let (jobs, queue) = unbounded::<Job>();
        let thread = thread::spawn(move || {
            for job in queue {
                // The job reports its own panic; the next one must still run.
                let _ = panic::catch_unwind(AssertUnwindSafe(job));
            }
        });
        Self(Some((jobs, thread)))
    }

    fn run(&self, job: Job) {
        if let Some((jobs, _)) = &self.0 {
            let _ = jobs.send(job);
        }
    }
}

impl Drop for Lane {
    fn drop(&mut self) {
        if let Some((jobs, thread)) = self.0.take() {
            drop(jobs);
            let _ = thread.join();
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
            microphone: Lane::new(),
            disk: Lane::new(),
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
