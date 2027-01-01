use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use loosetype_contracts::{
    Clock, Consent, CrashReport, Error, ErrorCode, Reporter, Result, SentReport,
};
use sentry::types::Dsn;

use crate::event::{envelope, sanitized};
use crate::queue::{Queue, remove};
use crate::send::{Outcome, client, post};

struct State {
    queue: Queue,
    clock: Arc<dyn Clock>,
    consent: AtomicU8,
}

impl State {
    fn consent(&self) -> Consent {
        match self.consent.load(Ordering::SeqCst) {
            1 => Consent::Yes,
            2 => Consent::No,
            _ => Consent::NotAsked,
        }
    }

    fn set_consent(&self, consent: Consent) {
        let value = match consent {
            Consent::NotAsked => 0,
            Consent::Yes => 1,
            Consent::No => 2,
        };
        self.consent.store(value, Ordering::SeqCst);
    }

    /// Sends what waits, oldest first, and stops at the first sign of trouble.
    fn send_waiting(&self, dsn: &Dsn) {
        let Ok(waiting) = self.queue.waiting() else {
            return;
        };
        let mut connection = None;
        for path in waiting {
            if self.consent() != Consent::Yes {
                return;
            }
            let Some(report) = self.queue.read(&path).map(sanitized) else {
                continue;
            };
            let Some(bytes) = envelope(&report) else {
                return;
            };
            let Some(client) = connection.take().or_else(client) else {
                return;
            };
            let done = match post(&client, dsn, bytes) {
                Outcome::Accepted => {
                    let sent_at = self.clock.now_ms();
                    self.queue.mark_sent(&path, &SentReport { sent_at, report })
                }
                Outcome::Refused => remove(&path),
                Outcome::Failed => return,
            };
            if done.is_err() {
                return;
            }
            connection = Some(client);
        }
    }
}

/// Keeps reports in a folder and sends them from its own thread, so no caller ever waits for
/// the network and the app can quit at any time. What was not sent goes out next time.
pub struct CrashReporter {
    state: Arc<State>,
    wake: Option<Sender<()>>,
}

impl CrashReporter {
    /// Without an address nothing is ever sent. Consent starts as not asked.
    pub fn new(folder: &Path, address: Option<&str>, clock: Arc<dyn Clock>) -> Result<Self> {
        let dsn = address
            .map(str::parse::<Dsn>)
            .transpose()
            .map_err(|_| Error::new(ErrorCode::InvalidInput))?;
        let state = Arc::new(State {
            queue: Queue::open(folder)?,
            clock,
            consent: AtomicU8::new(0),
        });
        let wake = match dsn {
            Some(dsn) => {
                let (wake, woken) = mpsc::channel();
                let state = Arc::clone(&state);
                thread::Builder::new()
                    .name("crash-reports".to_owned())
                    .spawn(move || run(&state, &dsn, &woken))
                    .map_err(|e| Error::with_detail(ErrorCode::Internal, e))?;
                Some(wake)
            }
            None => None,
        };
        Ok(Self { state, wake })
    }

    /// Writes the report and sends nothing now.
    pub(crate) fn keep(&self, report: CrashReport) -> Result<()> {
        if self.state.consent() == Consent::No {
            return Ok(());
        }
        let path = self.state.queue.push(&sanitized(report))?;
        // The user can say no while the file is being written.
        if self.state.consent() == Consent::No {
            remove(&path)?;
        }
        Ok(())
    }

    fn wake(&self) {
        if let Some(wake) = &self.wake {
            // It fails only if the thread is gone, and then the report waits on disk.
            let _ = wake.send(());
        }
    }
}

fn run(state: &State, dsn: &Dsn, woken: &Receiver<()>) {
    for () in woken {
        // A failure in a library must not end reporting for the rest of the run.
        let _ = catch_unwind(AssertUnwindSafe(|| state.send_waiting(dsn)));
    }
}

impl Reporter for CrashReporter {
    fn set_consent(&self, consent: Consent) -> Result<()> {
        self.state.set_consent(consent);
        match consent {
            Consent::NotAsked => Ok(()),
            Consent::Yes => {
                self.wake();
                Ok(())
            }
            Consent::No => self.state.queue.clear_waiting(),
        }
    }

    fn record(&self, report: CrashReport) -> Result<()> {
        self.keep(report)?;
        if self.state.consent() == Consent::Yes {
            self.wake();
        }
        Ok(())
    }

    fn sent(&self) -> Result<Vec<SentReport>> {
        self.state.queue.sent()
    }
}
