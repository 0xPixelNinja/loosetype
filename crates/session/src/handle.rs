//! The running session, as the rest of the app sees it.

use std::thread;
use std::time::Duration;

use loosetype_contracts::*;

use crate::core::Core;
use crate::message::{Command, Msg};
use crate::runtime::Threads;
use crate::{Devices, Services};

/// Dropping the session returns within this, also when the microphone, the disk or a paste
/// hangs.
const QUIT_LIMIT: Duration = Duration::from_secs(4);

/// Well inside `limits::MAX_RELEASE_DELAY_MS`.
const TICK: Duration = Duration::from_millis(50);

/// Dropping it ends the session: a recording under way is put on disk and nothing more is typed.
pub struct Session {
    inbox: Sender<Msg>,
    /// Disconnects when the session's thread has put everything away.
    ended: Receiver<()>,
}

impl Session {
    /// Marks the recordings the last run left unfinished and starts listening for keys. Reads the
    /// store, so call it off the window thread. `events` gets `Bar`, `Level` and `HistoryChanged`.
    pub fn start(devices: Devices, services: Services, events: Sender<AppEvent>) -> Result<Self> {
        let (inbox, messages) = unbounded();
        let (keys, presses) = unbounded();
        let runtime = Box::new(Threads::new(inbox.clone()));
        let core = Core::new(devices, services, runtime, inbox.clone(), events, keys)?;
        let forward = inbox.clone();
        thread::spawn(move || {
            for event in presses {
                if forward.send(Msg::Key(event)).is_err() {
                    return;
                }
            }
        });
        let (running, ended) = bounded(0);
        thread::spawn(move || {
            let _running = running;
            run(core, &messages);
        });
        Ok(Self { inbox, ended })
    }

    /// `press_to_stop` is false while the pointer holds the bar. `Busy` while one records, or
    /// when `limits::MAX_WAITING` wait.
    pub fn start_dictation(&self, press_to_stop: bool) -> Result<()> {
        self.command(Command::Start { press_to_stop })
    }

    /// Turns holding, by key or pointer, into press-again-to-stop.
    pub fn keep_listening(&self) -> Result<()> {
        self.command(Command::KeepListening)
    }

    pub fn stop_dictation(&self) -> Result<()> {
        self.command(Command::Stop)
    }

    pub fn cancel_dictation(&self) -> Result<()> {
        self.command(Command::Cancel)
    }

    /// Transcribes a saved recording again, in `language` if given, and copies the result.
    /// `Busy` when `limits::MAX_WAITING` wait.
    pub fn retry_dictation(&self, id: DictationId, language: Option<LanguageTag>) -> Result<()> {
        self.command(Command::Retry { id, language })
    }

    /// Brings a cancelled recording back and processes it like a retry.
    pub fn undo_cancel(&self, id: DictationId) -> Result<()> {
        self.command(Command::UndoCancel(id))
    }

    /// Call it before history deletes the dictation `only`, or all of them, so that none of it
    /// is delivered after that.
    pub fn forget_dictation(&self, only: Option<DictationId>) -> Result<()> {
        self.command(Command::Forget(only))
    }

    pub fn bar_state(&self) -> Result<BarState> {
        let (reply, answer) = bounded(1);
        self.send(Msg::BarState(reply))?;
        answer.recv().map_err(|_| ErrorCode::Internal.into())
    }

    /// Whether a dictation is recorded or processed, which the bar alone does not tell.
    pub fn is_busy(&self) -> Result<bool> {
        let (reply, answer) = bounded(1);
        self.send(Msg::Busy(reply))?;
        answer.recv().map_err(|_| ErrorCode::Internal.into())
    }

    /// Call it after every saved change. A recording that has not ended takes the new language.
    pub fn settings_changed(&self, settings: Settings) -> Result<()> {
        self.send(Msg::Settings(settings))
    }

    /// The user chose the dictation language by hand: the dictation under way, or else the next
    /// one, is in it whatever it sounds like. Call it before `settings_changed`.
    pub fn language_chosen(&self) -> Result<()> {
        self.send(Msg::LanguageChosen)
    }

    fn command(&self, command: Command) -> Result<()> {
        let (reply, answer) = bounded(1);
        self.send(Msg::Command(command, reply))?;
        answer.recv().map_err(|_| Error::new(ErrorCode::Internal))?
    }

    fn send(&self, message: Msg) -> Result<()> {
        self.inbox
            .send(message)
            .map_err(|_| ErrorCode::Internal.into())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.inbox.send(Msg::Shutdown);
        // Returns at once when the thread is done, as nothing is ever sent.
        let _ = self.ended.recv_timeout(QUIT_LIMIT);
    }
}

fn run(mut core: Core, messages: &Receiver<Msg>) {
    loop {
        let message = if core.needs_ticks() {
            messages.recv_timeout(TICK).ok()
        } else {
            let Ok(message) = messages.recv() else { return };
            Some(message)
        };
        match message {
            Some(Msg::Shutdown) => return core.quit(messages),
            Some(message) => core.handle(message),
            None => {}
        }
        core.tick();
    }
}
