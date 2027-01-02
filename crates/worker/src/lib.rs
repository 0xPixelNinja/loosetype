//! The worker side of `contracts::protocol`, for any engine.
//!
//! The calling thread only reads, so `cancel`, `shutdown` and a closed stdin are seen during a
//! request. A second thread runs the engine. A request is answered by whoever takes its id out
//! of `pending` first: the reader with `cancelled`, or the engine thread with its outcome.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Instant;

use loosetype_contracts::protocol::{
    Frame, HostMessage, PROTOCOL_VERSION, WorkerMessage, bytes_to_samples, read_frame, write_frame,
};
use loosetype_contracts::{EngineFile, EngineId, ErrorCode, Guess, LanguageTag, Private, Result};

pub trait Engine: Send + 'static {
    fn load(&mut self, files: &[EngineFile], threads: u16) -> Result<()>;

    /// `cancelled` turns true once nobody waits for the text any more.
    fn transcribe(
        &mut self,
        samples: &[f32],
        languages: &[LanguageTag],
        phrases: &[Private<String>],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(Private<String>, LanguageTag)>;

    /// Which of `languages` is spoken, for an engine that can tell.
    fn detect(&mut self, _samples: &[f32], _languages: &[LanguageTag]) -> Result<Option<Guess>> {
        Err(ErrorCode::EngineProtocol.into())
    }
}

pub struct Identity {
    pub engine: EngineId,
    pub version: &'static str,
}

struct Outbox<W> {
    out: W,
    /// Requests that still owe an answer.
    pending: HashSet<u32>,
}

impl<W: Write> Outbox<W> {
    fn send(&mut self, message: &WorkerMessage) -> Result<()> {
        write_frame(&mut self.out, message, &[])
    }

    fn answer(&mut self, id: u32, message: &WorkerMessage) -> Result<()> {
        if self.pending.remove(&id) {
            self.send(message)
        } else {
            Ok(())
        }
    }
}

type Shared<W> = Arc<Mutex<Outbox<W>>>;

fn lock<W>(outbox: &Shared<W>) -> MutexGuard<'_, Outbox<W>> {
    outbox.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Returns when the input ends or the host says `shutdown`, without waiting for the engine.
pub fn serve<W: Write + Send + 'static>(
    identity: Identity,
    engine: impl Engine,
    mut input: impl Read,
    out: W,
) -> Result<()> {
    let outbox = Arc::new(Mutex::new(Outbox {
        out,
        pending: HashSet::new(),
    }));
    let (requests, queue) = channel();
    let shared = Arc::clone(&outbox);
    thread::spawn(move || run(engine, &queue, &shared));

    loop {
        let frame = match read_frame::<HostMessage>(&mut input) {
            Ok(Some(frame)) => frame,
            Ok(None) => return Ok(()),
            Err(error) => {
                lock(&outbox).send(&WorkerMessage::Error {
                    id: None,
                    code: error.code,
                })?;
                return Err(error);
            }
        };
        match frame.message {
            HostMessage::Hello { protocol } => {
                lock(&outbox).send(&if protocol == PROTOCOL_VERSION {
                    WorkerMessage::Ready {
                        protocol: PROTOCOL_VERSION,
                        engine: identity.engine.clone(),
                        engine_version: identity.version.to_owned(),
                    }
                } else {
                    WorkerMessage::Error {
                        id: None,
                        code: ErrorCode::EngineProtocol,
                    }
                })?;
            }
            HostMessage::Load { id, .. }
            | HostMessage::Transcribe { id, .. }
            | HostMessage::Detect { id, .. } => {
                lock(&outbox).pending.insert(id);
                if requests.send(frame).is_err() {
                    return Err(ErrorCode::EngineCrashed.into());
                }
            }
            HostMessage::Cancel { id } => lock(&outbox).answer(
                id,
                &WorkerMessage::Error {
                    id: Some(id),
                    code: ErrorCode::Cancelled,
                },
            )?,
            HostMessage::Shutdown => return Ok(()),
        }
    }
}

fn run<W: Write>(
    mut engine: impl Engine,
    queue: &Receiver<Frame<HostMessage>>,
    outbox: &Shared<W>,
) {
    for frame in queue {
        let (HostMessage::Load { id, .. }
        | HostMessage::Transcribe { id, .. }
        | HostMessage::Detect { id, .. }) = frame.message
        else {
            continue;
        };
        let cancelled = || !lock(outbox).pending.contains(&id);
        if cancelled() {
            continue;
        }
        let started = Instant::now();
        let took_ms = || u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
        let outcome = match frame.message {
            HostMessage::Load { files, threads, .. } => {
                engine
                    .load(&files, threads)
                    .map(|()| WorkerMessage::Loaded {
                        id,
                        took_ms: took_ms(),
                    })
            }
            HostMessage::Transcribe {
                languages, phrases, ..
            } => bytes_to_samples(frame.payload.expose())
                .and_then(|samples| engine.transcribe(&samples, &languages, &phrases, &cancelled))
                .map(|(text, language)| WorkerMessage::Result {
                    id,
                    text,
                    language,
                    took_ms: took_ms(),
                }),
            HostMessage::Detect { languages, .. } => bytes_to_samples(frame.payload.expose())
                .and_then(|samples| engine.detect(&samples, &languages))
                .map(|guess| WorkerMessage::Detected {
                    id,
                    guess,
                    took_ms: took_ms(),
                }),
            _ => continue,
        };
        let message = outcome.unwrap_or_else(|error| WorkerMessage::Error {
            id: Some(id),
            code: error.code,
        });
        if lock(outbox).answer(id, &message).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{PipeReader, PipeWriter, pipe};
    use std::sync::mpsc::Sender;
    use std::thread::JoinHandle;

    use loosetype_contracts::protocol::samples_to_bytes;
    use loosetype_testkit::MARKER;

    use super::*;

    /// Says when it starts a transcription, then waits to be let go.
    struct Gated {
        started: Sender<()>,
        release: Receiver<()>,
    }

    impl Engine for Gated {
        fn load(&mut self, _: &[EngineFile], _: u16) -> Result<()> {
            Err(ErrorCode::PackDamaged.into())
        }

        fn transcribe(
            &mut self,
            samples: &[f32],
            languages: &[LanguageTag],
            _: &[Private<String>],
            _: &dyn Fn() -> bool,
        ) -> Result<(Private<String>, LanguageTag)> {
            self.started.send(()).unwrap();
            self.release.recv().unwrap();
            let text = format!("{MARKER} {}", samples.len());
            Ok((Private::new(text), languages[0].clone()))
        }
    }

    struct Host {
        to: PipeWriter,
        from: PipeReader,
        started: Receiver<()>,
        release: Sender<()>,
        worker: JoinHandle<Result<()>>,
    }

    impl Host {
        fn start() -> Self {
            let (input, to) = pipe().unwrap();
            let (from, out) = pipe().unwrap();
            let (started_sender, started) = channel();
            let (release, release_receiver) = channel();
            let engine = Gated {
                started: started_sender,
                release: release_receiver,
            };
            let identity = Identity {
                engine: "gated".into(),
                version: "1",
            };
            let worker = thread::spawn(move || serve(identity, engine, input, out));
            Self {
                to,
                from,
                started,
                release,
                worker,
            }
        }

        fn send(&mut self, message: &HostMessage, payload: &[u8]) {
            write_frame(&mut self.to, message, payload).unwrap();
        }

        fn transcribe(&mut self, id: u32) {
            let message = HostMessage::Transcribe {
                id,
                languages: vec![LanguageTag::parse("en").unwrap()],
                phrases: vec![],
            };
            self.send(&message, &samples_to_bytes(&[0.0; 3]));
        }

        fn receive(&mut self) -> WorkerMessage {
            read_frame(&mut self.from).unwrap().unwrap().message
        }
    }

    fn failed(id: Option<u32>, code: ErrorCode) -> WorkerMessage {
        WorkerMessage::Error { id, code }
    }

    fn answered(id: u32, message: &WorkerMessage) -> bool {
        matches!(message, WorkerMessage::Result { id: got, text, .. }
            if *got == id && text.expose().ends_with(" 3"))
    }

    #[test]
    fn an_engine_that_cannot_detect_says_so() {
        let mut host = Host::start();
        let message = HostMessage::Detect {
            id: 1,
            languages: vec![],
        };
        host.send(&message, &samples_to_bytes(&[0.0]));
        assert_eq!(host.receive(), failed(Some(1), ErrorCode::EngineProtocol));
    }

    #[test]
    fn says_ready_only_to_its_own_protocol() {
        let mut host = Host::start();
        let protocol = PROTOCOL_VERSION + 1;
        host.send(&HostMessage::Hello { protocol }, &[]);
        assert_eq!(host.receive(), failed(None, ErrorCode::EngineProtocol));
        let protocol = PROTOCOL_VERSION;
        host.send(&HostMessage::Hello { protocol }, &[]);
        assert!(matches!(host.receive(), WorkerMessage::Ready { .. }));
    }

    #[test]
    fn answers_cancel_while_the_engine_is_busy() {
        let mut host = Host::start();
        host.transcribe(1);
        host.started.recv().unwrap();
        host.send(&HostMessage::Cancel { id: 1 }, &[]);
        assert_eq!(host.receive(), failed(Some(1), ErrorCode::Cancelled));
        // the late text of the cancelled request is dropped
        host.release.send(()).unwrap();
        host.transcribe(2);
        host.release.send(()).unwrap();
        assert!(answered(2, &host.receive()));
    }

    #[test]
    fn never_starts_a_request_cancelled_in_the_queue() {
        let mut host = Host::start();
        host.transcribe(1);
        host.started.recv().unwrap();
        host.transcribe(2);
        host.send(&HostMessage::Cancel { id: 2 }, &[]);
        assert_eq!(host.receive(), failed(Some(2), ErrorCode::Cancelled));
        host.release.send(()).unwrap();
        assert!(answered(1, &host.receive()));
        host.transcribe(3);
        host.release.send(()).unwrap();
        assert!(answered(3, &host.receive()));
        assert_eq!(host.started.try_iter().count(), 1);
    }

    #[test]
    fn ignores_a_cancel_for_a_finished_request() {
        let mut host = Host::start();
        host.transcribe(1);
        host.release.send(()).unwrap();
        assert!(answered(1, &host.receive()));
        host.send(&HostMessage::Cancel { id: 1 }, &[]);
        let load = HostMessage::Load {
            id: 2,
            pack: "pack".into(),
            files: vec![],
            threads: 1,
        };
        host.send(&load, &[]);
        assert_eq!(host.receive(), failed(Some(2), ErrorCode::PackDamaged));
    }

    #[test]
    fn refuses_half_a_sample_and_goes_on() {
        let mut host = Host::start();
        let message = HostMessage::Transcribe {
            id: 1,
            languages: vec![],
            phrases: vec![],
        };
        host.send(&message, &[0; 6]);
        assert_eq!(host.receive(), failed(Some(1), ErrorCode::EngineProtocol));
    }

    #[test]
    fn ends_when_the_input_closes_during_a_request() {
        let mut host = Host::start();
        host.transcribe(1);
        host.started.recv().unwrap();
        drop(host.to);
        assert_eq!(host.worker.join().unwrap(), Ok(()));
    }

    #[test]
    fn ends_on_shutdown() {
        let mut host = Host::start();
        host.send(&HostMessage::Shutdown, &[]);
        assert_eq!(host.worker.join().unwrap(), Ok(()));
    }

    #[test]
    fn reports_a_broken_frame_and_ends() {
        let mut host = Host::start();
        host.to.write_all(&u32::MAX.to_le_bytes()).unwrap();
        assert_eq!(host.receive(), failed(None, ErrorCode::EngineProtocol));
        assert!(host.worker.join().unwrap().is_err());
    }
}
