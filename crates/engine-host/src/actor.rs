//! The one thread that owns the engine. Everything that happens to it arrives as an `Event`.

use std::collections::VecDeque;
use std::process::Command;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

use loosetype_contracts::protocol::*;
use loosetype_contracts::*;
use tracing::warn;

use crate::Deadlines;
use crate::worker::Worker;

pub(crate) type Program = Box<dyn Fn(&EngineId) -> Option<Command> + Send>;

pub(crate) enum Event {
    Prepare(Box<InstalledPack>),
    Transcribe(Box<Job>),
    Cancel,
    /// The caller of the waiting detection has gone on without it.
    GiveUp,
    Unload(SyncSender<()>),
    Stop,
    Worker(u64, Result<WorkerMessage>),
}

/// A `transcribe` or `identify` call that waits for its answer.
pub(crate) struct Job {
    pub pack: InstalledPack,
    /// Only those the pack supports, most used first.
    pub languages: Vec<LanguageTag>,
    pub phrases: Vec<Private<String>>,
    pub audio: Private<Vec<u8>>,
    pub audio_ms: u32,
    pub failures: u32,
    pub reply: Reply,
}

pub(crate) enum Reply {
    Text(SyncSender<Result<Transcript>>),
    Guess(SyncSender<Result<Option<Guess>>>),
}

impl Job {
    /// A caller that gave up is no longer listening, which is fine.
    fn fail(self, code: ErrorCode) {
        match self.reply {
            Reply::Text(reply) => drop(reply.send(Err(code.into()))),
            Reply::Guess(reply) => drop(reply.send(Err(code.into()))),
        }
    }
}

struct Engine {
    worker: Worker,
    pack: InstalledPack,
    generation: u64,
    stage: Stage,
    /// When the current stage has taken too long.
    deadline: Instant,
    /// Request ids start again with each process.
    last_id: u32,
}

impl Engine {
    fn next_id(&mut self) -> u32 {
        self.last_id += 1;
        self.last_id
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Starting,
    Loading(u32),
    Idle,
    Busy(u32),
    Cancelling(u32),
}

pub(crate) struct Actor {
    program: Program,
    deadlines: Deadlines,
    events: Sender<Event>,
    /// The first one is being worked on.
    jobs: VecDeque<Job>,
    engine: Option<Engine>,
    generation: u64,
}

impl Actor {
    pub fn new(program: Program, deadlines: Deadlines, events: Sender<Event>) -> Self {
        Self {
            program,
            deadlines,
            events,
            jobs: VecDeque::new(),
            engine: None,
            generation: 0,
        }
    }

    pub fn run(mut self, inbox: Receiver<Event>) {
        loop {
            let event = match &self.engine {
                Some(engine) => {
                    let left = engine.deadline.saturating_duration_since(Instant::now());
                    inbox.recv_timeout(left)
                }
                None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match event {
                Ok(Event::Prepare(pack)) => self.prepare(&pack),
                Ok(Event::Transcribe(job)) => self.jobs.push_back(*job),
                Ok(Event::Cancel) => self.cancel(),
                Ok(Event::GiveUp) => self.give_up(),
                Ok(Event::Unload(done)) => {
                    self.unload();
                    let _ = done.send(());
                }
                Ok(Event::Worker(generation, message)) => {
                    if self.engine.as_ref().map(|e| e.generation) == Some(generation) {
                        match message {
                            Ok(message) => self.receive(message),
                            Err(error) => self.fail(error.code),
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => self.expire(),
                Ok(Event::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            }
            self.advance();
        }
        self.unload();
    }

    /// Gives the first waiting job to the engine, starting the right one if needed.
    fn advance(&mut self) {
        while let Some(job) = self.jobs.front() {
            match &self.engine {
                Some(engine) if same_pack(&engine.pack, &job.pack) => {
                    if engine.stage == Stage::Idle {
                        self.transcribe();
                    }
                    return;
                }
                _ => {
                    let pack = job.pack.clone();
                    self.start(pack);
                }
            }
        }
    }

    fn prepare(&mut self, pack: &InstalledPack) {
        if !self.jobs.is_empty() {
            return;
        }
        match &mut self.engine {
            Some(engine) if same_pack(&engine.pack, pack) => {
                if engine.stage == Stage::Idle {
                    engine.deadline = Instant::now() + self.deadlines.idle_unload;
                }
            }
            _ => self.start(pack.clone()),
        }
    }

    fn start(&mut self, pack: InstalledPack) {
        // The old engine frees its memory before the new one takes some.
        self.engine = None;
        self.generation += 1;
        let spawned = (self.program)(&pack.pack.engine)
            .ok_or(ErrorCode::EngineMissing.into())
            .and_then(|command| Worker::spawn(command, self.events.clone(), self.generation))
            .and_then(|worker| {
                let hello = HostMessage::Hello {
                    protocol: PROTOCOL_VERSION,
                };
                worker.send(&hello, &[])?;
                Ok(worker)
            });
        match spawned {
            Ok(worker) => {
                self.engine = Some(Engine {
                    worker,
                    pack,
                    generation: self.generation,
                    stage: Stage::Starting,
                    deadline: Instant::now() + self.deadlines.start,
                    last_id: 0,
                });
            }
            Err(error) => self.fail(error.code),
        }
    }

    fn receive(&mut self, message: WorkerMessage) {
        let Some(engine) = &self.engine else {
            return;
        };
        match (engine.stage, message) {
            (
                Stage::Starting,
                WorkerMessage::Ready {
                    protocol,
                    engine_version,
                    ..
                },
            ) => {
                if protocol != PROTOCOL_VERSION {
                    self.fail(ErrorCode::EngineProtocol);
                } else if version(&engine_version) < version(&engine.pack.pack.min_engine_version) {
                    self.fail(ErrorCode::PackTooNew);
                } else {
                    self.load();
                }
            }
            (Stage::Loading(id), WorkerMessage::Loaded { id: done, .. }) if id == done => {
                self.rest();
            }
            (
                Stage::Busy(id),
                WorkerMessage::Result {
                    id: done,
                    text,
                    language,
                    took_ms,
                },
            ) if id == done => match self.jobs.pop_front().map(|job| job.reply) {
                Some(Reply::Text(reply)) => {
                    let transcript = Transcript {
                        text,
                        language,
                        took_ms,
                    };
                    drop(reply.send(Ok(transcript)));
                    self.rest();
                }
                _ => self.fail(ErrorCode::EngineProtocol),
            },
            (
                Stage::Busy(id),
                WorkerMessage::Detected {
                    id: done, guess, ..
                },
            ) if id == done => match self.jobs.pop_front().map(|job| job.reply) {
                Some(Reply::Guess(reply)) => {
                    drop(reply.send(Ok(guess)));
                    self.rest();
                }
                _ => self.fail(ErrorCode::EngineProtocol),
            },
            // The answer to a cancelled request, which may have been done already.
            (
                Stage::Cancelling(id),
                WorkerMessage::Result { id: done, .. }
                | WorkerMessage::Error { id: Some(done), .. },
            ) if id == done => self.rest(),
            (
                Stage::Busy(id),
                WorkerMessage::Error {
                    id: Some(done),
                    code,
                },
            ) if id == done && !worth_a_restart(code) && code != ErrorCode::Cancelled => {
                // The engine is fine, the request is not.
                if let Some(job) = self.jobs.pop_front() {
                    job.fail(code);
                }
                self.rest();
            }
            (_, WorkerMessage::Error { code, .. }) if code != ErrorCode::Cancelled => {
                self.fail(code);
            }
            _ => self.fail(ErrorCode::EngineProtocol),
        }
    }

    fn load(&mut self) {
        let Some(engine) = &mut self.engine else {
            return;
        };
        let id = engine.next_id();
        let threads = thread::available_parallelism().map_or(1, |n| n.get().min(4));
        let load = HostMessage::Load {
            id,
            pack: engine.pack.pack.id.clone(),
            files: engine.pack.files.clone(),
            threads: threads as u16,
        };
        engine.stage = Stage::Loading(id);
        engine.deadline = Instant::now() + self.deadlines.load;
        if let Err(error) = engine.worker.send(&load, &[]) {
            self.fail(error.code);
        }
    }

    fn transcribe(&mut self) {
        let (Some(engine), Some(job)) = (&mut self.engine, self.jobs.front()) else {
            return;
        };
        let id = engine.next_id();
        let mut phrases = job.phrases.clone();
        let sent = loop {
            let languages = job.languages.clone();
            let message = match job.reply {
                Reply::Text(_) => HostMessage::Transcribe {
                    id,
                    languages,
                    phrases: phrases.clone(),
                },
                Reply::Guess(_) => HostMessage::Detect { id, languages },
            };
            match engine.worker.send(&message, job.audio.expose()) {
                // Too many names for one header: the later ones matter least.
                Err(_) if !phrases.is_empty() => phrases.truncate(phrases.len() / 2),
                sent => break sent,
            }
        };
        let allowed = (self.deadlines.transcribe_ms)(job.audio_ms);
        engine.stage = Stage::Busy(id);
        engine.deadline = Instant::now() + Duration::from_millis(allowed.into());
        if let Err(error) = sent {
            self.fail(error.code);
        }
    }

    fn rest(&mut self) {
        if let Some(engine) = &mut self.engine {
            engine.stage = Stage::Idle;
            engine.deadline = Instant::now() + self.deadlines.idle_unload;
        }
    }

    fn expire(&mut self) {
        let Some(engine) = &self.engine else {
            return;
        };
        if Instant::now() < engine.deadline {
            return;
        }
        match engine.stage {
            Stage::Idle | Stage::Cancelling(_) => self.engine = None,
            _ => self.fail(ErrorCode::EngineTimeout),
        }
    }

    /// Ends the engine. The first job gets a new one once, then the error.
    fn fail(&mut self, code: ErrorCode) {
        let stage = self.engine.take().map(|engine| engine.stage);
        // Nobody waits for a cancelled request or for an engine at rest.
        if matches!(stage, Some(Stage::Cancelling(_) | Stage::Idle)) {
            return;
        }
        let code = match (stage, code) {
            (Some(Stage::Starting), ErrorCode::EngineCrashed) => ErrorCode::EngineStartFailed,
            (_, ErrorCode::Cancelled) => ErrorCode::EngineProtocol,
            _ => code,
        };
        warn!(%code, "speech engine failed");
        if let Some(job) = self.jobs.front_mut() {
            job.failures += 1;
            if (job.failures > limits::ENGINE_RETRIES || !worth_a_restart(code))
                && let Some(job) = self.jobs.pop_front()
            {
                job.fail(code);
            }
        }
    }

    /// A process stuck on a request is ended. One that is still loading goes on to its own
    /// deadline, for the next dictation.
    fn give_up(&mut self) {
        self.jobs.clear();
        if matches!(&self.engine, Some(engine) if matches!(engine.stage, Stage::Busy(_))) {
            self.engine = None;
        }
    }

    fn cancel(&mut self) {
        for job in self.jobs.drain(..) {
            job.fail(ErrorCode::Cancelled);
        }
        // A load goes on: the next dictation needs it.
        if let Some(engine) = &mut self.engine
            && let Stage::Busy(id) = engine.stage
        {
            engine.stage = Stage::Cancelling(id);
            engine.deadline = Instant::now() + self.deadlines.cancel;
            if engine
                .worker
                .send(&HostMessage::Cancel { id }, &[])
                .is_err()
            {
                self.engine = None;
            }
        }
    }

    fn unload(&mut self) {
        for job in self.jobs.drain(..) {
            job.fail(ErrorCode::Cancelled);
        }
        self.engine = None;
    }
}

fn same_pack(loaded: &InstalledPack, wanted: &InstalledPack) -> bool {
    loaded.pack == wanted.pack && loaded.files == wanted.files
}

/// Whether a new process might do better than this one did.
fn worth_a_restart(code: ErrorCode) -> bool {
    matches!(
        code,
        ErrorCode::EngineStartFailed
            | ErrorCode::EngineCrashed
            | ErrorCode::EngineTimeout
            | ErrorCode::EngineProtocol
            | ErrorCode::Internal
    )
}

fn version(text: &str) -> [u32; 3] {
    let mut parts = text.split('.').map(|part| part.parse().unwrap_or(0));
    [(); 3].map(|()| parts.next().unwrap_or(0))
}
