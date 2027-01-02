//! Drives the built program as the app does.

use std::io::Read;
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};

use loosetype_contracts::protocol::{
    HostMessage, PROTOCOL_VERSION, WorkerMessage, read_frame, samples_to_bytes, write_frame,
};
use loosetype_contracts::{EngineFile, LanguageTag};
use loosetype_testkit::{MARKER, assert_unmarked};

pub struct Worker {
    child: Child,
    stdin: ChildStdin,
    stdout: ChildStdout,
}

impl Worker {
    pub fn start() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_loosetype-worker-tinyasr"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let mut worker = Self {
            child,
            stdin,
            stdout,
        };
        let protocol = PROTOCOL_VERSION;
        worker.send(&HostMessage::Hello { protocol }, &[]);
        assert!(matches!(worker.receive(), WorkerMessage::Ready { .. }));
        worker
    }

    pub fn send(&mut self, message: &HostMessage, payload: &[u8]) {
        write_frame(&mut self.stdin, message, payload).unwrap();
    }

    pub fn receive(&mut self) -> WorkerMessage {
        read_frame(&mut self.stdout).unwrap().unwrap().message
    }

    pub fn load(&mut self, id: u32, model: &Path, vad: &Path) -> WorkerMessage {
        self.load_as(id, "model", model, vad)
    }

    /// `role` is `model` for speech to text, or `lid` for the language detector.
    pub fn load_as(&mut self, id: u32, role: &str, model: &Path, vad: &Path) -> WorkerMessage {
        let file = |role: &str, path: &Path| EngineFile {
            role: role.to_owned(),
            path: path.to_owned(),
        };
        let message = HostMessage::Load {
            id,
            pack: "pack".into(),
            files: vec![file(role, model), file("vad", vad)],
            threads: 2,
        };
        self.send(&message, &[]);
        self.receive()
    }

    /// Every request carries the marker as a phrase.
    pub fn transcribe(&mut self, id: u32, languages: &[&str], samples: &[f32]) {
        let message = HostMessage::Transcribe {
            id,
            languages: languages
                .iter()
                .map(|l| LanguageTag::parse(l).unwrap())
                .collect(),
            phrases: vec![MARKER.into()],
        };
        self.send(&message, &samples_to_bytes(samples));
    }

    /// Closes stdin, waits for the end and checks that nothing else was written.
    pub fn close(mut self) -> ExitStatus {
        drop(self.stdin);
        let mut rest = Vec::new();
        self.stdout.read_to_end(&mut rest).unwrap();
        assert!(rest.is_empty(), "stdout holds more than frames");
        let mut said = Vec::new();
        let errors = self.child.stderr.as_mut().unwrap();
        errors.read_to_end(&mut said).unwrap();
        assert_unmarked(&said);
        self.child.wait().unwrap()
    }
}
