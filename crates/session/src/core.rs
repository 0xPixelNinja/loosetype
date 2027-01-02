//! The state of the session and what it shows. Only its own thread touches it.

use std::sync::{Arc, Mutex};

use loosetype_contracts::*;

use crate::message::{Msg, Step};
use crate::queue::Dictation;
use crate::runtime::Runtime;
use crate::{Devices, Services};

pub(crate) struct Core {
    pub services: Services,
    pub hotkeys: Arc<Mutex<Box<dyn HotkeySource>>>,
    pub audio: Arc<Mutex<Box<dyn AudioSource>>>,
    pub runtime: Box<dyn Runtime>,
    pub inbox: Sender<Msg>,
    events: Sender<AppEvent>,
    pub settings: Settings,
    pub bar: BarState,
    /// When the message on the bar has been shown long enough.
    bar_until: Option<u64>,
    /// News of an earlier dictation that came while the user was talking.
    pub held: Option<BarState>,
    /// The user chose the language by hand and no dictation has ended since.
    pub chosen: bool,
    /// Goes up with each such choice.
    pub choices: u64,
    /// Goes up with each dictation.
    pub run: u64,
    /// The dictation the microphone was last opened for.
    pub microphone_run: u64,
    /// One given up while the microphone was still opening, which may yet fail.
    pub unstarted: Option<u64>,
    /// Where the newest dictation is, also after it is gone from the list.
    #[cfg(test)]
    pub newest: Phase,
    /// Under way, in the order they were spoken. Only the last can still be recording.
    pub dictations: Vec<Dictation>,
    /// The one being processed, also if it was cancelled and its job is not over.
    pub processing: Option<u64>,
    /// A call that cancels the engine has not returned.
    pub cancelling: bool,
    /// What the keys were last told about recording.
    keys_told: bool,
}

impl Core {
    pub fn new(
        devices: Devices,
        services: Services,
        runtime: Box<dyn Runtime>,
        inbox: Sender<Msg>,
        events: Sender<AppEvent>,
        keys: Sender<HotkeyEvent>,
    ) -> Result<Self> {
        let settings = services.store.settings()?;
        keep_unfinished(services.store.as_ref());
        devices
            .hotkeys
            .lock()
            .map_err(|_| ErrorCode::Internal)?
            .listen(keys)?;
        Ok(Self {
            services,
            hotkeys: devices.hotkeys,
            audio: Arc::new(Mutex::new(devices.audio)),
            runtime,
            inbox,
            events,
            settings,
            bar: BarState::Idle,
            bar_until: None,
            held: None,
            chosen: false,
            choices: 0,
            run: 0,
            microphone_run: 0,
            unstarted: None,
            #[cfg(test)]
            newest: Phase::Idle,
            dictations: Vec::new(),
            processing: None,
            cancelling: false,
            keys_told: false,
        })
    }

    pub fn handle(&mut self, message: Msg) {
        match message {
            Msg::Key(event) => self.key(event),
            Msg::Command(command, reply) => {
                let _ = reply.send(self.command(command));
            }
            Msg::BarState(reply) => {
                let _ = reply.send(self.bar.clone());
            }
            Msg::Busy(reply) => {
                let _ = reply.send(!self.dictations.is_empty());
            }
            Msg::Settings(settings) => self.settings_changed(settings),
            Msg::LanguageChosen => {
                self.chosen = true;
                self.choices += 1;
            }
            Msg::Heard { run, language } => self.heard_in(run, &language),
            Msg::Microphone { run, opened } => self.opened(run, opened),
            Msg::Audio { run, event } => self.heard(run, event),
            Msg::AudioClosed { run } => self.ended(run, EndReason::DeviceLost),
            Msg::MicrophoneName { run, name } => self.named(run, name),
            Msg::Field { run, target } => self.field(run, target),
            Msg::Context { run, context } => self.context(run, context),
            Msg::NoLanguage { run, language } => self.no_language(run, language),
            Msg::Look {
                run,
                target,
                samples,
            } => self.looked(run, &target, samples),
            Msg::Saved { run, speech } => self.saved(run, speech),
            Msg::Restored { run, speech } => {
                if let Some(dictation) = self.dictation(run) {
                    dictation.ready = Some(speech);
                }
            }
            Msg::CancelKept { id } => self.announce(BarState::Cancelled { id }),
            Msg::Progress { run, step } => self.progress(run, step),
            Msg::Done { run } => self.done(run),
            Msg::EngineCancelled => self.engine_cancelled(),
            Msg::HistoryChanged => self.emit(AppEvent::HistoryChanged),
            // The loop hands this one to `quit`.
            Msg::Shutdown => {}
        }
    }

    /// Looks at what no event announces.
    pub fn tick(&mut self) {
        let now = self.now();
        if self.bar_until.is_some_and(|until| now >= until) {
            self.show_current();
        }
        self.tick_recording(now);
        self.tick_finishing(now);
        self.advance();
        self.tell_keys();
    }

    /// Whether anything can change without a message.
    pub fn needs_ticks(&self) -> bool {
        !self.dictations.is_empty()
            || self.bar_until.is_some()
            || self.keys_told != self.recording().is_some()
    }

    fn tell_keys(&mut self) {
        let recording = self.recording().is_some();
        if recording == self.keys_told {
            return;
        }
        // Never waits: a busy source is told at the next tick.
        if let Ok(mut hotkeys) = self.hotkeys.try_lock() {
            hotkeys.set_recording(recording);
            self.keys_told = recording;
        }
    }

    pub fn now(&self) -> u64 {
        self.services.clock.mono_ms()
    }

    pub fn emit(&self, event: AppEvent) {
        let _ = self.events.send(event);
    }

    pub fn show(&mut self, state: BarState) {
        let now = self.now();
        self.bar_until = state.shown_ms().map(|ms| now + u64::from(ms));
        if self.bar != state {
            self.bar = state.clone();
            self.emit(AppEvent::Bar { state });
        }
    }

    /// What the bar shows when it has no message.
    pub fn show_current(&mut self) {
        let state = if let Some(listening) = self.listening_state() {
            listening
        } else if let Some(held) = self.held.take() {
            held
        } else if self.waiting() > 0 {
            BarState::Working
        } else {
            BarState::Idle
        };
        self.show(state);
    }

    /// A message about an earlier dictation. While the user talks, the bar stays theirs, and an
    /// offer to undo stays for its time, as nothing else offers it: what they may have to act on
    /// waits, and a plain success is dropped.
    pub fn announce(&mut self, state: BarState) {
        let offered = matches!(self.bar, BarState::Cancelled { .. })
            && !matches!(state, BarState::Cancelled { .. });
        if self.listening_state().is_none() && !offered {
            self.show(state);
        } else if matches!(
            state,
            BarState::Copied { .. }
                | BarState::Failed { .. }
                | BarState::NoMicrophone
                | BarState::LanguageMissing { .. }
                | BarState::PasswordField
        ) {
            self.held = Some(state);
        }
    }

    pub fn failure_state(&self, code: ErrorCode, id: Option<DictationId>) -> BarState {
        match code {
            ErrorCode::MicrophoneMissing => BarState::NoMicrophone,
            ErrorCode::LanguageMissing if id.is_none() => BarState::LanguageMissing {
                language: self.language(),
            },
            ErrorCode::PasswordField => BarState::PasswordField,
            _ => BarState::Failed { id, code },
        }
    }

    /// The one the bar names: the most used, or English before any is chosen.
    pub fn language(&self) -> LanguageTag {
        let chosen = self.settings.dictation_languages.first().cloned();
        chosen.unwrap_or_else(english)
    }

    /// Not for a cancelled dictation, nor over a choice made by hand since it ended.
    fn heard_in(&mut self, run: u64, language: &LanguageTag) {
        let choices = self.choices;
        if self.dictation(run).is_some_and(|d| d.choices == choices) {
            (self.services.heard)(language);
        }
    }

    fn progress(&mut self, run: u64, step: Step) {
        match step {
            Step::Transcribed => {
                self.step(run, SessionInput::Transcribed);
            }
            Step::Cleaned(prepared) => {
                if let Some(dictation) = self.dictation(run) {
                    dictation.prepared = Some(prepared);
                }
            }
            Step::Delivered {
                id,
                delivery,
                can_use_original,
            } => {
                if self.step(run, SessionInput::Delivered) {
                    self.remove(run);
                    self.announce(BarState::after(delivery, id, can_use_original));
                }
            }
            Step::Failed { id, code } => self.fail(run, code, id),
        }
    }
}

fn english() -> LanguageTag {
    match LanguageTag::parse("en") {
        Ok(tag) => tag,
        Err(_) => unreachable!("`en` is a language tag"),
    }
}

/// What the last run saved and never transcribed stays in history with its retry button.
fn keep_unfinished(store: &dyn Store) {
    let marked = store.unfinished().and_then(|ids| {
        ids.iter()
            .try_for_each(|id| store.save_failure(id, ErrorCode::Internal))
    });
    if let Err(error) = marked {
        tracing::warn!(code = %error.code, "unfinished recordings not marked");
    }
}
