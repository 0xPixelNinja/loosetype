use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};

use loosetype_contracts::*;

/// How the fake engine program misbehaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineFault {
    None,
    /// Exits before it says hello.
    CrashAtStart,
    /// Exits on the first transcription of each run.
    CrashOnTranscribe,
    /// Crashes once, then works. The path is a file that remembers the crash.
    CrashOnce,
    /// Reads requests and never answers.
    Hang,
    /// Prints text where frames belong.
    Rubbish,
    /// Starts an answer and exits in the middle of it.
    CutAnswer,
    /// Speaks a protocol version from the future.
    WrongVersion,
    /// Answers after this many milliseconds. It can be cancelled.
    Slow(u32),
    /// Prints to stderr a lot, which blocks it when nobody reads stderr.
    NoisyStderr,
}

impl EngineFault {
    pub(crate) fn as_arg(self) -> String {
        match self {
            Self::None => "none".into(),
            Self::CrashAtStart => "crash-at-start".into(),
            Self::CrashOnTranscribe => "crash-on-transcribe".into(),
            Self::CrashOnce => "crash-once".into(),
            Self::Hang => "hang".into(),
            Self::Rubbish => "rubbish".into(),
            Self::CutAnswer => "cut-answer".into(),
            Self::WrongVersion => "wrong-version".into(),
            Self::Slow(ms) => format!("slow={ms}"),
            Self::NoisyStderr => "noisy-stderr".into(),
        }
    }
}

/// Builds the fake engine program once per test run and returns its path.
pub fn fake_engine() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let output = Command::new(env!("CARGO"))
            .args(["build", "--locked", "--offline", "--message-format=json"])
            .args(["-p", "loosetype-testkit", "--bin", "fake-engine"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .find_map(|message| message["executable"].as_str().map(PathBuf::from))
            .unwrap()
    })
}

/// `state` is a file path for `CrashOnce`; other faults ignore it.
pub fn fake_engine_command(fault: EngineFault, state: Option<&Path>) -> Command {
    let mut command = Command::new(fake_engine());
    command.arg(fault.as_arg());
    command.args(state);
    command
}

/// A `Transcriber` without a process.
#[derive(Clone)]
pub struct FakeTranscriber(Arc<Mutex<Answers>>);

struct Answers {
    text: Private<String>,
    fail: Option<ErrorCode>,
    requests: Vec<TranscribeRequest>,
    loaded: bool,
}

impl FakeTranscriber {
    pub fn answering(text: &str) -> Self {
        Self(Arc::new(Mutex::new(Answers {
            text: text.into(),
            fail: None,
            requests: Vec::new(),
            loaded: false,
        })))
    }

    pub fn fail_next(&self, code: ErrorCode) {
        self.0.lock().unwrap().fail = Some(code);
    }

    pub fn requests(&self) -> Vec<TranscribeRequest> {
        self.0.lock().unwrap().requests.clone()
    }

    pub fn is_loaded(&self) -> bool {
        self.0.lock().unwrap().loaded
    }
}

impl Transcriber for FakeTranscriber {
    fn prepare(&self, _pack: &InstalledPack) -> Result<()> {
        self.0.lock().unwrap().loaded = true;
        Ok(())
    }

    fn transcribe(&self, pack: &InstalledPack, request: &TranscribeRequest) -> Result<Transcript> {
        let mut answers = self.0.lock().unwrap();
        answers.requests.push(request.clone());
        if let Some(code) = answers.fail.take() {
            return Err(code.into());
        }
        let language = request.languages.iter().find(|l| pack.pack.supports(l));
        Ok(Transcript {
            text: answers.text.clone(),
            language: language.ok_or(ErrorCode::LanguageMissing)?.clone(),
            took_ms: 1,
        })
    }

    fn cancel(&self) {}

    fn unload(&self) {
        self.0.lock().unwrap().loaded = false;
    }
}
