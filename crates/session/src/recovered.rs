//! What the last run recorded and never turned into text. Each gets one try, into history only:
//! the cursor is elsewhere now. They give way to every dictation of this run.

use std::collections::VecDeque;
use std::sync::Arc;

use loosetype_contracts::*;

use crate::core::Core;
use crate::gate::Gate;
use crate::report::CancelReturns;
use crate::save::Speech;

#[derive(Default)]
pub(crate) struct Recovered {
    /// Oldest first.
    left: VecDeque<DictationId>,
    /// The one being processed.
    at_work: Option<(u64, DictationId, Arc<Gate>)>,
}

impl Recovered {
    pub fn read(store: &dyn Store) -> Self {
        let left = store.unfinished().unwrap_or_else(|error| {
            tracing::warn!(code = %error.code, "unfinished recordings not read");
            Vec::new()
        });
        Self {
            left: left.into(),
            at_work: None,
        }
    }

    pub fn is_waiting(&self) -> bool {
        !self.left.is_empty()
    }

    pub fn is_at_work(&self) -> bool {
        self.at_work.is_some()
    }
}

impl Core {
    /// Transcribes the next one when nothing of this run is under way.
    pub fn recover_next(&mut self) {
        if self.processing.is_some() || self.cancelling || !self.dictations.is_empty() {
            return;
        }
        // With nothing kept, no text is written that nobody asked for. The recording stays its
        // day, with its retry button.
        if self.settings.retention_days == 0 {
            for id in std::mem::take(&mut self.recovered.left) {
                let store = &self.services.store;
                if let Err(error) = store.save_failure(&id, ErrorCode::Internal) {
                    tracing::warn!(code = %error.code, "unfinished recording not marked");
                }
            }
            return;
        }
        let Some(id) = self.recovered.left.pop_front() else {
            return;
        };
        // Retried or deleted meanwhile.
        let unfinished = self.services.store.unfinished();
        if !unfinished.is_ok_and(|ids| ids.contains(&id)) {
            return;
        }
        self.run += 1;
        let gate = Arc::<Gate>::default();
        self.processing = Some(self.run);
        self.recovered.at_work = Some((self.run, id.clone(), Arc::clone(&gate)));
        let pipeline = self.pipeline(self.run, gate, self.settings.clone(), true);
        self.runtime
            .work(Box::new(move || pipeline.prepare(Speech::Stored { id })));
    }

    /// A dictation of this run is ready and needs the engine. The old one starts again after.
    pub fn give_way(&mut self) {
        if let Some(id) = self.call_off_recovery(|_| true) {
            self.recovered.left.push_front(id);
        }
    }

    /// Stops the one being processed, if it is wanted. Returns its id.
    pub fn call_off_recovery(
        &mut self,
        wanted: impl Fn(&DictationId) -> bool,
    ) -> Option<DictationId> {
        let (_, id, gate) = self.recovered.at_work.take_if(|(_, id, _)| wanted(id))?;
        gate.cancel();
        let transcriber = Arc::clone(&self.services.transcriber);
        let returns = CancelReturns(self.inbox.clone());
        self.cancelling = true;
        self.runtime.work(Box::new(move || {
            transcriber.cancel();
            drop(returns);
        }));
        Some(id)
    }

    /// Quitting leaves it for the next start, whatever the engine still says.
    pub fn leave_recovery(&mut self) {
        if let Some((_, _, gate)) = &self.recovered.at_work {
            gate.cancel();
        }
    }

    pub fn recovery_done(&mut self, run: u64) {
        self.recovered.at_work.take_if(|(at, _, _)| *at == run);
    }
}
