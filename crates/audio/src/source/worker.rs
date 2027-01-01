//! Owns the microphone. Everything that can be slow happens here or further off.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use loosetype_contracts::{
    CaptureConfig, DeviceId, EndReason, Error, ErrorCode, Receiver, Result, Sender,
};

use super::Clock;
use crate::microphones::{Failure, Microphone, Microphones};
use crate::pick::pick;
use crate::recording::Recording;

const TICK: Duration = Duration::from_millis(10);
/// A wait that overruns by this much means the computer slept.
const SLEEP_GAP: Duration = Duration::from_secs(4);
/// How long after the tail a microphone that is still opening is waited for. The
/// recorder gives up after 10 s, and its reason is the better one.
const OPEN_PATIENCE: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 12 });

pub enum Command {
    Start {
        config: CaptureConfig,
        recording: Recording,
    },
    Stop,
    Abort,
    Quit,
}

pub enum Signal {
    Command(Command),
    /// A microphone is ready and already recording, or could not be opened.
    Ready {
        number: u64,
        keep_warm: Duration,
        result: Result<Open>,
    },
}

pub struct Open {
    id: DeviceId,
    bluetooth: bool,
    microphone: Box<dyn Microphone>,
}

struct Active {
    number: u64,
    recording: Recording,
    tail: Duration,
    keep_warm: Duration,
    stop_at: Option<Instant>,
    /// `None` while it is still being opened.
    open: Option<Open>,
}

struct Warm {
    open: Open,
    until: Instant,
}

pub struct Worker {
    microphones: Arc<dyn Microphones>,
    clock: Clock,
    signals: Sender<Signal>,
    number: u64,
    /// Dictations up to this one were aborted, so their microphones are closed.
    aborted: u64,
    active: Option<Active>,
    warm: Option<Warm>,
}

impl Worker {
    pub fn new(microphones: Arc<dyn Microphones>, clock: Clock, signals: Sender<Signal>) -> Self {
        Self {
            microphones,
            clock,
            signals,
            number: 0,
            aborted: 0,
            active: None,
            warm: None,
        }
    }

    pub fn run(mut self, received: Receiver<Signal>) {
        loop {
            let before = (self.clock)();
            let signal = if self.active.is_some() || self.warm.is_some() {
                received.recv_timeout(TICK).ok()
            } else {
                // `self.signals` keeps the channel open.
                received.recv().ok()
            };
            let waited = (self.clock)().duration_since(before).unwrap_or_default();
            if waited >= SLEEP_GAP {
                self.end(EndReason::Sleep);
                self.close_warm();
            }
            match signal {
                Some(Signal::Command(Command::Start { config, recording })) => {
                    self.start(config, recording);
                }
                Some(Signal::Command(Command::Stop)) => self.stop(),
                Some(Signal::Command(Command::Abort)) => self.abort(),
                Some(Signal::Command(Command::Quit)) => return,
                Some(Signal::Ready {
                    number,
                    keep_warm,
                    result,
                }) => self.ready(number, keep_warm, result),
                None => {}
            }
            self.watch();
        }
    }

    fn start(&mut self, config: CaptureConfig, recording: Recording) {
        self.end(EndReason::Stopped);
        self.number += 1;
        let number = self.number;
        let keep_warm = millis(config.keep_warm_ms);
        self.active = Some(Active {
            number,
            recording: recording.clone(),
            tail: millis(config.tail_ms),
            keep_warm,
            stop_at: None,
            open: None,
        });
        let warm = self.warm.take().map(|w| w.open);
        let microphones = Arc::clone(&self.microphones);
        let signals = self.signals.clone();
        thread::spawn(move || {
            let result = prepare(&*microphones, warm, config.device.as_ref(), &recording);
            // A worker that has quit drops the microphone with the message.
            let _ = signals.send(Signal::Ready {
                number,
                keep_warm,
                result,
            });
        });
    }

    fn stop(&mut self) {
        if let Some(active) = &mut self.active {
            active.stop_at.get_or_insert(Instant::now() + active.tail);
        }
    }

    fn abort(&mut self) {
        self.aborted = self.number;
        if let Some(open) = self.active.take().and_then(|a| a.open) {
            close(open);
        }
        self.close_warm();
    }

    fn ready(&mut self, number: u64, keep_warm: Duration, result: Result<Open>) {
        let Some(active) = self.active.as_mut().filter(|a| a.number == number) else {
            // The dictation ended before its microphone opened.
            if let Ok(open) = result {
                open.microphone.stop();
                if number > self.aborted && self.active.is_none() {
                    self.keep(open, keep_warm);
                } else {
                    close(open);
                }
            }
            return;
        };
        match result {
            Ok(open) => active.open = Some(open),
            Err(error) => {
                tracing::warn!(code = %error.code, "the microphone did not open");
                active.recording.fail(error.code);
                self.active = None;
            }
        }
    }

    /// Ends what has run its course.
    fn watch(&mut self) {
        let now = Instant::now();
        self.await_open(now);
        if let Some(active) = self.active.as_ref().filter(|a| a.open.is_some()) {
            let failure = active.open.as_ref().and_then(|o| o.microphone.failure());
            let reason = match failure {
                Some(Failure::Lost) => Some(EndReason::DeviceLost),
                Some(Failure::Stalled) => Some(EndReason::Stalled),
                None if active.recording.is_full() => Some(EndReason::LimitReached),
                None => active
                    .stop_at
                    .filter(|at| *at <= now)
                    .map(|_| EndReason::Stopped),
            };
            if let Some(reason) = reason {
                self.end(reason);
            }
        }
        if self
            .warm
            .as_ref()
            .is_some_and(|w| w.until <= now || w.open.microphone.failure().is_some())
        {
            self.close_warm();
        }
    }

    /// A key released while the microphone is still opening waits for the outcome,
    /// so that a failure is still reported.
    fn await_open(&mut self, now: Instant) {
        let Some(active) = self.active.as_ref().filter(|a| a.open.is_none()) else {
            return;
        };
        let Some(stop_at) = active.stop_at.filter(|at| *at <= now) else {
            return;
        };
        active.recording.deafen();
        if now >= stop_at + OPEN_PATIENCE {
            active.recording.fail(ErrorCode::MicrophoneBusy);
            self.active = None;
        }
    }

    fn end(&mut self, reason: EndReason) {
        let Some(active) = self.active.take() else {
            return;
        };
        let Some(open) = active.open else {
            active.recording.finish(reason, 0);
            return;
        };
        let lost_ms = open.microphone.stop();
        active.recording.finish(reason, lost_ms);
        if matches!(reason, EndReason::Stopped | EndReason::LimitReached) {
            self.keep(open, active.keep_warm);
        } else {
            close(open);
        }
    }

    /// A Bluetooth microphone is never kept: while open it lowers the headset's sound.
    fn keep(&mut self, open: Open, keep_warm: Duration) {
        self.close_warm();
        if open.bluetooth || keep_warm.is_zero() {
            close(open);
            return;
        }
        self.warm = Some(Warm {
            open,
            until: Instant::now() + keep_warm,
        });
    }

    fn close_warm(&mut self) {
        if let Some(warm) = self.warm.take() {
            close(warm.open);
        }
    }
}

/// Gets a microphone recording. A warm one records at once, and its audio is held until
/// it is known to still be the one to use.
fn prepare(
    microphones: &dyn Microphones,
    warm: Option<Open>,
    chosen: Option<&DeviceId>,
    recording: &Recording,
) -> Result<Open> {
    if microphones.denied() {
        return Err(ErrorCode::MicrophoneDenied.into());
    }
    let find = || {
        let devices = microphones.list()?;
        let device = pick(&devices, chosen, || microphones.lid_closed())?;
        Ok::<_, Error>((device.id.clone(), device.is_bluetooth))
    };
    let mut wanted = None;
    if let Some(open) = warm {
        recording.listen_to(open.id.clone());
        if open.microphone.start(recording.feed()).is_ok() {
            if chosen != Some(&open.id) {
                wanted = Some(find()?);
            }
            if wanted.as_ref().is_none_or(|(id, _)| *id == open.id) {
                recording.confirm();
                return Ok(open);
            }
            open.microphone.stop();
        }
        close(open);
    }
    let began = Instant::now();
    let (id, bluetooth) = match wanted {
        Some(found) => found,
        None => find()?,
    };
    let microphone = microphones.open(&id)?;
    recording.listen_to(id.clone());
    recording.confirm();
    microphone.start(recording.feed())?;
    tracing::info!(
        ms = began.elapsed().as_millis() as u64,
        bluetooth,
        "microphone opened"
    );
    Ok(Open {
        id,
        bluetooth,
        microphone,
    })
}

/// Closing can hang in a driver, so nothing waits for it.
fn close(open: Open) {
    thread::spawn(move || drop(open));
}

fn millis(ms: u32) -> Duration {
    Duration::from_millis(ms.into())
}
