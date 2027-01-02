//! Tells the packs and the crash reports how the engine got on.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use loosetype_contracts::*;

use super::faults::Faults;

/// Whether the engine could load this pack.
pub type Loaded = Box<dyn Fn(&InstalledPack, bool) -> Result<()> + Send + Sync>;

pub struct WatchedEngine {
    pub engine: Arc<dyn Transcriber>,
    pub loaded: Loaded,
    pub faults: Arc<Faults>,
    /// The pack that worked last, which needs no second report.
    pub worked: Mutex<Option<PathBuf>>,
}

impl WatchedEngine {
    fn tell(&self, pack: &InstalledPack, worked: bool) {
        let mut last = self.worked.lock().unwrap_or_else(PoisonError::into_inner);
        if worked && last.as_ref() == Some(&pack.dir) {
            return;
        }
        *last = worked.then(|| pack.dir.clone());
        drop(last);
        if let Err(error) = (self.loaded)(pack, worked) {
            tracing::warn!(code = %error.code, "old language files not removed");
        }
    }
}

impl Transcriber for WatchedEngine {
    fn prepare(&self, pack: &InstalledPack) -> Result<()> {
        self.engine.prepare(pack)
    }

    fn transcribe(&self, pack: &InstalledPack, request: &TranscribeRequest) -> Result<Transcript> {
        let result = self.engine.transcribe(pack, request);
        let Err(error) = &result else {
            self.tell(pack, true);
            return result;
        };
        let code = error.code;
        if matches!(
            code,
            ErrorCode::PackDamaged
                | ErrorCode::PackTooNew
                | ErrorCode::EngineCrashed
                | ErrorCode::EngineTimeout
                | ErrorCode::EngineProtocol
        ) {
            self.tell(pack, false);
        }
        if matches!(
            code,
            ErrorCode::EngineStartFailed
                | ErrorCode::EngineCrashed
                | ErrorCode::EngineTimeout
                | ErrorCode::EngineProtocol
        ) {
            self.faults.engine(&pack.pack, code);
        }
        result
    }

    fn cancel(&self) {
        self.engine.cancel();
    }

    fn unload(&self) {
        self.engine.unload();
    }
}
