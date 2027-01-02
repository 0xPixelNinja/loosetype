use serde::{Deserialize, Serialize};

use crate::{InstalledPack, LanguageTag, Private, Result};

/// The helper pack that holds the language detector.
pub const DETECTOR_PACK: &str = "tinylid";

/// The likeliest of the languages that were asked about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guess {
    pub language: LanguageTag,
    /// Its share among the languages asked about, in thousandths, rounded down.
    pub share_permille: u16,
}

/// Tells which language is spoken, in an engine process of its own.
pub trait LanguageIdentifier: Send + Sync {
    /// Starts loading and returns at once. Called at key-down.
    fn warm(&self, detector: &InstalledPack) -> Result<()>;
    /// `None` when there is no speech, or the detector does not know all of `languages`. Fails
    /// rather than take longer than `limits::DETECT_DEADLINE_MS`.
    fn identify(
        &self,
        detector: &InstalledPack,
        samples: &Private<Vec<f32>>,
        languages: &[LanguageTag],
    ) -> Result<Option<Guess>>;
    /// Ends the process and frees its memory.
    fn close(&self);
}
