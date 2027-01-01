use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{InstalledPack, LanguageTag, Private, Result};

#[derive(Clone, Debug, PartialEq)]
pub struct TranscribeRequest {
    /// 16 kHz mono, the whole recording.
    pub samples: Private<Vec<f32>>,
    /// The user's languages, most used first. An engine that handles one language takes the first
    /// that its pack supports.
    pub languages: Vec<LanguageTag>,
    /// Names and words to prefer.
    pub phrases: Vec<Private<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Transcript {
    pub text: Private<String>,
    pub language: LanguageTag,
    pub took_ms: u32,
}

/// One speech engine, seen from the app. It restarts a dead engine and retries once by itself.
pub trait Transcriber: Send + Sync {
    /// Starts loading and returns at once. Called at key-down.
    fn prepare(&self, pack: &InstalledPack) -> Result<()>;
    /// Blocks until the text is ready. Empty text means no speech was found.
    fn transcribe(&self, pack: &InstalledPack, request: &TranscribeRequest) -> Result<Transcript>;
    /// Makes a running `transcribe` return `Cancelled`.
    fn cancel(&self);
    /// Ends the engine and frees its memory.
    fn unload(&self);
}
