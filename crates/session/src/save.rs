//! Writing recordings. These jobs run on the disk lane, one at a time.

use std::sync::Arc;

use loosetype_contracts::*;

use crate::Services;
use crate::gate::Gate;
use crate::message::{Msg, Step};
use crate::report::Guard;

/// A recording as the microphone left it.
pub(crate) struct Recording {
    pub new: NewDictation,
    pub samples: Vec<f32>,
    pub context: ContextResult,
    /// Where the user began to talk.
    pub target: Target,
    /// Set when the text must not be pasted whatever the window.
    pub copy: Option<CopyReason>,
}

/// What the processing job starts from.
pub(crate) enum Speech {
    /// Just recorded and on disk.
    Fresh(Box<Recording>),
    /// From history: a retry, or a cancel taken back.
    Stored { id: DictationId, restore: bool },
}

impl Recording {
    /// Long enough to be worth bringing back after a cancel.
    pub fn is_long(samples: usize) -> bool {
        samples as u64 * 1_000 / u64::from(limits::SAMPLE_RATE) >= u64::from(limits::CANCEL_KEEP_MS)
    }
}

/// Puts a recording on disk. One cancelled on the way is deleted again if it is long enough to
/// be brought back, and never written otherwise.
pub(crate) fn save(
    services: &Services,
    recording: Recording,
    retention_days: u16,
    gate: &Arc<Gate>,
    run: u64,
    inbox: &Sender<Msg>,
) {
    let _guard = Guard::new(run, inbox, false);
    let long = Recording::is_long(recording.samples.len());
    let id = recording.new.id.clone();
    if gate.is_cancelled() && !long {
        drop_spool(services, &id);
        return;
    }
    let written = services.codec.encode(&recording.samples).and_then(|audio| {
        services
            .store
            .save_recording(&recording.new, &audio, retention_days)
    });
    if let Err(error) = written {
        tracing::warn!(code = %error.code, "recording not saved");
        if !gate.is_cancelled() {
            let _ = inbox.send(Msg::Progress {
                run,
                step: Step::Failed {
                    id: None,
                    code: error.code,
                },
            });
        }
        return;
    }
    if let Err(error) = services.store.save_context(&id, &recording.context) {
        tracing::warn!(code = %error.code, "context not saved");
    }
    if gate.save() {
        let _ = inbox.send(Msg::HistoryChanged);
        let _ = inbox.send(Msg::Saved {
            run,
            speech: Speech::Fresh(Box::new(recording)),
        });
    } else {
        delete(services, id, long, inbox);
    }
}

/// Deletes a cancelled recording the way history does, so that it can be undone.
pub(crate) fn delete(services: &Services, id: DictationId, offer_undo: bool, inbox: &Sender<Msg>) {
    match services.store.delete(&id, services.clock.now_ms()) {
        Ok(()) if offer_undo => {
            let _ = inbox.send(Msg::CancelKept { id });
        }
        Ok(()) => {}
        Err(error) => tracing::warn!(code = %error.code, "cancelled recording not deleted"),
    }
    let _ = inbox.send(Msg::HistoryChanged);
}

pub(crate) fn drop_spool(services: &Services, id: &DictationId) {
    if let Err(error) = services.store.drop_spool(id) {
        tracing::warn!(code = %error.code, "spool not erased");
    }
}
