use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Settles the races between a cancel and the jobs of one dictation: whichever comes first wins.
#[derive(Default)]
pub(crate) struct Gate {
    state: Mutex<State>,
    /// Set when the app quits: nothing more is delivered, and what is on disk stays.
    shut: AtomicBool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum State {
    #[default]
    Open,
    /// The recording is on disk.
    Saved,
    Cancelled,
    Committed,
}

impl Gate {
    /// `None` when the text is already being delivered. Otherwise whether the recording was
    /// already on disk, so that it is the caller who has to delete it.
    pub fn cancel(&self) -> Option<bool> {
        let mut state = self.state();
        if *state == State::Committed {
            return None;
        }
        let saved = *state == State::Saved;
        *state = State::Cancelled;
        Some(saved)
    }

    /// Notes that the recording is on disk. False when it was cancelled before that.
    pub fn save(&self) -> bool {
        self.advance(State::Saved)
    }

    /// False when the dictation was cancelled or the app is quitting, and then nothing may be
    /// typed or copied.
    pub fn commit(&self) -> bool {
        let mut state = self.state();
        if self.shut.load(Ordering::SeqCst) || *state == State::Cancelled {
            return false;
        }
        *state = State::Committed;
        true
    }

    /// True when the text is already being delivered.
    pub fn shut(&self) -> bool {
        // Under the lock, so that a commit is either seen here or refused.
        let state = self.state();
        self.shut.store(true, Ordering::SeqCst);
        *state == State::Committed
    }

    pub fn is_cancelled(&self) -> bool {
        *self.state() == State::Cancelled
    }

    fn advance(&self, next: State) -> bool {
        let mut state = self.state();
        if *state == State::Cancelled {
            return false;
        }
        *state = next;
        true
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
