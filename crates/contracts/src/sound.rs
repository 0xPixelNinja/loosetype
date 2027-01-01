/// A soft sound that tells the user what the microphone does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    /// Real samples arrived.
    Started,
    /// The recording ended. Not for a cancel, and never in a password field.
    Stopped,
}

/// The session plays cues only when `Settings::sounds` is on.
pub trait Sounds: Send + Sync {
    /// Returns at once. A sound that cannot play is skipped, so there is nothing to handle. Plays
    /// nothing through a Bluetooth output, because that can lower the headset's quality.
    fn play(&self, cue: Cue);
}
