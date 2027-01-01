//! What the recorder needs from the system, so that tests can stand in for it.

use loosetype_contracts::{Device, DeviceId, Result};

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
    /// False where the system does not tell.
    fn lid_closed(&self) -> bool;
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
