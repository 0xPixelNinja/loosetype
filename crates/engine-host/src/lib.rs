//! Starts, watches and restarts speech engines.

mod actor;
mod worker;

use std::process::Command;
use std::sync::mpsc::{Sender, channel, sync_channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use loosetype_contracts::protocol::{MAX_PAYLOAD_BYTES, samples_to_bytes};
use loosetype_contracts::*;

use actor::{Actor, Event, Job};

/// How long the host waits for an engine before it gives up on it.
#[derive(Clone, Copy, Debug)]
pub struct Deadlines {
    /// From spawning to `ready`.
    pub start: Duration,
    pub load: Duration,
    /// Milliseconds allowed for a recording of this many milliseconds.
    pub transcribe_ms: fn(u32) -> u32,
    pub idle_unload: Duration,
    /// For the answer to `cancel`.
    pub cancel: Duration,
}

impl Default for Deadlines {
    fn default() -> Self {
        let ms = |ms: u32| Duration::from_millis(ms.into());
        Self {
            start: ms(limits::ENGINE_START_DEADLINE_MS),
            load: ms(limits::ENGINE_LOAD_DEADLINE_MS),
            transcribe_ms: limits::transcribe_deadline_ms,
            idle_unload: ms(limits::ENGINE_IDLE_UNLOAD_MS),
            cancel: Duration::from_secs(2),
        }
    }
}

/// Runs one engine process at a time. Dropping it ends the process.
pub struct EngineHost {
    events: Sender<Event>,
    thread: Option<JoinHandle<()>>,
}

impl EngineHost {
    /// `program` says how to start an engine, or `None` when this build does not have it.
    pub fn new(
        program: impl Fn(&EngineId) -> Option<Command> + Send + 'static,
        deadlines: Deadlines,
    ) -> Self {
        let (events, inbox) = channel();
        let actor = Actor::new(Box::new(program), deadlines, events.clone());
        // The thread logs to wherever its creator does.
        let log = tracing::dispatcher::get_default(Clone::clone);
        let thread =
            thread::spawn(move || tracing::dispatcher::with_default(&log, || actor.run(inbox)));
        Self {
            events,
            thread: Some(thread),
        }
    }

    fn send(&self, event: Event) -> Result<()> {
        self.events
            .send(event)
            .map_err(|_| ErrorCode::Internal.into())
    }
}

impl Transcriber for EngineHost {
    fn prepare(&self, pack: &InstalledPack) -> Result<()> {
        self.send(Event::Prepare(Box::new(pack.clone())))
    }

    fn transcribe(&self, pack: &InstalledPack, request: &TranscribeRequest) -> Result<Transcript> {
        let languages: Vec<_> = request
            .languages
            .iter()
            .filter(|language| pack.pack.supports(language))
            .cloned()
            .collect();
        if languages.is_empty() {
            return Err(ErrorCode::LanguageMissing.into());
        }
        let samples = request.samples.expose();
        if samples.len() > MAX_PAYLOAD_BYTES as usize / size_of::<f32>() {
            return Err(ErrorCode::InvalidInput.into());
        }
        let (reply, answer) = sync_channel(1);
        self.send(Event::Transcribe(Box::new(Job {
            pack: pack.clone(),
            languages,
            phrases: request.phrases.clone(),
            audio: Private::new(samples_to_bytes(samples)),
            audio_ms: (samples.len() as u64 * 1000 / u64::from(limits::SAMPLE_RATE)) as u32,
            failures: 0,
            reply,
        })))?;
        answer.recv().unwrap_or(Err(ErrorCode::Internal.into()))
    }

    fn cancel(&self) {
        // Fails only when the thread is gone, and then nothing runs.
        let _ = self.send(Event::Cancel);
    }

    fn unload(&self) {
        let (done, wait) = sync_channel(1);
        if self.send(Event::Unload(done)).is_ok() {
            let _ = wait.recv();
        }
    }
}

impl Drop for EngineHost {
    fn drop(&mut self) {
        let _ = self.send(Event::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
