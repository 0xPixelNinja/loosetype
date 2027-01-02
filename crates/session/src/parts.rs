use std::sync::{Arc, Mutex};

use loosetype_contracts::*;

/// What only the session drives.
pub struct Devices {
    /// Shared with whoever binds the shortcuts. The session listens and asks whether a key is
    /// still down.
    pub hotkeys: Arc<Mutex<Box<dyn HotkeySource>>>,
    pub audio: Box<dyn AudioSource>,
}

/// What the session only calls.
#[derive(Clone)]
pub struct Services {
    pub clock: Arc<dyn Clock>,
    pub codec: Arc<dyn AudioCodec>,
    pub probe: Arc<dyn TargetProbe>,
    pub context: Arc<dyn ContextReader>,
    pub delivery: Arc<dyn TextDelivery>,
    pub permissions: Arc<dyn Permissions>,
    pub transcriber: Arc<dyn Transcriber>,
    pub packs: Arc<dyn PackManager>,
    pub text: Arc<dyn TextProcessor>,
    pub identifier: Arc<dyn LanguageIdentifier>,
    /// Told the language a new dictation was surely in, which is to be the one used from now
    /// on. It must not block.
    pub heard: Arc<dyn Fn(&LanguageTag) + Send + Sync>,
    pub store: Arc<dyn Store>,
    pub sounds: Arc<dyn Sounds>,
}
