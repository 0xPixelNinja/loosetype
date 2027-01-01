use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use loosetype_contracts::{DeviceId, EndReason, Error, ErrorCode, Private};
use loosetype_testkit::samples::{silence, speech_like};
use loosetype_testkit::{LogCapture, MARKER, assert_unmarked};

use super::*;
use crate::microphones::{Failure, Feed, Microphone};

/// Clones share one computer: give one to the source and drive the other.
#[derive(Clone, Default)]
struct Fake(Arc<Mutex<System>>, Arc<Mutex<()>>);

#[derive(Default)]
struct System {
    devices: Vec<Device>,
    denied: bool,
    lid_closed: bool,
    open_error: Option<ErrorCode>,
    feed: Option<Feed>,
    failure: Option<Failure>,
    /// Fed by the next `stop`, as audio still in the device's buffer.
    buffered: Vec<f32>,
    lost_ms: u32,
    opened: Vec<String>,
    closed: usize,
}

struct FakeMic(Fake);

impl Microphones for Fake {
    fn denied(&self) -> bool {
        self.0.lock().unwrap().denied
    }

    fn lid_closed(&self) -> bool {
        self.0.lock().unwrap().lid_closed
    }

    fn list(&self) -> Result<Vec<Device>> {
        Ok(self.0.lock().unwrap().devices.clone())
    }

    fn open(&self, id: &DeviceId) -> Result<Box<dyn Microphone>> {
        // Held by a test that plays a slow driver.
        drop(self.1.lock().unwrap());
        let mut system = self.0.lock().unwrap();
        if let Some(code) = system.open_error {
            return Err(Error::with_detail(code, MARKER));
        }
        system.opened.push(id.0.clone());
        system.failure = None;
        Ok(Box::new(FakeMic(self.clone())))
    }
}

impl Microphone for FakeMic {
    fn start(&self, feed: Feed) -> Result<()> {
        self.0.0.lock().unwrap().feed = Some(feed);
        Ok(())
    }

    fn stop(&self) -> u32 {
        let mut system = self.0.0.lock().unwrap();
        let buffered = std::mem::take(&mut system.buffered);
        if let Some(mut feed) = system.feed.take() {
            feed(&buffered);
        }
        system.lost_ms
    }

    fn failure(&self) -> Option<Failure> {
        self.0.0.lock().unwrap().failure
    }
}

impl Drop for FakeMic {
    fn drop(&mut self) {
        self.0.0.lock().unwrap().closed += 1;
    }
}

fn device(id: &str, is_default: bool, is_bluetooth: bool, is_built_in: bool) -> Device {
    Device {
        id: id.into(),
        name: Private::new(MARKER.to_owned()),
        is_default,
        is_bluetooth,
        is_built_in,
    }
}

impl Fake {
    fn new() -> Self {
        let fake = Self::default();
        fake.0.lock().unwrap().devices = vec![device("laptop", true, false, true)];
        fake
    }

    fn source(&self) -> MicrophoneSource {
        MicrophoneSource::with(Arc::new(self.clone()), Box::new(SystemTime::now))
    }

    fn set(&self, change: impl FnOnce(&mut System)) {
        change(&mut self.0.lock().unwrap());
    }

    fn speak(&self, samples: &[f32]) {
        wait_until(|| self.0.lock().unwrap().feed.is_some());
        let mut system = self.0.lock().unwrap();
        for chunk in samples.chunks(800) {
            system.feed.as_mut().unwrap()(chunk);
        }
    }

    fn opened(&self) -> Vec<String> {
        self.0.lock().unwrap().opened.clone()
    }

    fn closed(&self) -> usize {
        self.0.lock().unwrap().closed
    }
}

fn wait_until(mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < Duration::from_secs(5), "timed out");
        thread::sleep(Duration::from_millis(2));
    }
}

/// Every event until the channel closes.
fn all(events: &Receiver<AudioEvent>) -> Vec<AudioEvent> {
    let mut all = Vec::new();
    loop {
        match events.recv_timeout(Duration::from_secs(5)) {
            Ok(event) => all.push(event),
            Err(error) => {
                assert!(error.is_disconnected(), "the events never ended");
                return all;
            }
        }
    }
}

fn audio(events: &[AudioEvent]) -> Vec<f32> {
    events
        .iter()
        .filter_map(|e| match e {
            AudioEvent::Frame(frame) => Some(frame.expose().clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

fn ended(reason: EndReason, heard_speech: bool) -> AudioEvent {
    AudioEvent::Ended {
        reason,
        heard_speech,
    }
}

fn failed(code: ErrorCode) -> AudioEvent {
    AudioEvent::Failed { code }
}

fn started(device: &str) -> AudioEvent {
    AudioEvent::Started {
        device: device.into(),
    }
}

fn config() -> CaptureConfig {
    CaptureConfig {
        tail_ms: 60,
        keep_warm_ms: 5000,
        ..CaptureConfig::default()
    }
}

#[test]
fn delivers_all_audio_with_levels_and_the_tail() {
    let fake = Fake::new();
    let mut source = fake.source();
    let events = source.start(&config()).unwrap();
    let spoken = speech_like(1000);
    fake.speak(&spoken);
    let released = Instant::now();
    source.stop();
    assert!(released.elapsed() < Duration::from_millis(20));
    // Arrives during the tail, and is still in the buffer at its end.
    fake.speak(&spoken[..800]);
    fake.set(|s| s.buffered = spoken[800..900].to_vec());

    let events = all(&events);
    assert!(released.elapsed() >= Duration::from_millis(60));
    assert_eq!(events[0], started("laptop"));
    assert_eq!(events.last(), Some(&ended(EndReason::Stopped, true)));
    assert_eq!(
        audio(&events),
        [&spoken[..], &spoken[..900]].concat(),
        "the audio is never changed"
    );
    let levels: Vec<f32> = events
        .iter()
        .filter_map(|e| match e {
            AudioEvent::Level(level) => Some(*level),
            _ => None,
        })
        .collect();
    assert_eq!(levels.len(), 21);
    assert!(levels.iter().all(|l| (0.0..=1.0).contains(l)));
    assert!(levels.iter().any(|l| *l > 0.3));
}

#[test]
fn silence_is_recorded_and_not_called_speech() {
    let fake = Fake::new();
    let mut source = fake.source();
    let events = source.start(&config()).unwrap();
    fake.speak(&silence(500));
    source.stop();
    let events = all(&events);
    assert_eq!(audio(&events), silence(500));
    assert!(events.contains(&AudioEvent::Level(0.0)));
    assert_eq!(events.last(), Some(&ended(EndReason::Stopped, false)));
}

#[test]
fn a_slow_driver_never_blocks_the_caller() {
    let fake = Fake::new();
    let mut source = fake.source();
    let driver = fake.1.lock().unwrap();
    let before = Instant::now();
    let events = source.start(&config()).unwrap();
    assert!(before.elapsed() < Duration::from_millis(100));
    assert!(events.try_recv().is_err(), "nothing was heard yet");
    drop(driver);
    fake.speak(&speech_like(200));
    source.stop();
    let events = all(&events);
    assert_eq!(events[0], started("laptop"));
    assert_eq!(audio(&events).len(), 3200);
}

/// Long enough for the tail of `config` to pass.
fn after_the_tail() {
    thread::sleep(Duration::from_millis(150));
}

#[test]
fn a_key_released_before_the_microphone_opens_ends_when_it_has() {
    let fake = Fake::new();
    fake.set(|s| s.buffered = speech_like(100));
    let mut source = fake.source();
    let driver = fake.1.lock().unwrap();
    let events = source.start(&config()).unwrap();
    source.stop();
    after_the_tail();
    assert!(events.try_recv().is_err(), "the outcome is not known yet");
    drop(driver);
    // What the microphone heard after the tail is not part of the dictation.
    assert_eq!(all(&events), [ended(EndReason::Stopped, false)]);
    thread::sleep(Duration::from_millis(50));

    let _events = source.start(&config()).unwrap();
    thread::sleep(Duration::from_millis(50));
    assert_eq!(fake.opened().len(), 1);
    assert_eq!(fake.closed(), 0);
}

#[test]
fn a_tap_before_a_slow_failure_still_reports_it() {
    let fake = Fake::new();
    fake.set(|s| s.open_error = Some(ErrorCode::MicrophoneDenied));
    let mut source = fake.source();
    let driver = fake.1.lock().unwrap();
    let events = source.start(&config()).unwrap();
    source.stop();
    after_the_tail();
    drop(driver);
    assert_eq!(all(&events), [failed(ErrorCode::MicrophoneDenied)]);
}

#[test]
fn a_driver_that_never_answers_is_reported_after_the_key_is_up() {
    let fake = Fake::new();
    let mut source = fake.source();
    let _driver = fake.1.lock().unwrap();
    let events = source.start(&config()).unwrap();
    source.stop();
    assert_eq!(all(&events), [failed(ErrorCode::MicrophoneBusy)]);
}

#[test]
fn abort_during_start_closes_the_microphone_and_sends_nothing() {
    let fake = Fake::new();
    let mut source = fake.source();
    let driver = fake.1.lock().unwrap();
    let events = source.start(&config()).unwrap();
    source.abort();
    drop(driver);
    wait_until(|| fake.closed() == 1);
    assert_eq!(all(&events), []);
}

#[test]
fn abort_takes_back_unread_audio() {
    let fake = Fake::new();
    let mut source = fake.source();
    let events = source.start(&config()).unwrap();
    fake.speak(&speech_like(500));
    source.abort();
    assert_eq!(all(&events), []);
    wait_until(|| fake.closed() == 1);
}

#[test]
fn two_quick_dictations_share_the_warm_microphone() {
    let fake = Fake::new();
    let mut source = fake.source();
    let first = source.start(&config()).unwrap();
    fake.speak(&speech_like(200));
    // The second starts inside the first one's tail.
    source.stop();
    let second = source.start(&config()).unwrap();
    assert_eq!(all(&first).last(), Some(&ended(EndReason::Stopped, true)));
    fake.speak(&silence(100));
    source.stop();
    let second = all(&second);
    assert_eq!(second[0], started("laptop"));
    assert_eq!(audio(&second), silence(100));
    assert_eq!(second.last(), Some(&ended(EndReason::Stopped, false)));
    assert_eq!(fake.opened().len(), 1);
    assert_eq!(fake.closed(), 0);
}

#[test]
fn the_microphone_closes_after_the_warm_period() {
    let fake = Fake::new();
    let mut source = fake.source();
    let config = CaptureConfig {
        keep_warm_ms: 80,
        ..config()
    };
    let events = source.start(&config).unwrap();
    fake.speak(&silence(100));
    source.stop();
    all(&events);
    assert_eq!(fake.closed(), 0);
    wait_until(|| fake.closed() == 1);
    let _events = source.start(&config).unwrap();
    wait_until(|| fake.opened().len() == 2);
}

#[test]
fn with_no_warm_time_the_microphone_closes_after_the_tail() {
    let fake = Fake::new();
    let mut source = fake.source();
    let config = CaptureConfig {
        keep_warm_ms: 0,
        ..config()
    };
    let events = source.start(&config).unwrap();
    fake.speak(&silence(100));
    source.stop();
    assert_eq!(fake.closed(), 0, "the tail is still being recorded");
    all(&events);
    wait_until(|| fake.closed() == 1);
}

#[test]
fn a_bluetooth_microphone_is_never_kept_open() {
    let fake = Fake::new();
    fake.set(|s| s.devices = vec![device("headset", true, true, false)]);
    let mut source = fake.source();
    let events = source.start(&config()).unwrap();
    fake.speak(&silence(100));
    source.stop();
    all(&events);
    wait_until(|| fake.closed() == 1);

    // Nor one that only opened after the key was up.
    let driver = fake.1.lock().unwrap();
    let events = source.start(&config()).unwrap();
    source.stop();
    after_the_tail();
    drop(driver);
    all(&events);
    wait_until(|| fake.closed() == 2);
}

#[test]
fn a_closed_lid_keeps_the_bluetooth_default() {
    let fake = Fake::new();
    fake.set(|s| {
        s.lid_closed = true;
        s.devices = vec![
            device("headset", true, true, false),
            device("laptop", false, false, true),
        ];
    });
    let mut source = fake.source();
    let _events = source.start(&config()).unwrap();
    wait_until(|| fake.opened() == ["headset"]);
}

#[test]
fn a_new_default_is_used_even_while_the_old_one_is_warm() {
    let fake = Fake::new();
    let mut source = fake.source();
    let events = source.start(&config()).unwrap();
    fake.speak(&silence(100));
    source.stop();
    all(&events);
    fake.set(|s| {
        s.devices = vec![
            device("laptop", false, false, true),
            device("usb", true, false, false),
        ];
    });
    let events = source.start(&config()).unwrap();
    wait_until(|| fake.opened().len() == 2);
    thread::sleep(Duration::from_millis(30));
    fake.speak(&speech_like(100));
    source.stop();
    let events = all(&events);
    assert_eq!(events[0], started("usb"));
    assert_eq!(audio(&events), speech_like(100));
    wait_until(|| fake.closed() == 1);
}

#[test]
fn a_bluetooth_default_gives_way_to_the_built_in_microphone() {
    let fake = Fake::new();
    fake.set(|s| {
        s.devices = vec![
            device("headset", true, true, false),
            device("laptop", false, false, true),
        ];
    });
    let mut source = fake.source();
    let _events = source.start(&config()).unwrap();
    wait_until(|| fake.opened() == ["laptop"]);

    let chosen = CaptureConfig {
        device: Some("headset".into()),
        ..config()
    };
    let _events = source.start(&chosen).unwrap();
    wait_until(|| fake.opened() == ["laptop", "headset"]);
}

#[test]
fn a_chosen_microphone_that_is_gone_is_not_replaced() {
    let fake = Fake::new();
    let mut source = fake.source();
    let chosen = CaptureConfig {
        device: Some("usb".into()),
        ..config()
    };
    let events = source.start(&chosen).unwrap();
    assert_eq!(all(&events), [failed(ErrorCode::MicrophoneMissing)]);
    assert!(fake.opened().is_empty());
}

#[test]
fn reports_why_the_microphone_cannot_be_used_without_naming_it() {
    let logs = LogCapture::start();
    let fake = Fake::new();
    let mut source = fake.source();
    let mut refused = |code| {
        let events = source.start(&config()).unwrap();
        assert_eq!(all(&events), [failed(code)]);
    };

    fake.set(|s| s.denied = true);
    refused(ErrorCode::MicrophoneDenied);
    fake.set(|s| s.denied = false);
    for code in [ErrorCode::MicrophoneBusy, ErrorCode::MicrophoneDenied] {
        fake.set(|s| s.open_error = Some(code));
        refused(code);
    }
    fake.set(|s| s.devices.clear());
    refused(ErrorCode::MicrophoneMissing);
    assert_unmarked(&logs.bytes());
}

#[test]
fn a_slow_failure_to_open_arrives_as_an_event() {
    let fake = Fake::new();
    fake.set(|s| s.open_error = Some(ErrorCode::MicrophoneBusy));
    let mut source = fake.source();
    let driver = fake.1.lock().unwrap();
    let events = source.start(&config()).unwrap();
    drop(driver);
    assert_eq!(all(&events), [failed(ErrorCode::MicrophoneBusy)]);
}

#[test]
fn a_device_that_never_delivers_is_a_failure_to_open() {
    for failure in [Failure::Lost, Failure::Stalled] {
        let fake = Fake::new();
        let mut source = fake.source();
        let events = source.start(&config()).unwrap();
        wait_until(|| fake.0.lock().unwrap().feed.is_some());
        fake.set(|s| s.failure = Some(failure));
        assert_eq!(all(&events), [failed(ErrorCode::MicrophoneLost)]);
    }
}

#[test]
fn a_lost_or_stalled_device_keeps_what_was_heard() {
    for (failure, reason) in [
        (Failure::Lost, EndReason::DeviceLost),
        (Failure::Stalled, EndReason::Stalled),
    ] {
        let fake = Fake::new();
        let mut source = fake.source();
        let events = source.start(&config()).unwrap();
        fake.speak(&speech_like(1000));
        fake.set(|s| s.failure = Some(failure));
        let events = all(&events);
        assert_eq!(audio(&events), speech_like(1000));
        assert_eq!(events.last(), Some(&ended(reason, true)));
        wait_until(|| fake.closed() == 1);
    }
}

#[test]
fn lost_audio_is_reported_as_a_gap() {
    let fake = Fake::new();
    let mut source = fake.source();
    let events = source.start(&config()).unwrap();
    fake.speak(&silence(100));
    fake.set(|s| s.lost_ms = 40);
    source.stop();
    let events = all(&events);
    assert_eq!(events[events.len() - 2], AudioEvent::Gap { ms: 40 });
}

#[test]
fn the_time_limit_ends_the_dictation_at_exactly_that_length() {
    let fake = Fake::new();
    let mut source = fake.source();
    let config = CaptureConfig {
        max_ms: 130,
        ..config()
    };
    let events = source.start(&config).unwrap();
    fake.speak(&speech_like(400));
    let events = all(&events);
    assert_eq!(audio(&events), speech_like(400)[..2080]);
    assert!(matches!(
        events.last(),
        Some(AudioEvent::Ended {
            reason: EndReason::LimitReached,
            ..
        })
    ));
}

#[test]
fn sleep_ends_the_dictation_and_closes_the_microphone() {
    let fake = Fake::new();
    let slept = Arc::new(AtomicU64::new(0));
    let clock = Arc::clone(&slept);
    let mut source = MicrophoneSource::with(
        Arc::new(fake.clone()),
        Box::new(move || SystemTime::now() + Duration::from_secs(clock.load(Ordering::SeqCst))),
    );
    let events = source.start(&config()).unwrap();
    fake.speak(&silence(100));
    // The clock jumps while the worker waits, as it does on waking.
    let jumps = thread::spawn(move || {
        for _ in 0..50 {
            slept.fetch_add(60, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(3));
        }
    });
    let events = all(&events);
    jumps.join().unwrap();
    assert_eq!(audio(&events), silence(100));
    assert_eq!(events.last(), Some(&ended(EndReason::Sleep, false)));
    wait_until(|| fake.closed() == 1);
}

#[test]
fn dropping_the_source_closes_the_microphone() {
    let fake = Fake::new();
    let mut source = fake.source();
    let events = source.start(&config()).unwrap();
    drop(source);
    assert_eq!(all(&events), []);
    wait_until(|| fake.closed() == 1);
}
