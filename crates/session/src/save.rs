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
    /// False when it could not be written, and only memory has it.
    pub stored: bool,
}

/// What the processing job starts from.
pub(crate) enum Speech {
    /// Just recorded and on disk.
    Fresh(Box<Recording>),
    /// From history: a retry, or a cancel taken back.
    Stored { id: DictationId },
}

impl Recording {
    /// Long enough to be worth bringing back after a cancel.
    pub fn is_long(samples: usize) -> bool {
        samples as u64 * 1_000 / u64::from(limits::SAMPLE_RATE) >= u64::from(limits::CANCEL_KEEP_MS)
    }
}

/// Puts a recording on disk. One cancelled on the way is deleted again if it is long enough to
/// be brought back, and never written otherwise. One that cannot be written is still processed:
/// the words matter more than the history.
pub(crate) fn save(
    services: &Services,
    mut recording: Recording,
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
        recording.stored = false;
    } else if let Err(error) = services.store.save_context(&id, &recording.context) {
        tracing::warn!(code = %error.code, "context not saved");
    }
    if gate.save() {
        let _ = inbox.send(Msg::HistoryChanged);
        let _ = inbox.send(Msg::Saved {
            run,
            speech: Speech::Fresh(Box::new(recording)),
        });
    } else if recording.stored {
        delete(services, id, long, inbox);
    } else {
        drop_spool(services, &id);
    }
}

/// Deletes a cancelled recording the way history does, so that it can be undone.
pub(crate) fn delete(services: &Services, id: DictationId, offer_undo: bool, inbox: &Sender<Msg>) {
    match services.store.delete(&id, services.clock.now_ms()) {
        Ok(()) if offer_undo => {
            let _ = inbox.send(Msg::CancelKept { id });
        }
        Ok(()) => {}
        Err(error) => {
            tracing::warn!(code = %error.code, "cancelled recording not deleted");
            // After a failed save there is no row, and the spool would bring it back.
            drop_spool(services, &id);
        }
    }
    let _ = inbox.send(Msg::HistoryChanged);
}

/// Takes a delete back. `turn` is the place kept for it in the queue.
pub(crate) fn restore(
    services: &Services,
    id: &DictationId,
    turn: Option<(u64, Speech)>,
    inbox: &Sender<Msg>,
) {
    let restored = services.store.undo_delete(id);
    let _ = inbox.send(Msg::HistoryChanged);
    let Some((run, speech)) = turn else { return };
    let _ = inbox.send(match restored {
        Ok(()) => Msg::Restored { run, speech },
        Err(error) => Msg::Progress {
            run,
            step: Step::Failed {
                id: None,
                code: error.code,
            },
        },
    });
}

pub(crate) fn drop_spool(services: &Services, id: &DictationId) {
    if let Err(error) = services.store.drop_spool(id) {
        tracing::warn!(code = %error.code, "spool not erased");
    }
}
