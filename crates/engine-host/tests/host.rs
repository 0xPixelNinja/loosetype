//! The host against a real engine process that misbehaves on purpose.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use loosetype_contracts::*;
use loosetype_engine_host::{Deadlines, EngineHost};
use loosetype_testkit::*;

const PATIENCE: Duration = Duration::from_secs(30);

/// A folder of one test, with its own name for every program it starts, so that it can be seen
/// whether one of them still runs.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("engine-{}-{next}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn own(&self, program: &Path, name: &str) -> PathBuf {
        let own = self
            .path(name)
            .with_extension(std::env::consts::EXE_EXTENSION);
        // A fresh copy cannot be started on Unix while another test is starting a process.
        #[cfg(unix)]
        std::os::unix::fs::symlink(program, &own).unwrap();
        #[cfg(windows)]
        fs::copy(program, &own).map(drop).unwrap();
        own
    }

    fn engine(&self, name: &str) -> PathBuf {
        static BUILT: OnceLock<&Path> = OnceLock::new();
        self.own(BUILT.get_or_init(fake_engine), name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(unix)]
fn running(program: &Path) -> bool {
    let list = Command::new("ps")
        .args(["-axww", "-o", "command="])
        .output()
        .unwrap();
    String::from_utf8_lossy(&list.stdout).contains(program.to_str().unwrap())
}

/// Windows refuses to open a running program for writing.
#[cfg(windows)]
fn running(program: &Path) -> bool {
    fs::OpenOptions::new().write(true).open(program).is_err()
}

fn wait_for(what: &str, done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < PATIENCE, "never: {what}");
        thread::sleep(Duration::from_millis(50));
    }
}

fn arguments(fault: EngineFault, state: Option<&Path>) -> Vec<String> {
    fake_engine_command(fault, state)
        .get_args()
        .map(|arg| arg.to_str().unwrap().to_owned())
        .collect()
}

fn engine_command(exe: &Path, args: &[String]) -> Command {
    let mut command = Command::new(exe);
    command.args(args);
    command
}

/// An engine that needs about `seconds` before it says anything.
fn late_command(exe: &Path, seconds: u32) -> Command {
    #[cfg(unix)]
    {
        let mut command = Command::new("sh");
        command.args(["-c", &format!("sleep {seconds}; exec \"$0\" none")]);
        command.arg(exe);
        command
    }
    #[cfg(windows)]
    {
        let pings = seconds + 1;
        shell(&format!(
            "ping -n {pings} 127.0.0.1 >nul & \"{}\" none",
            exe.display()
        ))
    }
}

#[cfg(windows)]
fn shell(line: &str) -> Command {
    use std::os::windows::process::CommandExt;

    let mut command = Command::new("cmd");
    command.raw_arg(format!("/d /s /c \"{line}\""));
    command
}

fn patient() -> Deadlines {
    Deadlines {
        start: PATIENCE,
        load: PATIENCE,
        transcribe_ms: |_| 120_000,
        cancel: PATIENCE,
        detect: PATIENCE,
        ..Deadlines::default()
    }
}

struct Host {
    host: Arc<EngineHost>,
    starts: Arc<AtomicUsize>,
}

impl Host {
    fn with(
        deadlines: Deadlines,
        program: impl Fn(&EngineId) -> Option<Command> + Send + 'static,
    ) -> Self {
        let starts = Arc::new(AtomicUsize::new(0));
        let counted = starts.clone();
        let host = EngineHost::new(
            move |engine| {
                counted.fetch_add(1, Ordering::SeqCst);
                program(engine)
            },
            deadlines,
        );
        Self {
            host: Arc::new(host),
            starts,
        }
    }

    fn new(exe: &Path, fault: EngineFault, deadlines: Deadlines) -> Self {
        let exe = exe.to_owned();
        let args = arguments(fault, None);
        Self::with(deadlines, move |_| Some(engine_command(&exe, &args)))
    }

    fn starts(&self) -> usize {
        self.starts.load(Ordering::SeqCst)
    }

    fn transcribe(&self) -> Result<Transcript> {
        self.host.transcribe(&pack(), &request())
    }

    fn code(&self) -> ErrorCode {
        self.transcribe().unwrap_err().code
    }

    fn transcribe_aside(&self) -> Receiver<Result<Transcript>> {
        let host = self.host.clone();
        let (answer, receiver) = channel();
        thread::spawn(move || answer.send(host.transcribe(&pack(), &request())));
        receiver
    }

    /// Cancels until the call returns, as it may not have reached the host yet.
    fn cancel(&self, answer: &Receiver<Result<Transcript>>) -> ErrorCode {
        let started = Instant::now();
        loop {
            self.host.cancel();
            match answer.recv_timeout(Duration::from_millis(50)) {
                Ok(result) => return result.unwrap_err().code,
                Err(RecvTimeoutError::Timeout) => assert!(started.elapsed() < PATIENCE),
                Err(RecvTimeoutError::Disconnected) => panic!("no answer"),
            }
        }
    }
}

fn pack() -> InstalledPack {
    installed(example_manifest().packs.remove(1))
}

fn request() -> TranscribeRequest {
    TranscribeRequest {
        samples: Private::new(samples::speech_like(1000)),
        languages: vec![LanguageTag::parse("en").unwrap()],
        phrases: vec![Private::from(MARKER)],
    }
}

/// A fault that every new process shows again: one restart, then the error.
fn fails_twice(fault: EngineFault, deadlines: Deadlines, code: ErrorCode) {
    let scratch = Scratch::new();
    let exe = scratch.engine("engine");
    let host = Host::new(&exe, fault, deadlines);
    assert_eq!(host.code(), code);
    assert_eq!(host.starts(), 2);
    wait_for("the failed engine ends", || !running(&exe));
    assert_eq!(host.code(), code);
    assert_eq!(host.starts(), 4);
}

fn succeeds(fault: EngineFault) {
    let scratch = Scratch::new();
    let host = Host::new(&scratch.engine("engine"), fault, patient());
    host.host.prepare(&pack()).unwrap();
    for _ in 0..2 {
        let transcript = host.transcribe().unwrap();
        assert_eq!(transcript.text.expose(), "um fake text from 1000 ms");
        assert_eq!(transcript.language.as_str(), "en");
    }
    assert_eq!(host.starts(), 1);
}

impl Host {
    fn identify(&self) -> Result<Option<Guess>> {
        let languages = ["en", "de"].map(|l| LanguageTag::parse(l).unwrap());
        let samples = Private::new(samples::speech_like(1000));
        self.host.identify(&pack(), &samples, &languages)
    }
}

#[test]
fn identifies_a_language_and_keeps_the_process() {
    let scratch = Scratch::new();
    let host = Host::new(&scratch.engine("engine"), EngineFault::None, patient());
    host.host.warm(&pack()).unwrap();
    for _ in 0..2 {
        let guess = host.identify().unwrap().unwrap();
        assert_eq!(guess.language.as_str(), "de");
    }
    assert_eq!(host.starts(), 1);
}

#[test]
fn a_hung_detector_is_ended_soon_and_left_alone_after_a_few_misses() {
    let scratch = Scratch::new();
    let exe = scratch.engine("engine");
    let detect = Duration::from_secs(2);
    let deadlines = Deadlines {
        detect,
        ..patient()
    };
    let host = Host::new(&exe, EngineFault::Hang, deadlines);
    for miss in 1..=limits::DETECT_MISSES {
        let started = Instant::now();
        assert_eq!(host.identify().unwrap_err().code, ErrorCode::EngineTimeout);
        assert!(started.elapsed() < detect * 5);
        wait_for("the stuck process ends", || !running(&exe));
        assert_eq!(host.starts(), miss as usize);
    }
    assert_eq!(host.identify().unwrap_err().code, ErrorCode::EngineTimeout);
    assert_eq!(host.starts(), limits::DETECT_MISSES as usize);
}

#[test]
fn a_failing_detector_gets_one_try() {
    let scratch = Scratch::new();
    let exe = scratch.engine("engine");
    let host = Host::new(&exe, EngineFault::CrashOnTranscribe, patient());
    assert_eq!(host.identify().unwrap_err().code, ErrorCode::EngineCrashed);
    assert_eq!(host.starts(), 1);
    let missing = Host::with(patient(), |_| None);
    assert_eq!(
        missing.identify().unwrap_err().code,
        ErrorCode::EngineMissing
    );
}

#[test]
fn transcribes_and_keeps_the_engine() {
    succeeds(EngineFault::None);
}

#[test]
fn a_talkative_engine_is_not_blocked() {
    succeeds(EngineFault::NoisyStderr);
}

#[test]
fn a_slow_engine_is_waited_for() {
    succeeds(EngineFault::Slow(300));
}

#[test]
fn a_too_slow_engine_times_out() {
    let deadlines = Deadlines {
        transcribe_ms: |_| 1000,
        ..patient()
    };
    fails_twice(
        EngineFault::Slow(60_000),
        deadlines,
        ErrorCode::EngineTimeout,
    );
}

#[test]
fn a_crash_at_start_is_a_failed_start() {
    fails_twice(
        EngineFault::CrashAtStart,
        patient(),
        ErrorCode::EngineStartFailed,
    );
}

#[test]
fn a_crash_on_every_transcription_is_reported() {
    fails_twice(
        EngineFault::CrashOnTranscribe,
        patient(),
        ErrorCode::EngineCrashed,
    );
}

#[test]
fn one_crash_is_invisible() {
    let scratch = Scratch::new();
    let exe = scratch.engine("engine");
    let args = arguments(EngineFault::CrashOnce, Some(&scratch.path("crashed")));
    let host = Host::with(patient(), move |_| Some(engine_command(&exe, &args)));
    assert!(host.transcribe().is_ok());
    assert_eq!(host.starts(), 2);
}

#[test]
fn a_hanging_engine_is_replaced() {
    let deadlines = Deadlines {
        transcribe_ms: |_| 1000,
        ..patient()
    };
    fails_twice(EngineFault::Hang, deadlines, ErrorCode::EngineTimeout);
}

#[test]
fn rubbish_is_a_protocol_error() {
    fails_twice(EngineFault::Rubbish, patient(), ErrorCode::EngineProtocol);
}

#[test]
fn a_cut_answer_is_a_protocol_error() {
    fails_twice(EngineFault::CutAnswer, patient(), ErrorCode::EngineProtocol);
}

#[test]
fn another_protocol_version_is_refused() {
    fails_twice(
        EngineFault::WrongVersion,
        patient(),
        ErrorCode::EngineProtocol,
    );
}

#[test]
fn an_engine_that_never_gets_ready_times_out() {
    let scratch = Scratch::new();
    let exe = scratch.engine("engine");
    let deadlines = Deadlines {
        start: Duration::from_millis(500),
        ..patient()
    };
    let late = exe.clone();
    let host = Host::with(deadlines, move |_| Some(late_command(&late, 20)));
    assert_eq!(host.code(), ErrorCode::EngineTimeout);
    assert_eq!(host.starts(), 2);
    wait_for("the late engine ends", || !running(&exe));
}

#[test]
fn a_missing_engine_is_reported() {
    let host = Host::with(patient(), |_| None);
    host.host.prepare(&pack()).unwrap();
    assert_eq!(host.code(), ErrorCode::EngineMissing);

    let host = Host::with(patient(), |_| Some(Command::new("no-such-engine")));
    assert_eq!(host.code(), ErrorCode::EngineMissing);
}

#[test]
fn a_pack_for_a_newer_engine_is_refused() {
    let scratch = Scratch::new();
    let host = Host::new(&scratch.engine("engine"), EngineFault::None, patient());
    let mut newer = pack();
    newer.pack.min_engine_version = "99.0.0".into();
    let error = host.host.transcribe(&newer, &request()).unwrap_err();
    assert_eq!(error.code, ErrorCode::PackTooNew);
    assert_eq!(host.starts(), 1);
}

#[test]
fn a_language_the_pack_lacks_starts_nothing() {
    let host = Host::with(patient(), |_| None);
    let mut french = request();
    french.languages = vec![LanguageTag::parse("fr").unwrap()];
    let error = host.host.transcribe(&pack(), &french).unwrap_err();
    assert_eq!(error.code, ErrorCode::LanguageMissing);
    assert_eq!(host.starts(), 0);
}

#[test]
fn more_names_than_fit_are_cut_short() {
    let scratch = Scratch::new();
    let host = Host::new(&scratch.engine("engine"), EngineFault::None, patient());
    let mut many = request();
    many.phrases = vec![Private::new("n".repeat(100)); 20_000];
    assert!(host.host.transcribe(&pack(), &many).is_ok());
    assert_eq!(host.starts(), 1);
}

#[test]
fn cancel_during_load_returns_and_loading_goes_on() {
    let scratch = Scratch::new();
    let exe = scratch.engine("engine");
    let host = Host::with(patient(), move |_| Some(late_command(&exe, 5)));
    let started = Instant::now();
    host.host.prepare(&pack()).unwrap();
    assert!(started.elapsed() < Duration::from_secs(3), "prepare waited");
    let answer = host.transcribe_aside();
    thread::sleep(Duration::from_millis(500));
    assert_eq!(host.cancel(&answer), ErrorCode::Cancelled);
    assert!(started.elapsed() < Duration::from_secs(4), "cancel waited");
    assert!(host.transcribe().is_ok());
    assert_eq!(host.starts(), 1);
}

#[test]
fn cancel_during_transcription_keeps_the_engine() {
    let scratch = Scratch::new();
    let exe = scratch.engine("engine");
    let deadlines = Deadlines {
        cancel: Duration::from_secs(2),
        ..patient()
    };
    let host = Host::new(&exe, EngineFault::Slow(60_000), deadlines);
    for _ in 0..2 {
        let answer = host.transcribe_aside();
        thread::sleep(Duration::from_secs(1));
        assert_eq!(host.cancel(&answer), ErrorCode::Cancelled);
    }
    // Longer than an engine has to answer `cancel` before it is ended.
    thread::sleep(Duration::from_secs(3));
    assert!(running(&exe));
    assert_eq!(host.starts(), 1);
}

#[test]
fn an_engine_that_ignores_cancel_is_ended() {
    let scratch = Scratch::new();
    let exe = scratch.engine("engine");
    let deadlines = Deadlines {
        cancel: Duration::from_millis(500),
        ..patient()
    };
    let host = Host::new(&exe, EngineFault::Hang, deadlines);
    let started = Instant::now();
    // A `cancel` that comes while the engine still loads rightly keeps it. Nothing tells from
    // outside when the load is over, so ask again until the engine has had the request.
    loop {
        let answer = host.transcribe_aside();
        thread::sleep(Duration::from_secs(2));
        assert_eq!(host.cancel(&answer), ErrorCode::Cancelled);
        thread::sleep(Duration::from_secs(2));
        if !running(&exe) {
            break;
        }
        assert!(started.elapsed() < PATIENCE, "the deaf engine stays");
    }
}

#[test]
fn two_quick_requests_share_one_engine() {
    let scratch = Scratch::new();
    let host = Host::new(&scratch.engine("engine"), EngineFault::Slow(500), patient());
    host.host.prepare(&pack()).unwrap();
    host.host.prepare(&pack()).unwrap();
    let answers = [host.transcribe_aside(), host.transcribe_aside()];
    for answer in answers {
        assert!(answer.recv_timeout(PATIENCE).unwrap().is_ok());
    }
    assert_eq!(host.starts(), 1);
}

#[test]
fn an_idle_engine_is_unloaded_and_comes_back() {
    let scratch = Scratch::new();
    let exe = scratch.engine("engine");
    let deadlines = Deadlines {
        idle_unload: Duration::from_secs(2),
        ..patient()
    };
    let host = Host::new(&exe, EngineFault::None, deadlines);
    host.transcribe().unwrap();
    assert!(running(&exe));
    wait_for("the idle engine ends", || !running(&exe));
    host.transcribe().unwrap();
    assert_eq!(host.starts(), 2);
}

#[test]
fn a_working_engine_is_not_idle() {
    let deadlines = Deadlines {
        idle_unload: Duration::from_millis(200),
        ..patient()
    };
    let scratch = Scratch::new();
    let host = Host::new(
        &scratch.engine("engine"),
        EngineFault::Slow(1500),
        deadlines,
    );
    assert!(host.transcribe().is_ok());
    assert_eq!(host.starts(), 1);
}

#[test]
fn another_pack_replaces_the_engine() {
    let scratch = Scratch::new();
    let first = scratch.engine("first");
    let second = scratch.engine("second");
    let programs = [first.clone(), second.clone()];
    let args = arguments(EngineFault::None, None);
    let host = Host::with(patient(), move |engine| {
        let exe = &programs[usize::from(engine.0 == "other")];
        Some(engine_command(exe, &args))
    });
    let mut other = pack();
    other.pack.id = "other-pack".into();
    other.pack.engine = "other".into();

    host.transcribe().unwrap();
    host.host.transcribe(&other, &request()).unwrap();
    wait_for("the first engine ends", || !running(&first));
    assert!(running(&second));

    host.host.prepare(&pack()).unwrap();
    wait_for("the second engine ends", || !running(&second));
    host.transcribe().unwrap();
    assert_eq!(host.starts(), 3);
}

#[test]
fn unload_ends_a_busy_engine() {
    let scratch = Scratch::new();
    let exe = scratch.engine("engine");
    let host = Host::new(&exe, EngineFault::Slow(60_000), patient());
    let answer = host.transcribe_aside();
    wait_for("the engine starts", || running(&exe));
    thread::sleep(Duration::from_secs(1));
    host.host.unload();
    let result = answer.recv_timeout(PATIENCE).unwrap();
    assert_eq!(result.unwrap_err().code, ErrorCode::Cancelled);
    wait_for("the engine ends", || !running(&exe));
}

#[test]
fn dropping_the_host_ends_the_engine() {
    let scratch = Scratch::new();
    let exe = scratch.engine("engine");
    let host = Host::new(&exe, EngineFault::None, patient());
    host.transcribe().unwrap();
    drop(host);
    wait_for("the engine ends", || !running(&exe));
}

#[test]
fn what_an_engine_starts_ends_with_it() {
    let scratch = Scratch::new();
    let exe = scratch.engine("engine");
    #[cfg(unix)]
    let helper = scratch.own(Path::new("/bin/sleep"), "helper");
    #[cfg(windows)]
    let helper = scratch.own(Path::new(r"C:\Windows\System32\PING.EXE"), "helper");
    let (engine, child) = (exe.clone(), helper.clone());
    let host = Host::with(patient(), move |_| {
        #[cfg(unix)]
        {
            let mut command = Command::new("sh");
            command.args(["-c", "\"$1\" 600 >/dev/null 2>&1 & exec \"$0\" none"]);
            command.args([&engine, &child]);
            Some(command)
        }
        #[cfg(windows)]
        Some(shell(&format!(
            "start \"\" /b \"{}\" -n 600 127.0.0.1 >nul & \"{}\" none",
            child.display(),
            engine.display()
        )))
    });
    host.transcribe().unwrap();
    wait_for("the helper starts", || running(&helper));
    host.host.unload();
    wait_for("the helper ends", || !running(&helper));
}

/// The app must not get a console window for its engine.
#[cfg(windows)]
#[test]
fn an_engine_has_no_console_window() {
    let scratch = Scratch::new();
    let exe = scratch.engine("engine");
    let script = scratch.path("window.ps1");
    let seen = scratch.path("window.txt");
    fs::write(
        &script,
        format!(
            "Add-Type -Name Console -Namespace Test -MemberDefinition \
             '[DllImport(\"kernel32.dll\")] public static extern System.IntPtr GetConsoleWindow();'\n\
             [Test.Console]::GetConsoleWindow().ToInt64() | Set-Content -Path '{}'\n",
            seen.display()
        ),
    )
    .unwrap();
    let host = Host::with(patient(), move |_| {
        Some(shell(&format!(
            "powershell -NoProfile -ExecutionPolicy Bypass -File \"{}\" <nul >nul & \"{}\" none",
            script.display(),
            exe.display()
        )))
    });
    host.transcribe().unwrap();
    assert_eq!(fs::read_to_string(seen).unwrap().trim(), "0");
}

#[test]
fn logs_and_errors_hold_no_user_text() {
    // With a single capture, `tracing` can decide on another test's thread that nobody listens.
    let _second = LogCapture::start();
    let logs = LogCapture::start();
    let scratch = Scratch::new();
    let host = Host::new(
        &scratch.engine("engine"),
        EngineFault::CrashOnTranscribe,
        patient(),
    );
    let error = host.transcribe().unwrap_err();
    assert!(!logs.bytes().is_empty());
    assert_unmarked(&logs.bytes());
    assert_unmarked(format!("{error} {error:?} {}", error.detail().expose()).as_bytes());
}

/// An engine that takes the start of the talk and then never reads again.
#[cfg(unix)]
#[test]
fn an_engine_that_stops_reading_cannot_block_the_host() {
    use loosetype_contracts::protocol::*;

    let scratch = Scratch::new();
    let frames = scratch.path("frames");
    let mut bytes = Vec::new();
    let ready = WorkerMessage::Ready {
        protocol: PROTOCOL_VERSION,
        engine: "deaf".into(),
        engine_version: "0.1.0".into(),
    };
    write_frame(&mut bytes, &ready, &[]).unwrap();
    write_frame(
        &mut bytes,
        &WorkerMessage::Loaded { id: 1, took_ms: 1 },
        &[],
    )
    .unwrap();
    fs::write(&frames, bytes).unwrap();
    let deadlines = Deadlines {
        transcribe_ms: |_| 1000,
        ..patient()
    };
    let host = Host::with(deadlines, move |_| {
        let mut command = Command::new("sh");
        command.args(["-c", "cat \"$0\"; exec sleep 600"]);
        command.arg(&frames);
        Some(command)
    });
    let mut long = request();
    long.samples = Private::new(samples::silence(60_000));
    let error = host.host.transcribe(&pack(), &long).unwrap_err();
    assert_eq!(error.code, ErrorCode::EngineTimeout);
    assert_eq!(host.starts(), 2);
}

/// Kills a process of its own that runs `program` as its engine, and waits for `program` to end.
fn kill_a_host(program: &Path, argument: &str) {
    let scratch = Scratch::new();
    let ready = scratch.path("ready");
    let mut host = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_host_to_be_killed", "--ignored"])
        .env("HOST_ENGINE", program)
        .env("HOST_ARGUMENT", argument)
        .env("HOST_READY", &ready)
        .spawn()
        .unwrap();
    wait_for("the other host is at work", || ready.exists());
    wait_for("its engine runs", || running(program));
    host.kill().unwrap();
    host.wait().unwrap();
    wait_for("the engine ends", || !running(program));
}

#[test]
fn a_killed_host_leaves_no_engine() {
    let scratch = Scratch::new();
    // Found here, so that the other process does not have to build anything.
    let argument = &arguments(EngineFault::Slow(2000), None)[0];
    kill_a_host(&scratch.engine("engine"), argument);
}

/// Here an engine that does not leave by itself has to be ended by the system.
#[cfg(windows)]
#[test]
fn a_killed_host_leaves_no_deaf_engine() {
    let scratch = Scratch::new();
    let deaf = scratch.own(Path::new(r"C:\Windows\System32\PING.EXE"), "deaf");
    kill_a_host(&deaf, DEAF);
}

/// Stands for an engine that never reads, so does not see that its input has closed.
const DEAF: &str = "deaf";

/// Run by the tests above, in a process of its own.
#[test]
#[ignore = "waits to be killed"]
fn a_host_to_be_killed() {
    let (Some(exe), Some(ready)) = (
        std::env::var_os("HOST_ENGINE"),
        std::env::var_os("HOST_READY"),
    ) else {
        return;
    };
    let exe = PathBuf::from(exe);
    let argument = std::env::var("HOST_ARGUMENT").unwrap();
    let deaf = argument == DEAF;
    let host = Host::with(patient(), move |_| {
        #[cfg(windows)]
        if deaf {
            let line = format!("\"{}\" -n 120 127.0.0.1 >nul", exe.display());
            return Some(shell(&line));
        }
        Some(engine_command(&exe, std::slice::from_ref(&argument)))
    });
    if !deaf {
        host.transcribe().unwrap();
    }
    let _answer = host.transcribe_aside();
    thread::sleep(Duration::from_secs(2));
    fs::write(ready, b"").unwrap();
    thread::sleep(PATIENCE);
}
