//! The public source. All work happens on the threads of `worker` and `hook`.

mod hook;
mod system;
mod worker;

use std::sync::Arc;
use std::thread::JoinHandle;

use loosetype_contracts::{
    BindOutcome, Binding, BindingId, Clock, Error, ErrorCode, HotkeyEvent, HotkeySource, Result,
    Sender, bounded, unbounded,
};

use worker::Message;

pub struct WindowsHotkeys {
    messages: Sender<Message>,
    worker: Option<JoinHandle<()>>,
}

impl WindowsHotkeys {
    /// Installs the keyboard hook. Nothing is reported until `bind` and `listen`.
    pub fn new(clock: Arc<dyn Clock>) -> Result<Self> {
        let (messages, inbox) = unbounded();
        let (ready, started) = bounded(1);
        let sender = messages.clone();
        let worker = std::thread::Builder::new()
            .name("hotkeys".into())
            .spawn(move || worker::run(sender, inbox, clock, ready))
            .map_err(|e| Error::with_detail(ErrorCode::Internal, e))?;
        started.recv().map_err(|_| ErrorCode::Internal)??;
        Ok(Self {
            messages,
            worker: Some(worker),
        })
    }

    fn send(&self, message: Message) -> Result<()> {
        self.messages
            .send(message)
            .map_err(|_| ErrorCode::Internal.into())
    }
}

impl HotkeySource for WindowsHotkeys {
    fn listen(&mut self, events: Sender<HotkeyEvent>) -> Result<()> {
        self.send(Message::Listen(events))
    }

    fn bind(&mut self, bindings: &[Binding]) -> Result<Vec<BindOutcome>> {
        let (reply, answer) = bounded(1);
        self.send(Message::Bind(bindings.to_vec(), reply))?;
        answer.recv().map_err(|_| ErrorCode::Internal)?
    }

    fn poll_down(&self, id: BindingId) -> Option<bool> {
        let (reply, answer) = bounded(1);
        self.send(Message::PollDown(id, reply)).ok()?;
        answer.recv().ok()?
    }
}

impl Drop for WindowsHotkeys {
    fn drop(&mut self) {
        let _ = self.send(Message::Quit);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
