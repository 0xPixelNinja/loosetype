use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use loosetype_contracts::*;
use loosetype_testkit::WavCodec;

const FRAME_MS: u64 = 10;
const FRAME: usize = 160;

/// Speaks the file from its start each time it is opened, at the speed of speech, then silence.
/// Clones share one file.
#[derive(Clone, Default)]
pub struct WavMicrophone(Arc<State>);

#[derive(Default)]
struct State {
    samples: Mutex<Vec<f32>>,
    /// The recording that runs. Another number, or zero, ends it.
    running: AtomicU64,
    /// The recording that was asked to stop.
    stopping: AtomicU64,
    last: AtomicU64,
}

impl WavMicrophone {
    pub fn load(&self, path: &str) -> Result<()> {
        let bytes = std::fs::read(path).map_err(|e| Error::with_detail(ErrorCode::NotFound, e))?;
        let audio = EncodedAudio {
            codec: Codec::Wav,
            duration_ms: 0,
            bytes: Private::new(bytes),
        };
        let samples = WavCodec.decode(&audio)?.into_inner();
        *self.0.samples.lock().map_err(|_| ErrorCode::Internal)? = samples;
        Ok(())
    }
}

impl AudioSource for WavMicrophone {
    fn devices(&self) -> Result<Vec<Device>> {
        Ok(vec![Device {
            id: "wav".into(),
            name: "A file".into(),
            is_default: true,
            is_bluetooth: false,
            is_built_in: true,
        }])
    }

    fn start(&mut self, config: &CaptureConfig) -> Result<Receiver<AudioEvent>> {
        let state = Arc::clone(&self.0);
        let samples = state
            .samples
            .lock()
            .map_err(|_| ErrorCode::Internal)?
            .clone();
        if samples.is_empty() {
            return Err(ErrorCode::MicrophoneMissing.into());
        }
        let run = state.last.fetch_add(1, Ordering::SeqCst) + 1;
        state.running.store(run, Ordering::SeqCst);
        let (events, receiver) = unbounded();
        let tail = Duration::from_millis(config.tail_ms.into());
        thread::spawn(move || speak(&state, run, &samples, tail, &events));
        Ok(receiver)
    }

    fn stop(&mut self) {
        let run = self.0.running.load(Ordering::SeqCst);
        self.0.stopping.store(run, Ordering::SeqCst);
    }

    fn abort(&mut self) {
        self.0.running.store(0, Ordering::SeqCst);
    }
}

fn speak(state: &State, run: u64, samples: &[f32], tail: Duration, events: &Sender<AudioEvent>) {
    let _ = events.send(AudioEvent::Started {
        device: "wav".into(),
    });
    let began = Instant::now();
    let mut stopped = None;
    for turn in 1.. {
        let due = began + Duration::from_millis(turn * FRAME_MS);
        thread::sleep(due.saturating_duration_since(Instant::now()));
        if state.running.load(Ordering::SeqCst) != run {
            return;
        }
        if stopped.is_none() && state.stopping.load(Ordering::SeqCst) == run {
            stopped = Some(Instant::now());
        }
        if stopped.is_some_and(|at: Instant| at.elapsed() >= tail) {
            let _ = events.send(AudioEvent::Ended {
                reason: EndReason::Stopped,
                heard_speech: true,
            });
            return;
        }
        let from = (turn as usize - 1) * FRAME;
        let mut frame: Vec<f32> = samples.iter().skip(from).take(FRAME).copied().collect();
        frame.resize(FRAME, 0.0);
        let level = frame.iter().fold(0.0_f32, |peak, s| peak.max(s.abs()));
        let _ = events.send(AudioEvent::Frame(Private::new(frame)));
        if turn % 5 == 0 {
            let _ = events.send(AudioEvent::Level(level.min(1.0)));
        }
    }
}
