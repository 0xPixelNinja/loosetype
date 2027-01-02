use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use loosetype_contracts::*;

#[derive(Clone, Default)]
pub struct FakeClock(Arc<AtomicU64>);

impl FakeClock {
    pub const START: i64 = 1_800_000_000_000;

    pub fn advance(&self, ms: u64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Clock for FakeClock {
    fn now_ms(&self) -> i64 {
        Self::START + self.0.load(Ordering::SeqCst) as i64
    }

    fn mono_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// Clones share one keyboard: give one to the code under test and press keys on the other.
#[derive(Clone, Default)]
pub struct FakeHotkeys(Arc<Mutex<Keyboard>>);

#[derive(Default)]
struct Keyboard {
    events: Option<Sender<HotkeyEvent>>,
    bound: Vec<Binding>,
    taken: Vec<Shortcut>,
    down: Vec<BindingId>,
    other_key_sent: bool,
    recording: bool,
}

impl FakeHotkeys {
    /// Another app already owns this shortcut.
    pub fn take(&self, shortcut: Shortcut) {
        self.0.lock().unwrap().taken.push(shortcut);
    }

    /// The other program has let go of it.
    pub fn give_back(&self, shortcut: &Shortcut) {
        self.0.lock().unwrap().taken.retain(|s| s != shortcut);
    }

    /// What `set_recording` said last.
    pub fn is_recording(&self) -> bool {
        self.0.lock().unwrap().recording
    }

    pub fn bound(&self, id: BindingId) -> Option<Shortcut> {
        let keys = self.0.lock().unwrap();
        let binding = keys.bound.iter().find(|b| b.id == id)?;
        Some(binding.shortcut.clone())
    }

    pub fn press(&self, id: BindingId, at_ms: u64) {
        let mut keys = self.0.lock().unwrap();
        keys.down.push(id);
        keys.other_key_sent = false;
        keys.send(HotkeyEvent::Pressed { id, at_ms });
    }

    pub fn release(&self, id: BindingId, at_ms: u64) {
        let mut keys = self.0.lock().unwrap();
        keys.down.retain(|d| *d != id);
        keys.send(HotkeyEvent::Released { id, at_ms });
    }

    /// Some other key goes down. Reported as the contract says: once for each hold of a shortcut
    /// of modifiers only.
    pub fn press_other(&self, at_ms: u64) {
        let mut keys = self.0.lock().unwrap();
        let held = keys
            .bound
            .iter()
            .any(|b| keys.down.contains(&b.id) && b.shortcut.is_modifiers_only());
        if held && !keys.other_key_sent {
            keys.other_key_sent = true;
            keys.send(HotkeyEvent::OtherKey { at_ms });
        }
    }

    /// The key goes up and no event arrives.
    pub fn release_unseen(&self, id: BindingId) {
        self.0.lock().unwrap().down.retain(|d| *d != id);
    }

    pub fn lose(&self, reason: LostReason) {
        self.0.lock().unwrap().send(HotkeyEvent::Lost { reason });
    }
}

impl Keyboard {
    fn send(&self, event: HotkeyEvent) {
        if let Some(events) = &self.events {
            let _ = events.send(event);
        }
    }
}

impl HotkeySource for FakeHotkeys {
    fn listen(&mut self, events: Sender<HotkeyEvent>) -> Result<()> {
        self.0.lock().unwrap().events = Some(events);
        Ok(())
    }

    fn bind(&mut self, bindings: &[Binding]) -> Result<Vec<BindOutcome>> {
        let mut keys = self.0.lock().unwrap();
        if !keys.down.is_empty() {
            return Err(ErrorCode::Busy.into());
        }
        let outcomes: Vec<_> = bindings
            .iter()
            .map(|b| BindOutcome {
                id: b.id,
                error: keys
                    .taken
                    .contains(&b.shortcut)
                    .then_some(ErrorCode::ShortcutTaken),
            })
            .collect();
        keys.bound = bindings
            .iter()
            .zip(&outcomes)
            .filter(|(_, o)| o.error.is_none())
            .map(|(b, _)| b.clone())
            .collect();
        Ok(outcomes)
    }

    fn set_recording(&mut self, recording: bool) {
        self.0.lock().unwrap().recording = recording;
    }

    fn poll_down(&self, id: BindingId) -> Option<bool> {
        let keys = self.0.lock().unwrap();
        keys.bound
            .iter()
            .any(|b| b.id == id)
            .then(|| keys.down.contains(&id))
    }
}

/// Clones share one microphone. The test decides what it hears and when.
#[derive(Clone, Default)]
pub struct FakeAudio(Arc<Mutex<Microphone>>);

#[derive(Default)]
struct Microphone {
    fail: Option<ErrorCode>,
    fail_opening: Option<ErrorCode>,
    stream: Option<Sender<AudioEvent>>,
    heard: bool,
}

impl FakeAudio {
    pub fn device() -> Device {
        Device {
            id: "built-in".into(),
            name: "Built-in microphone".into(),
            is_default: true,
            is_bluetooth: false,
            is_built_in: true,
        }
    }

    /// The next `start` fails like this.
    pub fn fail_next(&self, code: ErrorCode) {
        self.0.lock().unwrap().fail = Some(code);
    }

    /// The next `start` returns, and then the microphone does not open.
    pub fn fail_opening(&self, code: ErrorCode) {
        self.0.lock().unwrap().fail_opening = Some(code);
    }

    pub fn is_open(&self) -> bool {
        self.0.lock().unwrap().stream.is_some()
    }

    /// Sends `Started`, then the samples in 20 ms frames with a level each.
    pub fn play(&self, samples: &[f32]) {
        let mut mic = self.0.lock().unwrap();
        mic.send(AudioEvent::Started {
            device: Self::device().id,
        });
        for frame in samples.chunks(320) {
            let level = frame
                .iter()
                .fold(0.0_f32, |peak, s| peak.max(s.abs()))
                .min(1.0);
            mic.heard |= level > 0.02;
            mic.send(AudioEvent::Frame(Private::new(frame.to_vec())));
            mic.send(AudioEvent::Level(level));
        }
    }

    pub fn gap(&self, ms: u32) {
        self.0.lock().unwrap().send(AudioEvent::Gap { ms });
    }

    /// Ends the stream by itself, as an unplugged microphone does.
    pub fn end(&self, reason: EndReason) {
        let mut mic = self.0.lock().unwrap();
        let heard_speech = std::mem::take(&mut mic.heard);
        mic.send(AudioEvent::Ended {
            reason,
            heard_speech,
        });
        mic.stream = None;
    }
}

impl Microphone {
    fn send(&self, event: AudioEvent) {
        if let Some(stream) = &self.stream {
            let _ = stream.send(event);
        }
    }
}

impl AudioSource for FakeAudio {
    fn devices(&self) -> Result<Vec<Device>> {
        Ok(vec![Self::device()])
    }

    fn start(&mut self, _config: &CaptureConfig) -> Result<Receiver<AudioEvent>> {
        let mut mic = self.0.lock().unwrap();
        if let Some(code) = mic.fail.take() {
            return Err(code.into());
        }
        let (sender, receiver) = unbounded();
        if let Some(code) = mic.fail_opening.take() {
            let _ = sender.send(AudioEvent::Failed { code });
            return Ok(receiver);
        }
        mic.stream = Some(sender);
        mic.heard = false;
        Ok(receiver)
    }

    fn stop(&mut self) {
        if self.is_open() {
            self.end(EndReason::Stopped);
        }
    }

    fn abort(&mut self) {
        self.0.lock().unwrap().stream = None;
    }
}
