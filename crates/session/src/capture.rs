//! From key-down until the recording is handed on.

use std::sync::{Arc, PoisonError};

use loosetype_contracts::*;

use crate::core::Core;
use crate::lookups;
use crate::message::Msg;
use crate::queue::Dictation;
use crate::save::Recording;

/// The microphone and the field must be ready within this.
pub(crate) const ARMING_DEADLINE_MS: u64 = 5_000;
/// A microphone that has not ended this long after the stop is closed.
pub(crate) const FINISHING_DEADLINE_MS: u64 = limits::TAIL_MS as u64 + 1_000;
/// How often the field is checked for a password field while listening.
pub(crate) const LOOK_EVERY_MS: u64 = 250;
/// A lone modifier makes no sound for this long. Most shortcuts are over by then, and a later
/// sound would come in the middle of a sentence.
pub(crate) const QUIET_MS: u64 = 300;
/// A level above this is sound.
const SOUND_LEVEL: f32 = 0.02;
const MAX_SAMPLES: usize = ((limits::MAX_DICTATION_MS + limits::TAIL_MS) / 1_000 + 1) as usize
    * limits::SAMPLE_RATE as usize;

/// What ends the recording.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holder {
    /// The release of the key. A short first press becomes `Tapped`, a short second one `Nobody`.
    Key { second: bool },
    /// The second press of a double tap has to come soon, or this was a single one.
    Tapped,
    /// The release of the pointer.
    Bar,
    /// Another press or the stop button.
    Nobody,
}

/// A recording under way.
pub(crate) struct Capture {
    pub holder: Holder,
    /// When the key last went down, for a dictation the key began.
    pub pressed_at: Option<u64>,
    /// No sound until this has passed, see `cue_started`.
    pub quiet_until: Option<u64>,
    /// Whether the started sound was played.
    pub sounded: bool,
    id: DictationId,
    started_at: i64,
    /// When the current phase of the recording began.
    since: u64,
    samples: Vec<f32>,
    device: Option<DeviceId>,
    target: Option<Target>,
    context: Option<ContextResult>,
    error: Option<ErrorCode>,
    copy: Option<CopyReason>,
    looking: bool,
    looked_at: u64,
    /// How many samples there were at the last look that found no password field.
    clear: usize,
    /// How many samples are on their way to the spool.
    spooled: usize,
    spooled_at: u64,
    sound_at: u64,
    microphone_name: Option<Private<String>>,
    asked_name: bool,
    hint: Option<ListeningHint>,
    /// Shown until then, see `hint`.
    pub help: Option<(Hint, u64)>,
}

impl Capture {
    fn new(holder: Holder, pressed_at: Option<u64>, started_at: i64, now: u64) -> Self {
        Self {
            holder,
            pressed_at,
            quiet_until: None,
            sounded: false,
            id: DictationId::generate(),
            started_at,
            since: now,
            samples: Vec::new(),
            device: None,
            target: None,
            context: None,
            error: None,
            copy: None,
            looking: false,
            looked_at: now,
            clear: 0,
            spooled: 0,
            spooled_at: now,
            sound_at: now,
            microphone_name: None,
            asked_name: false,
            hint: None,
            help: None,
        }
    }

    pub fn id(&self) -> &DictationId {
        &self.id
    }

    fn new_dictation(&self) -> NewDictation {
        let target = self.target.as_ref();
        NewDictation {
            id: self.id.clone(),
            started_at: self.started_at,
            app_id: target.and_then(|t| t.app_id.clone()),
            app_name: target.and_then(|t| t.app_name.clone()),
            error: self.error,
        }
    }

    pub fn into_recording(self: Box<Self>) -> Recording {
        Recording {
            new: self.new_dictation(),
            samples: self.samples,
            context: self.context.unwrap_or(ContextResult::TimedOut),
            target: self.target.unwrap_or_default(),
            copy: self.copy,
            stored: true,
        }
    }
}

impl Core {
    pub fn begin(&mut self, holder: Holder, pressed_at: Option<u64>) {
        self.run += 1;
        let run = self.run;
        self.microphone_run = run;
        self.unstarted = None;
        let now = self.now();
        let started_at = self.services.clock.now_ms();
        let mut dictation = Dictation::new(run);
        let mut capture = Capture::new(holder, pressed_at, started_at, now);
        if self.settings.shortcut.is_modifiers_only() {
            capture.quiet_until = pressed_at.map(|at| at + QUIET_MS);
        }
        dictation.capture = Some(Box::new(capture));
        self.dictations.push(dictation);
        self.step(run, SessionInput::Start);

        // First, so that no word is lost.
        let (audio, inbox) = (Arc::clone(&self.audio), self.inbox.clone());
        let config = CaptureConfig {
            device: self.settings.microphone.clone(),
            ..CaptureConfig::default()
        };
        self.runtime.microphone(Box::new(move || {
            let opened = audio
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .start(&config);
            let _ = inbox.send(Msg::Microphone { run, opened });
        }));

        let (services, inbox) = (self.services.clone(), self.inbox.clone());
        let read_nearby = self.settings.read_nearby_text;
        self.runtime.work(Box::new(move || {
            lookups::field(&services, read_nearby, run, &inbox);
        }));
        self.warm_engine(run);
    }

    fn warm_engine(&mut self, run: u64) {
        let (services, inbox) = (self.services.clone(), self.inbox.clone());
        let settings = self.settings.clone();
        self.runtime.work(Box::new(move || {
            lookups::engine(&services, &settings, run, &inbox);
        }));
    }

    /// A new language while talking: the bar names it and its pack starts to load.
    pub fn settings_changed(&mut self, settings: Settings) {
        let (language, press_mode) = (self.language(), self.settings.press_mode);
        self.settings = settings;
        if self.settings.press_mode != press_mode {
            self.press_mode_changed();
        }
        if self.language() == language {
            return;
        }
        let Some(run) = self.recording_run() else {
            return;
        };
        if let Some(state) = self.listening_state() {
            self.show(state);
        }
        self.warm_engine(run);
    }

    pub fn stop(&mut self, reason: StopReason) {
        let Some(dictation) = self.recording() else {
            return;
        };
        let (run, arming) = (dictation.run, dictation.phase == Phase::Arming);
        let holder = dictation.capture.as_ref().map(|c| c.holder);
        let tapped = reason == StopReason::KeyUp && holder == Some(Holder::Tapped);
        let now = self.now();
        let settings = self.settings.clone();
        self.step(run, SessionInput::Stop(reason));
        if arming {
            self.remove(run);
            self.release_if_open_for(run);
            match reason {
                StopReason::PasswordField => self.show(BarState::PasswordField),
                StopReason::KeyUp if tapped => {
                    self.unstarted = Some(run);
                    self.tapped_for_nothing();
                }
                // The user ended it, and must not think that it heard them.
                StopReason::KeyUp
                | StopReason::KeyFoundUp
                | StopReason::PressedAgain
                | StopReason::Button => {
                    self.unstarted = Some(run);
                    self.show(BarState::MicrophoneStarting);
                }
                _ => self.show_current(),
            }
            return;
        }
        // A choice by hand holds for the dictation that follows it.
        let (detect, choices) = (!std::mem::take(&mut self.chosen), self.choices);
        let Some(dictation) = self.dictation(run) else {
            return;
        };
        dictation.tapped = tapped;
        dictation.settings = Some(settings);
        dictation.detect = detect;
        dictation.choices = choices;
        let Some(capture) = dictation.capture.as_mut() else {
            return;
        };
        capture.since = now;
        if reason == StopReason::MicrophoneLost {
            capture.error = Some(ErrorCode::MicrophoneLost);
        }
        self.show_current();
        if reason == StopReason::PasswordField {
            self.close_for_password(run);
        } else {
            self.stop_microphone();
        }
    }

    /// The tail is not recorded: it would come from the password field.
    fn close_for_password(&mut self, run: u64) {
        let Some(capture) = self.capture(run) else {
            return;
        };
        capture.samples.truncate(capture.clear);
        capture.copy = Some(CopyReason::PasswordField);
        self.release_if_open_for(run);
        self.submit(run);
    }

    pub fn opened(&mut self, run: u64, opened: Result<Receiver<AudioEvent>>) {
        // One given up is still listened to, for why it did not open.
        if self.capture(run).is_none() && self.unstarted != Some(run) {
            return;
        }
        match opened {
            Ok(events) => self.runtime.listen(run, events),
            Err(error) => self.did_not_open(run, error.code),
        }
    }

    fn did_not_open(&mut self, run: u64, code: ErrorCode) {
        tracing::warn!(%code, "microphone did not open");
        if self
            .unstarted
            .take_if(|given_up| *given_up == run)
            .is_some()
        {
            let state = self.failure_state(code, None);
            self.announce(state);
        } else {
            self.fail(run, code, None);
        }
    }

    pub fn heard(&mut self, run: u64, event: AudioEvent) {
        let now = self.now();
        let listening = self
            .dictation(run)
            .is_some_and(|d| d.phase == Phase::Listening);
        match event {
            AudioEvent::Ended { reason, .. } => self.ended(run, reason),
            AudioEvent::Failed { code } => self.did_not_open(run, code),
            AudioEvent::Started { device } => {
                if let Some(capture) = self.capture(run) {
                    capture.device = Some(device);
                    self.ready(run);
                }
            }
            AudioEvent::Frame(frame) => {
                if let Some(capture) = self.capture(run) {
                    let room = MAX_SAMPLES - capture.samples.len();
                    let frame = frame.expose();
                    capture
                        .samples
                        .extend_from_slice(&frame[..frame.len().min(room)]);
                }
            }
            AudioEvent::Level(level) => {
                if listening && let Some(capture) = self.capture(run) {
                    if level > SOUND_LEVEL {
                        capture.sound_at = now;
                    }
                    let percent = (level.clamp(0.0, 1.0) * 100.0) as u8;
                    self.emit(AppEvent::Level { percent });
                }
            }
            AudioEvent::Gap { ms } => tracing::warn!(ms, "gap in the recording"),
        }
    }

    pub fn ended(&mut self, run: u64, reason: EndReason) {
        if self.capture(run).is_none() {
            return;
        }
        if matches!(
            reason,
            EndReason::DeviceLost | EndReason::Stalled | EndReason::Sleep
        ) {
            self.release_if_open_for(run);
        }
        let stop = match reason {
            EndReason::Stopped => StopReason::Button,
            EndReason::LimitReached => StopReason::TimeLimit,
            EndReason::DeviceLost | EndReason::Stalled => StopReason::MicrophoneLost,
            EndReason::Sleep => StopReason::Sleep,
        };
        // An earlier recording ending its tail must not stop the one being made now.
        if self.recording_run() == Some(run) {
            if stop == StopReason::MicrophoneLost
                && self
                    .dictation(run)
                    .is_some_and(|d| d.phase == Phase::Arming)
            {
                self.fail(run, ErrorCode::MicrophoneLost, None);
                return;
            }
            self.stop(stop);
        }
        self.submit(run);
    }

    pub fn field(&mut self, run: u64, target: Target) {
        let refused = target.refuses_listening().is_some();
        let Some(capture) = self.capture(run) else {
            return;
        };
        capture.target = Some(target);
        if !refused {
            self.ready(run);
        } else if self.recording_run() == Some(run) {
            self.stop(StopReason::PasswordField);
        }
    }

    pub fn context(&mut self, run: u64, context: ContextResult) {
        if let Some(capture) = self.capture(run) {
            capture.context = Some(context);
        }
    }

    pub fn no_language(&mut self, run: u64, language: LanguageTag) {
        if self.recording_run() != Some(run) || self.language() != language {
            return;
        }
        // Once the user is talking, the recording is worth keeping for a retry.
        if self
            .dictation(run)
            .is_some_and(|d| d.phase == Phase::Arming)
        {
            self.fail(run, ErrorCode::LanguageMissing, None);
        } else {
            self.show(BarState::LanguageMissing { language });
        }
    }

    pub fn looked(&mut self, run: u64, target: &Target, samples: usize) {
        let Some(capture) = self.capture(run) else {
            return;
        };
        capture.looking = false;
        if target.refuses_listening().is_none() {
            capture.clear = samples;
        } else if self.recording_run() == Some(run) {
            self.stop(StopReason::PasswordField);
        } else {
            self.close_for_password(run);
        }
    }

    pub fn named(&mut self, run: u64, name: Private<String>) {
        if let Some(capture) = self.capture(run) {
            capture.microphone_name = Some(name);
        }
    }

    /// Closes recordings whose last event did not come.
    pub fn tick_finishing(&mut self, now: u64) {
        let late: Vec<u64> = self
            .dictations
            .iter()
            .filter(|d| d.phase == Phase::Finishing)
            .filter(|d| {
                d.capture
                    .as_ref()
                    .is_some_and(|c| now.saturating_sub(c.since) >= FINISHING_DEADLINE_MS)
            })
            .map(|d| d.run)
            .collect();
        for run in late {
            self.release_if_open_for(run);
            self.submit(run);
        }
    }

    pub fn tick_recording(&mut self, now: u64) {
        let Some(run) = self.recording_run() else {
            return;
        };
        let Some(dictation) = self.dictation(run) else {
            return;
        };
        let phase = dictation.phase;
        let Some(capture) = &dictation.capture else {
            return;
        };
        let (holder, elapsed) = (capture.holder, now.saturating_sub(capture.since));
        if phase == Phase::Arming && elapsed >= ARMING_DEADLINE_MS {
            self.fail(run, ErrorCode::MicrophoneBusy, None);
        } else if matches!(holder, Holder::Key { .. }) && self.key_is_up() {
            self.released(now, StopReason::KeyFoundUp);
        } else if holder == Holder::Tapped && !self.is_tap(now) {
            self.stop(StopReason::KeyUp);
        } else if phase == Phase::Listening {
            if elapsed >= u64::from(limits::MAX_DICTATION_MS) {
                self.stop(StopReason::TimeLimit);
            } else {
                self.cue_started(run, now);
                self.look(run, now);
                self.spool(run, now);
                self.hint(run, now);
            }
        }
    }

    /// Everything not on its way to the spool yet. The field is looked at once more first: what
    /// no look found clear is left out if a password field has focus by now.
    pub fn spool_rest(&mut self, run: u64) {
        let Some(capture) = self.capture(run) else {
            return;
        };
        let new = capture.new_dictation();
        let (spooled, clear) = (capture.spooled, capture.clear);
        let rest = Private::new(capture.samples.split_off(spooled));
        let services = self.services.clone();
        self.runtime.disk(Box::new(move || {
            let refused = services.probe.snapshot().refuses_listening().is_some();
            let rest = rest.expose();
            let end = if refused { clear - spooled } else { rest.len() };
            if end > 0
                && let Err(error) = services.store.spool(&new, &rest[..end])
            {
                tracing::warn!(code = %error.code, "recording not spooled");
            }
        }));
    }

    fn key_is_up(&self) -> bool {
        // Never waits: a busy source is asked again at the next tick.
        let Ok(hotkeys) = self.hotkeys.try_lock() else {
            return false;
        };
        hotkeys.poll_down(BindingId::Dictate) == Some(false)
    }

    fn look(&mut self, run: u64, now: u64) {
        let Some(capture) = self.capture(run) else {
            return;
        };
        if capture.looking || now.saturating_sub(capture.looked_at) < LOOK_EVERY_MS {
            return;
        }
        capture.looking = true;
        capture.looked_at = now;
        let samples = capture.samples.len();
        let (services, inbox) = (self.services.clone(), self.inbox.clone());
        self.runtime.work(Box::new(move || {
            lookups::look(&services, run, samples, &inbox);
        }));
    }

    /// Only what a later look found clear of password fields goes to disk.
    fn spool(&mut self, run: u64, now: u64) {
        let Some(capture) = self.capture(run) else {
            return;
        };
        if now.saturating_sub(capture.spooled_at) < u64::from(limits::SPOOL_EVERY_MS)
            || capture.clear <= capture.spooled
        {
            return;
        }
        let new = capture.new_dictation();
        let chunk = Private::new(capture.samples[capture.spooled..capture.clear].to_vec());
        capture.spooled = capture.clear;
        capture.spooled_at = now;
        let store = Arc::clone(&self.services.store);
        self.runtime.disk(Box::new(move || {
            if let Err(error) = store.spool(&new, chunk.expose()) {
                tracing::warn!(code = %error.code, "recording not spooled");
            }
        }));
    }

    pub fn hint(&mut self, run: u64, now: u64) {
        let almost = u64::from(limits::MAX_DICTATION_MS - limits::TIME_WARNING_MS);
        let Some(capture) = self.capture(run) else {
            return;
        };
        let silent = now.saturating_sub(capture.sound_at) >= u64::from(limits::NO_SOUND_HINT_MS);
        let mut ask = None;
        let hint = if now.saturating_sub(capture.since) >= almost {
            Some(ListeningHint::TimeAlmostUp)
        } else if let Some((hint, _)) = capture.help.filter(|(_, until)| now < *until) {
            Some(ListeningHint::Help { hint })
        } else if !silent {
            None
        } else if let Some(microphone) = capture.microphone_name.clone() {
            Some(ListeningHint::NoSound { microphone })
        } else {
            if !capture.asked_name {
                capture.asked_name = true;
                ask = capture.device.clone();
            }
            None
        };
        let changed = capture.hint != hint;
        capture.hint = hint;
        if let Some(device) = ask {
            self.ask_name(run, device);
        }
        if changed && matches!(self.bar, BarState::Listening { .. }) {
            self.show_current();
        }
    }

    fn ask_name(&mut self, run: u64, device: DeviceId) {
        let inbox = self.inbox.clone();
        self.microphone(move |audio| {
            let devices = audio.devices().unwrap_or_default();
            let found = devices.into_iter().find(|d| d.id == device);
            let name = found.map(|d| d.name).unwrap_or_default();
            let _ = inbox.send(Msg::MicrophoneName { run, name });
        });
    }

    pub fn listening_state(&self) -> Option<BarState> {
        let dictation = self.recording()?;
        if dictation.phase != Phase::Listening {
            return None;
        }
        let capture = dictation.capture.as_ref()?;
        Some(BarState::Listening {
            language: self.language(),
            press_to_stop: capture.holder == Holder::Nobody,
            hint: capture.hint.clone(),
        })
    }

    pub fn capture(&mut self, run: u64) -> Option<&mut Capture> {
        self.dictation(run)?.capture.as_deref_mut()
    }

    fn microphone(&mut self, call: impl FnOnce(&mut dyn AudioSource) + Send + 'static) {
        let audio = Arc::clone(&self.audio);
        self.runtime.microphone(Box::new(move || {
            let mut audio = audio.lock().unwrap_or_else(PoisonError::into_inner);
            call(&mut **audio);
        }));
    }

    /// The tail still arrives, then the last event.
    pub fn stop_microphone(&mut self) {
        self.microphone(|audio| audio.stop());
    }

    /// Drops what was not delivered yet and closes it.
    pub fn release_microphone(&mut self) {
        self.microphone(|audio| audio.abort());
    }

    /// Nothing, if a later recording has the microphone by now.
    pub fn release_if_open_for(&mut self, run: u64) {
        if self.microphone_run == run {
            self.release_microphone();
        }
    }

    /// Listening starts when real samples arrived and the field is not a password field.
    fn ready(&mut self, run: u64) {
        let now = self.now();
        let complete = self
            .capture(run)
            .is_some_and(|c| c.device.is_some() && c.target.is_some());
        if !complete || !self.step(run, SessionInput::Ready) {
            return;
        }
        if let Some(capture) = self.capture(run) {
            capture.since = now;
            capture.looked_at = now;
            capture.spooled_at = now;
            capture.sound_at = now;
        }
        if let Some(state) = self.listening_state() {
            self.show(state);
        }
        self.cue_started(run, now);
    }

    /// Hands the recording on to be saved. The phase stays until it is on disk.
    fn submit(&mut self, run: u64) {
        let Some(dictation) = self.dictation(run) else {
            return;
        };
        if dictation.phase != Phase::Finishing {
            return;
        }
        let Some(capture) = dictation.capture.take() else {
            return;
        };
        // Silent for a password field, and while a later recording has the microphone.
        if capture.sounded && capture.copy.is_none() && self.microphone_run == run {
            self.play(Cue::Stopped);
        }
        if capture.samples.is_empty() {
            let code = if capture.copy.is_some() {
                ErrorCode::PasswordField
            } else {
                ErrorCode::NoSpeech
            };
            self.drop_spool(capture.id().clone());
            self.fail(run, code, None);
            return;
        }
        let long = Recording::is_long(capture.samples.len());
        let Some(dictation) = self.dictation(run) else {
            return;
        };
        dictation.handed_on = Some((capture.id().clone(), long));
        let gate = Arc::clone(&dictation.gate);
        self.save(run, gate, capture.into_recording());
    }
}
