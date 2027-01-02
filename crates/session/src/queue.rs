//! The dictations under way: their phases, their turn, cancel and the ones from history.

use std::sync::Arc;

use loosetype_contracts::*;

use crate::capture::{Capture, Holder};
use crate::core::Core;
use crate::gate::Gate;
use crate::pipeline::{Pipeline, Prepared};
use crate::report::CancelReturns;
use crate::save::{self, Recording, Speech};

pub(crate) struct Dictation {
    pub run: u64,
    pub phase: Phase,
    pub gate: Arc<Gate>,
    /// Until the recording is handed on to be saved.
    pub capture: Option<Box<Capture>>,
    /// A single tap began and ended it.
    pub tapped: bool,
    /// The settings from when it ended, so that the language can be changed while talking.
    pub settings: Option<Settings>,
    /// Off when the user chose the language by hand just before or while this was recorded.
    pub detect: bool,
    /// How many choices by hand there had been when it ended.
    pub choices: u64,
    /// On disk and waiting for its turn to be processed.
    pub ready: Option<Speech>,
    /// Transcribed and cleaned, waiting to be delivered.
    pub prepared: Option<Box<Prepared>>,
    /// Set once a new recording is handed on, and never for one from history: the id, and
    /// whether it is long enough to offer an undo.
    pub handed_on: Option<(DictationId, bool)>,
    /// The id of one from history.
    pub from_history: Option<DictationId>,
}

impl Dictation {
    pub fn new(run: u64) -> Self {
        Self {
            run,
            phase: Phase::Idle,
            gate: Arc::default(),
            capture: None,
            tapped: false,
            settings: None,
            detect: true,
            choices: 0,
            ready: None,
            prepared: None,
            handed_on: None,
            from_history: None,
        }
    }

    /// The id it can be deleted by, once it is in history.
    fn id(&self) -> Option<&DictationId> {
        let new = self.handed_on.as_ref().map(|(id, _)| id);
        new.or(self.from_history.as_ref())
    }

    pub fn is_recording(&self) -> bool {
        matches!(self.phase, Phase::Arming | Phase::Listening)
    }
}

impl Core {
    pub fn dictation(&mut self, run: u64) -> Option<&mut Dictation> {
        self.dictations.iter_mut().find(|d| d.run == run)
    }

    pub fn recording(&self) -> Option<&Dictation> {
        self.dictations.iter().find(|d| d.is_recording())
    }

    pub fn recording_run(&self) -> Option<u64> {
        self.recording().map(|d| d.run)
    }

    /// Finished recordings that are not delivered yet.
    pub fn waiting(&self) -> usize {
        self.dictations.iter().filter(|d| !d.is_recording()).count()
    }

    /// Says so on the bar when no more can wait.
    pub fn room(&mut self) -> Result<()> {
        // A recording under way will wait too.
        if self.dictations.len() < limits::MAX_WAITING {
            return Ok(());
        }
        self.show(BarState::Busy);
        Err(ErrorCode::Busy.into())
    }

    pub fn step(&mut self, run: u64, input: SessionInput) -> bool {
        let Some(dictation) = self.dictation(run) else {
            return false;
        };
        let Some(next) = dictation.phase.next(input) else {
            return false;
        };
        dictation.phase = next;
        #[cfg(test)]
        if run == self.run {
            self.newest = next;
        }
        true
    }

    pub fn remove(&mut self, run: u64) {
        self.dictations.retain(|d| d.run != run);
    }

    pub fn fail(&mut self, run: u64, code: ErrorCode, id: Option<DictationId>) {
        let recording = self.dictation(run).is_some_and(|d| d.capture.is_some());
        let tapped = self.dictation(run).is_some_and(|d| d.tapped);
        if !self.step(run, SessionInput::Fail(code)) {
            return;
        }
        if recording {
            self.release_if_open_for(run);
        }
        self.remove(run);
        if tapped && code == ErrorCode::NoSpeech && self.tapped_for_nothing() {
            return;
        }
        let state = self.failure_state(code, id);
        self.announce(state);
    }

    pub fn saved(&mut self, run: u64, speech: Speech) {
        if !self.step(run, SessionInput::AudioSaved) {
            return;
        }
        if let Some(dictation) = self.dictation(run) {
            dictation.ready = Some(speech);
        }
    }

    pub fn done(&mut self, run: u64) {
        if self.processing == Some(run) {
            self.processing = None;
        }
        self.recovery_done(run);
    }

    pub fn engine_cancelled(&mut self) {
        self.cancelling = false;
    }

    /// Starts whatever can start now. Called after every change.
    pub fn advance(&mut self) {
        self.deliver_next();
        self.process_next();
        self.recover_next();
    }

    /// Only the oldest is delivered, and not into keys the user holds or is tapping.
    fn deliver_next(&mut self) {
        let key_held = self
            .recording()
            .and_then(|d| d.capture.as_ref())
            .is_some_and(|c| matches!(c.holder, Holder::Key { .. } | Holder::Tapped));
        let Some(dictation) = self.dictations.first_mut() else {
            return;
        };
        let waits = dictation
            .prepared
            .as_ref()
            .is_some_and(|p| key_held && p.copy.is_none());
        if waits {
            return;
        }
        let Some(prepared) = dictation.prepared.take() else {
            return;
        };
        let (run, gate) = (dictation.run, Arc::clone(&dictation.gate));
        // The language no longer matters, and delivery reads no setting.
        let pipeline = self.pipeline(run, gate, self.settings.clone(), false);
        self.step(run, SessionInput::Cleaned);
        self.runtime
            .work(Box::new(move || pipeline.deliver(*prepared)));
    }

    /// Transcribes the oldest one that has not been, if it is on disk and the engine is free.
    fn process_next(&mut self) {
        let is_ready = self.dictations.iter().any(|d| d.ready.is_some());
        if is_ready && self.recovered.is_at_work() {
            self.give_way();
        }
        // A cancel still on its way could hit the next one.
        if self.processing.is_some() || self.cancelling {
            return;
        }
        let next = self
            .dictations
            .iter_mut()
            .find(|d| d.prepared.is_none() && d.phase != Phase::Delivering);
        let Some(dictation) = next else { return };
        if dictation.ready.is_none() {
            return;
        }
        let (Some(speech), Some(settings)) = (dictation.ready.take(), dictation.settings.take())
        else {
            return;
        };
        let (run, gate) = (dictation.run, Arc::clone(&dictation.gate));
        let detect = dictation.detect;
        self.processing = Some(run);
        let pipeline = self.pipeline(run, gate, settings, detect);
        self.runtime
            .work(Box::new(move || pipeline.prepare(speech)));
    }

    pub fn pipeline(
        &self,
        run: u64,
        gate: Arc<Gate>,
        settings: Settings,
        detect: bool,
    ) -> Pipeline {
        Pipeline {
            services: self.services.clone(),
            settings,
            detect,
            run,
            gate,
            inbox: self.inbox.clone(),
        }
    }

    /// The recording under way, or else the newest one being processed.
    pub fn cancel(&mut self) {
        let newest = self.recording_run();
        let Some(run) = newest.or_else(|| self.dictations.last().map(|d| d.run)) else {
            return;
        };
        if self.call_off(run, false) {
            self.show_current();
        }
    }

    /// History deletes this one, or all of them: what of it is being processed is not
    /// delivered. A recording under way is not in history yet and goes on.
    pub fn forget(&mut self, only: Option<&DictationId>) {
        self.call_off_recovery(|id| only.is_none_or(|only| only == id));
        let gone: Vec<u64> = self
            .dictations
            .iter()
            .filter(|d| !d.is_recording() && only.is_none_or(|id| d.id() == Some(id)))
            .map(|d| d.run)
            .collect();
        for run in gone {
            self.call_off(run, true);
        }
        if matches!(&self.held, Some(
            BarState::Copied { id, .. } | BarState::Failed { id: Some(id), .. }
        ) if only.is_none_or(|only| only == id))
        {
            self.held = None;
        }
        if self.bar == BarState::Working {
            self.show_current();
        }
    }

    /// False when its text is already being delivered. With `deleted`, history sees to what is
    /// on disk.
    fn call_off(&mut self, run: u64, deleted: bool) -> bool {
        let Some(dictation) = self.dictation(run) else {
            return false;
        };
        let phase = dictation.phase;
        let Some(saved) = dictation.gate.cancel() else {
            return false;
        };
        let gate = Arc::clone(&dictation.gate);
        let capture = dictation.capture.take();
        let handed_on = dictation.handed_on.clone();

        if let Some(capture) = capture {
            self.release_if_open_for(run);
            if phase == Phase::Arming || deleted {
                self.drop_spool(capture.id().clone());
            } else {
                // The save job sees the cancel and deletes what it wrote.
                self.save(run, gate, capture.into_recording());
            }
        } else if saved
            && !deleted
            && let Some((id, long)) = handed_on
        {
            let (services, inbox) = (self.services.clone(), self.inbox.clone());
            self.runtime
                .disk(Box::new(move || save::delete(&services, id, long, &inbox)));
        }
        if phase == Phase::Transcribing && self.processing == Some(run) {
            let transcriber = Arc::clone(&self.services.transcriber);
            let returns = CancelReturns(self.inbox.clone());
            self.cancelling = true;
            self.runtime.work(Box::new(move || {
                transcriber.cancel();
                drop(returns);
            }));
        }
        self.step(run, SessionInput::Cancel);
        self.remove(run);
        true
    }

    pub fn save(&mut self, run: u64, gate: Arc<Gate>, recording: Recording) {
        let (services, inbox) = (self.services.clone(), self.inbox.clone());
        let retention = self.settings.retention_days;
        self.runtime.disk(Box::new(move || {
            save::save(&services, recording, retention, &gate, run, &inbox);
        }));
    }

    pub fn drop_spool(&mut self, id: DictationId) {
        let services = self.services.clone();
        self.runtime
            .disk(Box::new(move || save::drop_spool(&services, &id)));
    }

    /// Takes a cancel back on disk at once, before the clean-up erases the recording, and
    /// queues it. One with no room to wait is then in history, to be retried.
    pub fn restore(&mut self, id: DictationId) -> Result<()> {
        let queued = self.queue_saved(id.clone(), None);
        let run = queued.is_ok().then_some(self.run);
        // Held back until it is on disk again.
        let turn = run.and_then(|run| Some((run, self.dictation(run)?.ready.take()?)));
        let (services, inbox) = (self.services.clone(), self.inbox.clone());
        self.runtime.disk(Box::new(move || {
            save::restore(&services, &id, turn, &inbox)
        }));
        queued
    }

    /// Queues a saved recording. It goes before the one being recorded, which was not spoken
    /// yet when this was asked for.
    pub fn queue_saved(&mut self, id: DictationId, language: Option<LanguageTag>) -> Result<()> {
        self.room()?;
        self.call_off_recovery(|old| *old == id);
        if matches!(&self.held, Some(
            BarState::Copied { id: held, .. } | BarState::Failed { id: Some(held), .. }
        ) if *held == id)
        {
            self.held = None;
        }
        self.run += 1;
        let mut settings = self.settings.clone();
        if let Some(language) = language {
            settings.dictation_languages = vec![language];
        }
        let mut dictation = Dictation::new(self.run);
        dictation.settings = Some(settings);
        dictation.choices = self.choices;
        let taken = id.clone();
        dictation.from_history = Some(id.clone());
        dictation.ready = Some(Speech::Stored { id });
        let recording = self.dictations.iter().position(Dictation::is_recording);
        let place = recording.unwrap_or(self.dictations.len());
        self.dictations.insert(place, dictation);
        self.step(self.run, SessionInput::Retry);
        // Its own offer has been taken up.
        if matches!(&self.bar, BarState::Cancelled { id } if *id == taken) {
            self.show(BarState::Working);
        } else {
            self.announce(BarState::Working);
        }
        Ok(())
    }
}
