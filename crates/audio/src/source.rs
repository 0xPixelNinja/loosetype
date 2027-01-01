mod worker;

use std::sync::Arc;
use std::thread;
use std::time::SystemTime;

use loosetype_contracts::{
    AudioEvent, AudioSource, CaptureConfig, Device, Receiver, Result, Sender, unbounded,
};

use crate::handy::SystemMicrophones;
use crate::microphones::Microphones;
use crate::recording::Recording;
use worker::{Command, Signal, Worker};

type Clock = Box<dyn Fn() -> SystemTime + Send>;

/// The system's microphones. A worker thread does the slow work.
pub struct MicrophoneSource {
    microphones: Arc<dyn Microphones>,
    signals: Sender<Signal>,
    current: Option<Recording>,
}

impl MicrophoneSource {
    pub fn new() -> Self {
        Self::with(
            Arc::new(SystemMicrophones::new()),
            Box::new(SystemTime::now),
        )
    }

    fn with(microphones: Arc<dyn Microphones>, clock: Clock) -> Self {
        let (signals, received) = unbounded();
        let worker = Worker::new(Arc::clone(&microphones), clock, signals.clone());
        thread::spawn(move || worker.run(received));
        Self {
            microphones,
            signals,
            current: None,
        }
    }

    fn command(&self, command: Command) {
        // The worker only ends when `self` is dropped.
        let _ = self.signals.send(Signal::Command(command));
    }
}

impl Default for MicrophoneSource {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioSource for MicrophoneSource {
    fn devices(&self) -> Result<Vec<Device>> {
        self.microphones.list()
    }

    fn start(&mut self, config: &CaptureConfig) -> Result<Receiver<AudioEvent>> {
        let (recording, events) = Recording::new(config.max_ms);
        self.current = Some(recording.clone());
        self.command(Command::Start {
            config: config.clone(),
            recording,
        });
        Ok(events)
    }

    fn stop(&mut self) {
        self.command(Command::Stop);
    }

    fn abort(&mut self) {
        if let Some(recording) = self.current.take() {
            recording.cancel();
        }
        self.command(Command::Abort);
    }
}

impl Drop for MicrophoneSource {
    fn drop(&mut self) {
        self.abort();
        self.command(Command::Quit);
    }
}

#[cfg(test)]
mod tests;
