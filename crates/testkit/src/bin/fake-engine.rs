//! A speech engine that can fail in every way a real one can. See `EngineFault`.
#![allow(clippy::unwrap_used)]

use std::io::{self, Write};
use std::path::Path;
use std::process::exit;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::Duration;

use loosetype_contracts::protocol::*;
use loosetype_contracts::*;

const CRASH: i32 = 101;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (fault, value) = args
        .first()
        .map_or(("none", ""), |arg| arg.split_once('=').unwrap_or((arg, "")));
    let slow = Duration::from_millis(value.parse().unwrap_or(0));
    let state = args.get(1).map(Path::new);
    if fault == "crash-at-start" {
        exit(CRASH);
    }

    let messages = read_messages();
    let mut out = io::stdout().lock();
    while let Ok(frame) = messages.recv() {
        let answer = match frame.message {
            HostMessage::Hello { protocol } if protocol != PROTOCOL_VERSION => {
                WorkerMessage::Error {
                    id: None,
                    code: ErrorCode::EngineProtocol,
                }
            }
            HostMessage::Hello { .. } => {
                if fault == "rubbish" {
                    out.write_all(b"Loading model, please wait...\n").unwrap();
                    out.flush().unwrap();
                }
                WorkerMessage::Ready {
                    protocol: PROTOCOL_VERSION + u16::from(fault == "wrong-version"),
                    engine: "fake".into(),
                    engine_version: env!("CARGO_PKG_VERSION").to_owned(),
                }
            }
            HostMessage::Load { id, .. } => WorkerMessage::Loaded { id, took_ms: 1 },
            HostMessage::Transcribe { id, languages, .. } => {
                match fault {
                    "crash-on-transcribe" => exit(CRASH),
                    "crash-once" if !state.unwrap().exists() => {
                        std::fs::write(state.unwrap(), b"").unwrap();
                        exit(CRASH);
                    }
                    "hang" => loop {
                        thread::park();
                    },
                    "cut-answer" => {
                        out.write_all(&40_u32.to_le_bytes()).unwrap();
                        out.write_all(br#"{"type":"#).unwrap();
                        out.flush().unwrap();
                        exit(CRASH);
                    }
                    "noisy-stderr" => {
                        io::stderr().write_all(&[b'.'; 1 << 20]).unwrap();
                    }
                    _ => {}
                }
                let samples = bytes_to_samples(frame.payload.expose()).unwrap();
                if cancelled_within(&messages, slow) {
                    WorkerMessage::Error {
                        id: Some(id),
                        code: ErrorCode::Cancelled,
                    }
                } else {
                    let ms = samples.len() * 1000 / limits::SAMPLE_RATE as usize;
                    WorkerMessage::Result {
                        id,
                        text: Private::new(format!("um fake text from {ms} ms")),
                        language: languages[0].clone(),
                        took_ms: 1,
                    }
                }
            }
            HostMessage::Detect { id, languages } => {
                match fault {
                    "crash-on-transcribe" => exit(CRASH),
                    "hang" => loop {
                        thread::park();
                    },
                    _ => {}
                }
                thread::sleep(slow);
                WorkerMessage::Detected {
                    id,
                    guess: languages.into_iter().next_back().map(|language| Guess {
                        language,
                        share_permille: 990,
                    }),
                    took_ms: 1,
                }
            }
            HostMessage::Cancel { .. } => continue,
            HostMessage::Shutdown => return,
        };
        write_frame(&mut out, &answer, &[]).unwrap();
    }
}

fn read_messages() -> Receiver<Frame<HostMessage>> {
    let (sender, receiver) = channel();
    thread::spawn(move || {
        let mut input = io::stdin().lock();
        while let Ok(Some(frame)) = read_frame(&mut input) {
            if sender.send(frame).is_err() {
                return;
            }
        }
        exit(0);
    });
    receiver
}

fn cancelled_within(messages: &Receiver<Frame<HostMessage>>, wait: Duration) -> bool {
    if wait.is_zero() {
        return false;
    }
    match messages.recv_timeout(wait) {
        Ok(Frame {
            message: HostMessage::Cancel { .. },
            ..
        }) => true,
        Ok(_) => exit(CRASH),
        Err(RecvTimeoutError::Timeout) => false,
        Err(RecvTimeoutError::Disconnected) => exit(0),
    }
}
