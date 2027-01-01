//! What the recorder needs from the system, so that tests can stand in for it.

use loosetype_contracts::{Device, DeviceId, ErrorCode, Result};

/// Takes 16 kHz mono samples on the microphone's own thread.
pub type Feed = Box<dyn FnMut(&[f32]) + Send>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Lost,
    Stalled,
}

pub trait Microphones: Send + Sync {
    /// Answers at once, from the privacy settings.
    fn denied(&self) -> bool;
    fn list(&self) -> Result<Vec<Device>>;
    /// May take seconds.
    fn open(&self, id: &DeviceId) -> Result<Box<dyn Microphone>>;
}

/// An open microphone. Dropping it closes it, which may take seconds.
pub trait Microphone: Send {
    fn start(&self, feed: Feed) -> Result<()>;
    /// Feeds what is left and returns how many milliseconds were lost.
    fn stop(&self) -> u32;
    fn failure(&self) -> Option<Failure>;
}

/// The chosen microphone, or the default. A Bluetooth default gives way to a built-in
/// microphone, because opening a headset's microphone lowers its sound quality.
pub fn pick(devices: &[Device], chosen: Option<&DeviceId>) -> Result<DeviceId> {
    let device = match chosen {
        Some(id) => devices.iter().find(|d| d.id == *id),
        None => {
            let default = devices.iter().find(|d| d.is_default).or(devices.first());
            default
                .filter(|d| d.is_bluetooth)
                .and_then(|_| devices.iter().find(|d| d.is_built_in && !d.is_bluetooth))
                .or(default)
        }
    };
    device
        .map(|d| d.id.clone())
        .ok_or_else(|| ErrorCode::MicrophoneMissing.into())
}
