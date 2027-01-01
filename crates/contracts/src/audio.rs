use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{DeviceId, ErrorCode, Private, Receiver, Result, limits};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Device {
    pub id: DeviceId,
    /// Device names often hold a person's name.
    pub name: Private<String>,
    pub is_default: bool,
    pub is_bluetooth: bool,
    pub is_built_in: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CaptureConfig {
    /// `None` picks the system default, or the built-in microphone when the default is Bluetooth.
    pub device: Option<DeviceId>,
    pub tail_ms: u32,
    pub keep_warm_ms: u32,
    pub max_ms: u32,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            device: None,
            tail_ms: limits::TAIL_MS,
            keep_warm_ms: limits::KEEP_WARM_MS,
            max_ms: limits::MAX_DICTATION_MS,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    Stopped,
    LimitReached,
    DeviceLost,
    Stalled,
    Sleep,
}

/// Samples are 16 kHz mono.
#[derive(Clone, Debug, PartialEq)]
pub enum AudioEvent {
    /// The first real samples arrived. Only now may the bar say "Listening".
    Started {
        device: DeviceId,
    },
    Frame(Private<Vec<f32>>),
    /// 0 to 1, about 20 times a second.
    Level(f32),
    Gap {
        ms: u32,
    },
    /// The microphone did not open: denied, busy or missing. `start` returns without waiting for
    /// the device, so such a failure arrives here, in place of `Started`. Always the last event.
    Failed {
        code: ErrorCode,
    },
    /// The last event of a recording that began, after the tail.
    Ended {
        reason: EndReason,
        heard_speech: bool,
    },
}

pub trait AudioSource: Send {
    fn devices(&self) -> Result<Vec<Device>>;
    /// Returns without waiting for the device to open. What follows is `Started` or `Failed`.
    fn start(&mut self, config: &CaptureConfig) -> Result<Receiver<AudioEvent>>;
    /// Returns at once. The tail still arrives, then `Ended`.
    fn stop(&mut self);
    /// Stops now, drops everything not yet delivered and closes the microphone.
    fn abort(&mut self);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Codec {
    Flac,
    Wav,
}

impl Codec {
    pub fn mime(self) -> &'static str {
        match self {
            Self::Flac => "audio/flac",
            Self::Wav => "audio/wav",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedAudio {
    pub codec: Codec,
    pub duration_ms: u32,
    pub bytes: Private<Vec<u8>>,
}

pub trait AudioCodec: Send + Sync {
    fn encode(&self, samples: &[f32]) -> Result<EncodedAudio>;
    fn decode(&self, audio: &EncodedAudio) -> Result<Private<Vec<f32>>>;
}
