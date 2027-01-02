//! The system's default output, opened for one cue and closed again.

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod windows;

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use loosetype_contracts::{Cue, Sounds};

use crate::player::{Output, Player};
use crate::tone;

/// The longest the device may take to accept a whole cue.
const TIMEOUT: Duration = Duration::from_secs(1);
/// Closing the stream cuts off what the device has not played yet.
const TAIL: Duration = Duration::from_millis(50);

pub struct SystemSounds(Player);

impl SystemSounds {
    pub fn new() -> Self {
        Self(Player::new(DefaultOutput))
    }
}

impl Default for SystemSounds {
    fn default() -> Self {
        Self::new()
    }
}

impl Sounds for SystemSounds {
    fn play(&self, cue: Cue) {
        self.0.play(cue);
    }
}

struct DefaultOutput;

impl Output for DefaultOutput {
    fn is_bluetooth(&mut self) -> Option<bool> {
        #[cfg(target_os = "macos")]
        return mac::is_bluetooth();
        #[cfg(windows)]
        return windows::is_bluetooth();
    }

    fn play(&mut self, cue: Cue) -> Result<(), String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("no output device")?;
        let config = device
            .default_output_config()
            .map_err(|e| e.to_string())?
            .config();
        let samples = tone::samples(cue, config.sample_rate);
        let channels = usize::from(config.channels);
        let (done, finished) = mpsc::sync_channel(1);
        let mut next = 0;
        let stream = device
            .build_output_stream::<f32, _, _>(
                config,
                move |data, info| {
                    for frame in data.chunks_mut(channels) {
                        let sample = samples.get(next).copied().unwrap_or(0.0);
                        // Front left and right only.
                        for (channel, out) in frame.iter_mut().enumerate() {
                            *out = if channel < 2 { sample } else { 0.0 };
                        }
                        next += 1;
                    }
                    if next >= samples.len() {
                        let at = info.timestamp();
                        // Full from the second time on, and the first value is the one wanted.
                        let _ = done.try_send(at.playback.duration_since(at.callback));
                    }
                },
                |error| tracing::debug!(%error, "sound output"),
                Some(TIMEOUT),
            )
            .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        let delay = finished.recv_timeout(TIMEOUT).map_err(|e| e.to_string())?;
        thread::sleep(delay.min(TIMEOUT) + TAIL);
        Ok(())
    }
}
