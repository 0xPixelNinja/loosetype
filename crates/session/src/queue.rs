//! The dictations under way: their phases, their turn, cancel and the ones from history.

use std::sync::Arc;

use loosetype_contracts::*;

use crate::capture::Capture;
use crate::core::Core;
use crate::gate::Gate;
use crate::pipeline::Pipeline;
use crate::save::{self, Recording, Speech};

pub(crate) struct Dictation {
    pub run: u64,
    pub phase: Phase,
    pub gate: Arc<Gate>,
    /// Until the recording is handed on to be saved.
    pub capture: Option<Box<Capture>>,
    /// The settings from when it ended, so that the language can be changed while talking.
    pub settings: Option<Settings>,
    /// On disk and waiting for its turn to be processed.
    pub ready: Option<Speech>,
    /// Set once a new recording is handed on, and never for one from history: the id, and
    /// whether it is long enough to offer an undo.
    pub handed_on: Option<(DictationId, bool)>,
}

impl Dictation {
    pub fn new(run: u64) -> Self {
        Self {
            run,
            phase: Phase::Idle,
            gate: Arc::default(),
            capture: None,
            settings: None,
            ready: None,
            handed_on: None,
        }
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
        self.process_next();
    }

    pub fn fail(&mut self, run: u64, code: ErrorCode, id: Option<DictationId>) {
        let recording = self.dictation(run).is_some_and(|d| d.capture.is_some());
        if !self.step(run, SessionInput::Fail(code)) {
            return;
        }
        if recording {
            self.release_if_open_for(run);
        }
        self.remove(run);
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
        self.process_next();
    }

    pub fn done(&mut self, run: u64) {
        if self.processing == Some(run) {
            self.processing = None;
            self.process_next();
        }
    }

    /// Starts the oldest one, if it is ready and nothing else is being processed.
    fn process_next(&mut self) {
        if self.processing.is_some() {
            return;
        }
        let Some(dictation) = self.dictations.first_mut() else {
            return;
        };
        if dictation.ready.is_none() {
            return;
        }
        let (Some(speech), Some(settings)) = (dictation.ready.take(), dictation.settings.take())
        else {
            return;
        };
        self.processing = Some(dictation.run);
        let pipeline = Pipeline {
            services: self.services.clone(),
            settings,
            run: dictation.run,
            gate: Arc::clone(&dictation.gate),
            inbox: self.inbox.clone(),
        };
        self.runtime.work(Box::new(move || pipeline.run(speech)));
    }

    /// The recording under way, or else the newest one being processed.
    pub fn cancel(&mut self) {
        let newest = self.recording_run();
        let Some(run) = newest.or_else(|| self.dictations.last().map(|d| d.run)) else {
            return;
        };
        let Some(dictation) = self.dictation(run) else {
            return;
        };
        let phase = dictation.phase;
        let Some(saved) = dictation.gate.cancel() else {
            return;
        };
        let gate = Arc::clone(&dictation.gate);
        let capture = dictation.capture.take();
        let handed_on = dictation.handed_on.clone();

        if let Some(capture) = capture {
            self.release_if_open_for(run);
            if phase == Phase::Arming {
                self.drop_spool(capture.id().clone());
            } else {
                // The save job sees the cancel and deletes what it wrote.
                self.save(run, gate, capture.into_recording());
            }
        } else if saved && let Some((id, long)) = handed_on {
            let (services, inbox) = (self.services.clone(), self.inbox.clone());
            self.runtime
                .disk(Box::new(move || save::delete(&services, id, long, &inbox)));
        }
        if phase == Phase::Transcribing && self.processing == Some(run) {
            let transcriber = Arc::clone(&self.services.transcriber);
            self.runtime.work(Box::new(move || transcriber.cancel()));
        }
        self.step(run, SessionInput::Cancel);
        self.remove(run);
        self.show_current();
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

    /// Queues a saved recording. It goes before the one being recorded, which was not spoken
    /// yet when this was asked for.
    pub fn queue_saved(
        &mut self,
        id: DictationId,
        language: Option<LanguageTag>,
        restore: bool,
    ) -> Result<()> {
        self.room()?;
        self.run += 1;
        let mut settings = self.settings.clone();
        if let Some(language) = language {
            settings.dictation_languages = vec![language];
        }
        let mut dictation = Dictation::new(self.run);
        dictation.settings = Some(settings);
        dictation.ready = Some(Speech::Stored { id, restore });
        let recording = self.dictations.iter().position(Dictation::is_recording);
        let place = recording.unwrap_or(self.dictations.len());
        self.dictations.insert(place, dictation);
        self.step(self.run, SessionInput::Retry);
        self.announce(BarState::Working);
        self.process_next();
        Ok(())
    }
}
