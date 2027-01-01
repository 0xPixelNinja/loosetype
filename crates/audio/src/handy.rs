//! The system's microphones, through `handy-recorder`.

mod kind;

use std::sync::{Arc, OnceLock};

use handy_recorder::{
    AudioChunk, ErrorKind, Permission, Recorder, RecorderConfig, Sink, list_input_devices,
    permission_status,
};
use loosetype_contracts::{Device, DeviceId, Error, ErrorCode, Private, Result};

use crate::microphones::{Failure, Feed, Microphone, Microphones};
use crate::{lid, meter};

pub struct SystemMicrophones;

impl SystemMicrophones {
    pub fn new() -> Self {
        lid::watch();
        Self
    }
}

impl Microphones for SystemMicrophones {
    fn denied(&self) -> bool {
        permission_status() == Permission::Denied
    }

    fn lid_closed(&self) -> bool {
        lid::closed()
    }

    fn list(&self) -> Result<Vec<Device>> {
        Ok(list_input_devices()
            .map_err(|e| error(&e))?
            .into_iter()
            .filter(|d| !d.is_monitor)
            .map(|d| {
                let kind = kind::of(&d.id, &d.name);
                Device {
                    is_bluetooth: kind.bluetooth,
                    is_built_in: kind.built_in,
                    is_default: d.is_default,
                    id: DeviceId(d.id),
                    name: Private::new(d.name),
                }
            })
            .collect())
    }

    fn open(&self, id: &DeviceId) -> Result<Box<dyn Microphone>> {
        let config = RecorderConfig {
            device: Some(id.0.clone()),
            frames_per_chunk: Some(meter::WINDOW),
            ..RecorderConfig::speech()
        };
        let failure = Arc::new(OnceLock::new());
        let failed = Arc::clone(&failure);
        let recorder = Recorder::open_with_failure_handler(config, move |e| {
            let kind = match e.kind() {
                ErrorKind::Stalled | ErrorKind::SinkStalled => Failure::Stalled,
                _ => Failure::Lost,
            };
            let _ = failed.set(kind);
        })
        .map_err(|e| error(&e))?;
        Ok(Box::new(SystemMicrophone { recorder, failure }))
    }
}

struct SystemMicrophone {
    recorder: Recorder<FeedSink>,
    failure: Arc<OnceLock<Failure>>,
}

impl Microphone for SystemMicrophone {
    fn start(&self, feed: Feed) -> Result<()> {
        self.recorder
            .start(FeedSink(feed))
            .map_err(|e| error(&e.error))
    }

    fn stop(&self) -> u32 {
        // An error means there is nothing left to feed; the failure says why.
        let Ok(stopped) = self.recorder.stop() else {
            return 0;
        };
        let rate = u64::from(self.recorder.info().device_format.sample_rate);
        (stopped.dropped_frames * 1000 / rate) as u32
    }

    fn failure(&self) -> Option<Failure> {
        self.failure.get().copied()
    }
}

struct FeedSink(Feed);

impl Sink for FeedSink {
    fn process_chunk(&mut self, chunk: AudioChunk<'_>) {
        (self.0)(&chunk.samples[..chunk.valid_frames]);
    }
}

/// The library's message names the device, so it stays in the private detail.
fn error(error: &handy_recorder::Error) -> Error {
    let code = match error.kind() {
        ErrorKind::DeviceUnavailable => ErrorCode::MicrophoneMissing,
        ErrorKind::PermissionDenied => ErrorCode::MicrophoneDenied,
        ErrorKind::DeviceBusy | ErrorKind::OpenTimedOut => ErrorCode::MicrophoneBusy,
        ErrorKind::NoAudio
        | ErrorKind::DeviceLost
        | ErrorKind::StreamInvalidated
        | ErrorKind::Stalled => ErrorCode::MicrophoneLost,
        _ => ErrorCode::Internal,
    };
    Error::with_detail(code, error)
}
