use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use loosetype_contracts::*;
use loosetype_testkit::*;

use crate::core::Core;
use crate::message::{Command, Msg};
use crate::runtime::{Job, Runtime};
use crate::{Devices, Services};

/// The longest a loop of the real session waits between ticks.
pub const TICK_MS: u64 = 50;
/// A key held this long was not tapped.
pub const NO_TAP_MS: u64 = limits::DOUBLE_TAP_MS as u64 + 1;

/// Microphone calls run at once, which keeps their order. Other jobs wait for the test.
#[derive(Clone, Default)]
pub struct Manual(Arc<Mutex<Queue>>);

#[derive(Default)]
struct Queue {
    work: VecDeque<Job>,
    streams: Vec<(u64, Receiver<AudioEvent>)>,
}

impl Runtime for Manual {
    fn microphone(&mut self, job: Job) {
        job();
    }

    /// In the same queue as the other jobs, which keeps its order.
    fn disk(&mut self, job: Job) {
        self.0.lock().unwrap().work.push_back(job);
    }

    fn work(&mut self, job: Job) {
        self.0.lock().unwrap().work.push_back(job);
    }

    fn listen(&mut self, run: u64, events: Receiver<AudioEvent>) {
        self.0.lock().unwrap().streams.push((run, events));
    }
}

impl Manual {
    pub fn next_job(&self) -> Option<Job> {
        self.0.lock().unwrap().work.pop_front()
    }

    fn audio(&self) -> Option<Msg> {
        let mut queue = self.0.lock().unwrap();
        let mut index = 0;
        while index < queue.streams.len() {
            let (run, events) = &queue.streams[index];
            let run = *run;
            match events.try_recv() {
                Ok(event) => {
                    let last =
                        matches!(event, AudioEvent::Ended { .. } | AudioEvent::Failed { .. });
                    if last {
                        queue.streams.remove(index);
                    }
                    return Some(Msg::Audio { run, event });
                }
                Err(error) if error.is_disconnected() => {
                    queue.streams.remove(index);
                    return Some(Msg::AudioClosed { run });
                }
                Err(_) => index += 1,
            }
        }
        None
    }
}

/// Stops one call of a part until the test lets it go.
#[derive(Clone, Default)]
pub struct Stall(Arc<Mutex<Option<Armed>>>);

struct Armed {
    point: &'static str,
    reached: Sender<()>,
    release: Receiver<()>,
}

impl Stall {
    pub fn arm(&self, point: &'static str) -> (Receiver<()>, Sender<()>) {
        let (reached, arrived) = bounded(1);
        let (go, release) = bounded(1);
        *self.0.lock().unwrap() = Some(Armed {
            point,
            reached,
            release,
        });
        (arrived, go)
    }

    pub fn pass(&self, point: &str) {
        let armed = self.0.lock().unwrap().take_if(|a| a.point == point);
        if let Some(armed) = armed {
            armed.reached.send(()).unwrap();
            let _ = armed.release.recv();
        }
    }
}

pub type Around = (Option<Private<String>>, Option<Private<String>>);

/// What the parts saw, and what they should do wrong.
#[derive(Default)]
pub struct Notes {
    /// An encoding fails like this, with user text in the detail.
    pub encode_fails: Option<ErrorCode>,
    pub transcribe_panics: bool,
    /// How many samples each recognition got, in order.
    pub transcribed: Vec<usize>,
    /// Recognition started for audio that was not saved.
    pub unsaved_audio: bool,
    pub context_deadlines: Vec<u32>,
    /// The text around the cursor that each cleanup was told.
    pub around: Vec<Around>,
    /// Whether each cleanup was told to keep to one line.
    pub single_line: Vec<bool>,
    pub cancels: u32,
    pub deliveries: Vec<(Option<u64>, DeliverMode)>,
}

#[derive(Clone)]
pub struct Parts {
    pub desktop: FakeDesktop,
    pub engine: FakeTranscriber,
    pub store: Arc<MemoryStore>,
    pub sounds: FakeSounds,
    pub stall: Stall,
    pub identifier: FakeIdentifier,
    /// The languages that were to be kept, in order.
    pub kept: Arc<Mutex<Vec<LanguageTag>>>,
    pub notes: Arc<Mutex<Notes>>,
}

impl AudioCodec for Parts {
    fn encode(&self, samples: &[f32]) -> Result<EncodedAudio> {
        self.stall.pass("save");
        if let Some(code) = self.notes.lock().unwrap().encode_fails.take() {
            return Err(Error::with_detail(code, MARKER));
        }
        WavCodec.encode(samples)
    }

    fn decode(&self, audio: &EncodedAudio) -> Result<Private<Vec<f32>>> {
        WavCodec.decode(audio)
    }
}

impl Transcriber for Parts {
    fn prepare(&self, pack: &InstalledPack) -> Result<()> {
        self.engine.prepare(pack)
    }

    fn transcribe(&self, pack: &InstalledPack, request: &TranscribeRequest) -> Result<Transcript> {
        let expected = WavCodec.encode(request.samples.expose())?.duration_ms;
        let page = self.store.history(&HistoryQuery::default())?;
        let saved = page.items.iter().any(|d| {
            self.store
                .audio(&d.id)
                .is_ok_and(|a| a.duration_ms == expected)
        });
        let panics = {
            let mut notes = self.notes.lock().unwrap();
            notes.unsaved_audio |= !saved;
            notes.transcribed.push(request.samples.expose().len());
            std::mem::take(&mut notes.transcribe_panics)
        };
        assert!(!panics, "the engine part broke");
        self.stall.pass("transcribe");
        self.engine.transcribe(pack, request)
    }

    fn cancel(&self) {
        self.stall.pass("cancel");
        self.notes.lock().unwrap().cancels += 1;
    }

    fn unload(&self) {
        self.engine.unload();
    }
}

impl TextProcessor for Parts {
    fn phrases(
        &self,
        dictionary: &[DictionaryEntry],
        context: &ContextResult,
    ) -> Vec<Private<String>> {
        FakeText.phrases(dictionary, context)
    }

    fn clean(&self, raw: &Private<String>, options: &CleanOptions) -> Private<String> {
        self.stall.pass("clean");
        let around = (options.before.clone(), options.after.clone());
        {
            let mut notes = self.notes.lock().unwrap();
            notes.around.push(around);
            notes.single_line.push(options.single_line);
        }
        FakeText.clean(raw, options)
    }

    fn before_enter(
        &self,
        raw: &Private<String>,
        options: &CleanOptions,
    ) -> Option<Private<String>> {
        FakeText.before_enter(raw, options)
    }
}

impl TargetProbe for Parts {
    fn snapshot(&self) -> Target {
        self.stall.pass("front");
        self.desktop.snapshot()
    }

    fn is_same(&self, target: &Target) -> SameTarget {
        self.desktop.is_same(target)
    }
}

impl ContextReader for Parts {
    fn read(&self, target: &Target, deadline_ms: u32) -> ContextResult {
        self.notes
            .lock()
            .unwrap()
            .context_deadlines
            .push(deadline_ms);
        self.desktop.read(target, deadline_ms)
    }
}

impl TextDelivery for Parts {
    fn deliver(&self, text: &Private<String>, to: &Target, mode: DeliverMode) -> Delivery {
        self.stall.pass("deliver");
        self.notes
            .lock()
            .unwrap()
            .deliveries
            .push((to.window, mode));
        let delivery = self.desktop.deliver(text, to, mode);
        self.stall.pass("delivered");
        delivery
    }

    fn press_enter(&self, to: &Target) -> bool {
        self.desktop.press_enter(to)
    }
}

pub struct Rig {
    pub core: Core,
    pub clock: FakeClock,
    pub keys: FakeHotkeys,
    pub audio: FakeAudio,
    pub packs: FakePacks,
    pub parts: Parts,
    pub jobs: Manual,
    /// Set by a test that makes a save fail, which keeps the spool for the next start.
    pub spool_may_stay: bool,
    inbox: Receiver<Msg>,
    presses: Receiver<HotkeyEvent>,
    events: Receiver<AppEvent>,
    seen: Vec<AppEvent>,
}

impl std::ops::Deref for Rig {
    type Target = Parts;

    fn deref(&self) -> &Parts {
        &self.parts
    }
}

pub fn settings(mode: PressMode) -> Settings {
    Settings {
        press_mode: mode,
        dictation_languages: vec![LanguageTag::parse("en").unwrap()],
        // The same on every system, or the tests would mean something else on a Mac.
        ..Settings::for_platform(Platform::Windows)
    }
}

pub fn fakes(text: &str) -> (FakeHotkeys, FakeAudio, FakePacks, FakeClock, Parts) {
    let parts = Parts {
        desktop: FakeDesktop::default(),
        engine: FakeTranscriber::answering(text),
        store: Arc::default(),
        sounds: FakeSounds::default(),
        stall: Stall::default(),
        identifier: FakeIdentifier::default(),
        kept: Arc::default(),
        notes: Arc::default(),
    };
    parts
        .store
        .save_settings(&settings(PressMode::Hold))
        .unwrap();
    let mut keys = FakeHotkeys::default();
    let binding = Binding {
        id: BindingId::Dictate,
        shortcut: Shortcut::new([], "ControlRight"),
    };
    keys.bind(&[binding]).unwrap();
    let packs = FakePacks::default()
        .with_installed("example-vad")
        .with_installed("example-en-uk");
    (
        keys,
        FakeAudio::default(),
        packs,
        FakeClock::default(),
        parts,
    )
}

pub fn wiring(
    keys: &FakeHotkeys,
    audio: &FakeAudio,
    packs: &FakePacks,
    clock: &FakeClock,
    parts: &Parts,
) -> (Devices, Services) {
    let devices = Devices {
        hotkeys: Arc::new(Mutex::new(Box::new(keys.clone()))),
        audio: Box::new(audio.clone()),
    };
    let shared = Arc::new(parts.clone());
    let services = Services {
        clock: Arc::new(clock.clone()),
        codec: shared.clone(),
        probe: shared.clone(),
        context: shared.clone(),
        delivery: shared.clone(),
        permissions: Arc::new(parts.desktop.clone()),
        sounds: Arc::new(parts.sounds.clone()),
        transcriber: shared.clone(),
        packs: Arc::new(packs.clone()),
        text: shared,
        identifier: Arc::new(parts.identifier.clone()),
        heard: {
            let kept = Arc::clone(&parts.kept);
            Arc::new(move |language: &LanguageTag| kept.lock().unwrap().push(language.clone()))
        },
        store: parts.store.clone(),
    };
    (devices, services)
}

impl Rig {
    pub fn new() -> Self {
        Self::saying("um hello there")
    }

    pub fn saying(text: &str) -> Self {
        let (keys, audio, packs, clock, parts) = fakes(text);
        Self::start(keys, audio, packs, clock, parts)
    }

    pub fn start(
        keys: FakeHotkeys,
        audio: FakeAudio,
        packs: FakePacks,
        clock: FakeClock,
        parts: Parts,
    ) -> Self {
        let (devices, services) = wiring(&keys, &audio, &packs, &clock, &parts);
        let (sender, inbox) = unbounded();
        let (events, received) = unbounded();
        let (pressed, presses) = unbounded();
        let jobs = Manual::default();
        let core = Core::new(
            devices,
            services,
            Box::new(jobs.clone()),
            sender,
            events,
            pressed,
        )
        .unwrap();
        Self {
            core,
            clock,
            keys,
            audio,
            packs,
            parts,
            jobs,
            spool_may_stay: false,
            inbox,
            presses,
            events: received,
            seen: Vec::new(),
        }
    }

    fn next_message(&self) -> Option<Msg> {
        let press = self.presses.try_recv().ok().map(Msg::Key);
        press
            .or_else(|| self.jobs.audio())
            .or_else(|| self.inbox.try_recv().ok())
    }

    /// Handles every waiting message, and those a tick brings about. No job runs.
    pub fn deliver_messages(&mut self) {
        loop {
            let message = self.next_message().or_else(|| {
                self.core.tick();
                self.next_message()
            });
            let Some(message) = message else { return };
            self.core.handle(message);
        }
    }

    /// Handles the next message only, then ticks as the real loop does.
    pub fn deliver_one(&mut self) {
        if let Some(message) = self.next_message() {
            self.core.handle(message);
        }
        self.core.tick();
    }

    /// Runs the oldest job and handles what it says.
    pub fn run_job(&mut self) -> bool {
        let job = self.jobs.next_job();
        let ran = job.map(|job| job()).is_some();
        self.deliver_messages();
        ran
    }

    /// Runs jobs and messages until nothing is left to do.
    pub fn settle(&mut self) {
        self.deliver_messages();
        while self.run_job() {}
    }

    /// Time passes as it does for the real loop.
    pub fn advance(&mut self, ms: u64) {
        let mut left = ms;
        while left > 0 {
            let step = left.min(TICK_MS);
            self.clock.advance(step);
            left -= step;
            self.settle();
        }
    }

    /// Runs jobs in order until one reaches `point` inside a part, and leaves it there.
    pub fn stall_job(&mut self, point: &'static str) -> Stalled {
        let (reached, release) = self.stall.arm(point);
        loop {
            let job = self.jobs.next_job().expect("a job to reach the part");
            let thread = thread::spawn(job);
            while !thread.is_finished() {
                if reached.try_recv().is_ok() {
                    self.deliver_messages();
                    return Stalled { release, thread };
                }
                thread::yield_now();
            }
            thread.join().unwrap();
            self.deliver_messages();
        }
    }

    /// The key goes up, held too long for a tap, and the recording is on its way to disk.
    pub fn let_go(&mut self) {
        self.clock.advance(NO_TAP_MS);
        self.keys.release(BindingId::Dictate, self.clock.mono_ms());
        self.deliver_messages();
    }

    pub fn press(&mut self) {
        self.keys.press(BindingId::Dictate, self.clock.mono_ms());
        self.settle();
    }

    /// Held too long for a tap.
    pub fn release(&mut self) {
        self.clock.advance(NO_TAP_MS);
        self.release_now();
    }

    pub fn release_now(&mut self) {
        self.keys.release(BindingId::Dictate, self.clock.mono_ms());
        self.settle();
    }

    pub fn say(&mut self, ms: u32) {
        self.audio.play(&samples::speech_like(ms));
        self.settle();
    }

    /// A whole dictation, held for a second.
    pub fn dictate(&mut self) {
        self.press();
        self.say(1_000);
        self.release();
    }

    pub fn command(&mut self, command: Command) -> Result<()> {
        let result = self.core.command(command);
        self.settle();
        result
    }

    pub fn phase(&self) -> Phase {
        self.core.newest
    }

    pub fn change_settings(&mut self, change: impl FnOnce(&mut Settings)) {
        let mut settings = self.core.settings.clone();
        change(&mut settings);
        self.core.handle(Msg::Settings(settings));
        self.settle();
    }

    /// The recording the bar offers to bring back.
    pub fn cancelled(&self) -> DictationId {
        match &self.core.bar {
            BarState::Cancelled { id } => id.clone(),
            other => panic!("not offered: {other:?}"),
        }
    }

    /// What the next start of the app finds if this one is killed now.
    pub fn crash(self) -> MemoryStore {
        let store = Arc::clone(&self.parts.store);
        drop(self);
        Arc::into_inner(store).expect("one owner").crash()
    }

    pub fn retry(&mut self, id: DictationId) {
        let language = None;
        self.command(Command::Retry { id, language }).unwrap();
    }

    pub fn cancel(&mut self) {
        self.command(Command::Cancel).unwrap();
    }

    pub fn history(&self) -> Vec<Dictation> {
        let query = HistoryQuery::default();
        self.store.history(&query).unwrap().items
    }

    pub fn events(&mut self) -> &[AppEvent] {
        self.seen.extend(self.events.try_iter());
        &self.seen
    }

    /// Every state the bar was in, in order.
    pub fn bars(&mut self) -> Vec<BarState> {
        self.events()
            .iter()
            .filter_map(|event| match event {
                AppEvent::Bar { state } => Some(state.clone()),
                _ => None,
            })
            .collect()
    }
}

pub struct Stalled {
    release: Sender<()>,
    thread: JoinHandle<()>,
}

impl Stalled {
    /// Lets the job end, and handles nothing of what it says.
    pub fn release_and_join(self) {
        self.release.send(()).unwrap();
        self.thread.join().unwrap();
    }

    pub fn finish(self, rig: &mut Rig) {
        self.release_and_join();
        rig.settle();
    }
}
