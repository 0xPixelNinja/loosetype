use std::thread;

use loosetype_contracts::*;

use crate::message::{Msg, Step};

/// A part that panics must not leave a dictation working for ever.
pub(crate) struct Guard {
    run: u64,
    inbox: Sender<Msg>,
    /// Whether the session waits to hear that this job is over.
    done: bool,
}

impl Guard {
    pub fn new(run: u64, inbox: &Sender<Msg>, done: bool) -> Self {
        Self {
            run,
            inbox: inbox.clone(),
            done,
        }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        let run = self.run;
        if thread::panicking() {
            let step = Step::Failed {
                id: None,
                code: ErrorCode::Internal,
            };
            let _ = self.inbox.send(Msg::Progress { run, step });
        }
        if self.done {
            let _ = self.inbox.send(Msg::Done { run });
        }
    }
}

/// Says that the call cancelling the engine is over, even when it panicked.
pub(crate) struct CancelReturns(pub Sender<Msg>);

impl Drop for CancelReturns {
    fn drop(&mut self) {
        let _ = self.0.send(Msg::EngineCancelled);
    }
}
