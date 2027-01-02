//! Transcribe and clean, then deliver. The two are separate jobs, so that delivery can wait
//! while the engine goes on. Each is done in the order the recordings were spoken.

use std::sync::Arc;

use loosetype_contracts::*;

use crate::gate::Gate;
use crate::message::{Msg, Step};
use crate::report::Guard;
use crate::save::{self, Speech};
use crate::{Services, language, lookups};

pub(crate) struct Pipeline {
    pub services: Services,
    pub settings: Settings,
    /// Off when the user has just chosen the language by hand.
    pub detect: bool,
    pub run: u64,
    pub gate: Arc<Gate>,
    pub inbox: Sender<Msg>,
}

struct Loaded {
    id: DictationId,
    samples: Private<Vec<f32>>,
    context: ContextResult,
    target: Target,
    copy: Option<CopyReason>,
    /// Just recorded, not taken from history.
    fresh: bool,
}

/// Text ready for delivery.
pub(crate) struct Prepared {
    id: DictationId,
    /// Empty when nothing but "press enter" was said.
    text: Private<String>,
    /// Where the user began to talk.
    target: Target,
    /// Set when it is only copied, which never has to wait for the keys to be up.
    pub copy: Option<CopyReason>,
    can_use_original: bool,
    /// Press Enter once the text has arrived.
    enter: bool,
}

enum Halt {
    Cancelled,
    Failed(ErrorCode),
}

type Attempt<T> = std::result::Result<T, Halt>;

impl From<Error> for Halt {
    fn from(error: Error) -> Self {
        Self::Failed(error.code)
    }
}

/// What may be written about a recording if the job ends early.
#[derive(Default)]
struct Kept {
    id: Option<DictationId>,
    mark_failure: bool,
}

impl Pipeline {
    pub fn prepare(self, speech: Speech) {
        let _guard = Guard::new(self.run, &self.inbox, true);
        let mut kept = Kept::default();
        if let Err(Halt::Failed(code)) = self.work(speech, &mut kept) {
            tracing::warn!(%code, "dictation failed");
            if kept.mark_failure {
                self.mark(&kept, code);
            }
            self.report(Step::Failed { id: kept.id, code });
        }
    }

    fn work(&self, speech: Speech, kept: &mut Kept) -> Attempt<()> {
        let speech = self.load(speech, kept)?;
        self.alive()?;
        let settings = self.settings_for(&speech);
        self.alive()?;
        let (transcript, pack) = self.transcribe(&speech, &settings)?;
        self.report(Step::Transcribed);

        self.alive()?;
        let options = self.options(&transcript, &speech);
        let text = &self.services.text;
        let wanted = self.settings.press_enter;
        let before = wanted
            .then(|| text.before_enter(&transcript.text, &options))
            .flatten();
        let mut enter = before.is_some();
        let mut heard = before.as_ref().unwrap_or(&transcript.text);
        let mut cleaned = text.clean(heard, &options);
        if enter && is_blank(&cleaned) {
            if speech.fresh {
                // There is no text to keep: the row goes once the key has had its turn.
                self.report(Step::Cleaned(Box::new(Prepared {
                    id: speech.id,
                    text: Private::default(),
                    target: speech.target,
                    copy: speech.copy,
                    can_use_original: false,
                    enter,
                })));
                return Ok(());
            }
            // From history nothing is pressed, so the words are all there is.
            enter = false;
            heard = &transcript.text;
            cleaned = text.clean(heard, &options);
        }
        let changed = (cleaned != transcript.text).then_some(&cleaned);
        let saved = self
            .services
            .store
            .save_transcript(&speech.id, &transcript, changed, &pack);
        // The words still reach the user; the recording is on disk either way.
        if let Err(error) = saved {
            tracing::warn!(code = %error.code, "transcript not saved");
        }
        let _ = self.inbox.send(Msg::HistoryChanged);
        if is_blank(&cleaned) {
            return Err(Halt::Failed(ErrorCode::NoSpeech));
        }
        let can_use_original = cleaned != *heard;
        self.report(Step::Cleaned(Box::new(Prepared {
            id: speech.id,
            text: cleaned,
            target: speech.target,
            copy: speech.copy,
            can_use_original,
            enter,
        })));
        Ok(())
    }

    fn load(&self, speech: Speech, kept: &mut Kept) -> Attempt<Loaded> {
        let store = &self.services.store;
        match speech {
            Speech::Fresh(recording) => {
                // Without a row there is nothing to mark, or to offer a retry of.
                if recording.stored {
                    *kept = Kept {
                        id: Some(recording.new.id.clone()),
                        mark_failure: true,
                    };
                }
                Ok(Loaded {
                    id: recording.new.id,
                    samples: Private::new(recording.samples),
                    context: recording.context,
                    target: recording.target,
                    copy: recording.copy,
                    fresh: true,
                })
            }
            Speech::Stored { id } => {
                let state = store.dictation(&id)?.state;
                *kept = Kept {
                    id: Some(id.clone()),
                    // A retry that fails must not hide a result the dictation already has.
                    mark_failure: matches!(
                        state,
                        DictationState::Recorded | DictationState::Failed
                    ),
                };
                Ok(Loaded {
                    samples: self.services.codec.decode(&store.audio(&id)?)?,
                    context: store.context(&id)?.unwrap_or(ContextResult::Unavailable),
                    id,
                    target: Target::default(),
                    copy: Some(CopyReason::Requested),
                    fresh: false,
                })
            }
        }
    }

    /// The settings with the language of this recording first.
    fn settings_for(&self, speech: &Loaded) -> Settings {
        let mut settings = self.settings.clone();
        let heard = self
            .detect
            .then(|| language::heard(&self.services, &settings, &speech.samples))
            .flatten();
        let Some(language) = heard else {
            return settings;
        };
        if speech.fresh {
            let _ = self.inbox.send(Msg::Heard {
                run: self.run,
                language: language.clone(),
            });
        }
        settings.dictation_languages.retain(|l| *l != language);
        settings.dictation_languages.insert(0, language);
        settings
    }

    fn transcribe(
        &self,
        speech: &Loaded,
        settings: &Settings,
    ) -> Attempt<(Transcript, InstalledPack)> {
        let pack = lookups::pack(&self.services, settings)?;
        let request = TranscribeRequest {
            samples: speech.samples.clone(),
            languages: settings.dictation_languages.clone(),
            phrases: self
                .services
                .text
                .phrases(&self.dictionary(), &speech.context),
        };
        self.alive()?;
        let transcript = self.services.transcriber.transcribe(&pack, &request);
        self.alive()?;
        Ok((transcript?, pack))
    }

    fn options(&self, transcript: &Transcript, speech: &Loaded) -> CleanOptions {
        // Text bound for the clipboard does not go where the cursor was.
        let (before, after) = match (&speech.context, speech.copy) {
            (ContextResult::Text { before, after, .. }, None) => {
                (Some(before.clone()), Some(after.clone()))
            }
            _ => (None, None),
        };
        CleanOptions {
            language: transcript.language.clone(),
            cleanup: self.settings.cleanup,
            dictionary: self.dictionary(),
            before,
            after,
            single_line: speech.target.is_single_line(),
        }
    }

    /// Looks at the window, the permission and the field now, not when the text was ready.
    pub fn deliver(self, prepared: Prepared) {
        let _guard = Guard::new(self.run, &self.inbox, false);
        let services = &self.services;
        let now = services.probe.snapshot();
        let mode = match prepared.copy {
            Some(reason) => DeliverMode::CopyOnly { reason },
            None => {
                let target = &prepared.target;
                let same = services.probe.is_same(target);
                let grant = services
                    .permissions
                    .check(Capability::SendPaste, target.app_id.as_ref());
                delivery_mode(target, &now, same, &grant)
            }
        };
        if !self.gate.commit() {
            return;
        }
        if is_blank(&prepared.text) {
            // No paste can prove that this is the right place, so it must surely be a text field.
            let pressed = mode == DeliverMode::Paste
                && now.editable == Known::Yes
                && self.press_enter(&prepared.target, &now);
            save::delete(services, prepared.id.clone(), false, &self.inbox);
            let bar = if pressed {
                BarState::after(Delivery::Read, prepared.id, false)
            } else {
                BarState::EnterNotPressed
            };
            self.report(Step::Delivered { bar });
            return;
        }
        let delivery = services
            .delivery
            .deliver(&prepared.text, &prepared.target, mode);
        let missed =
            prepared.enter && delivery.is_typed() && !self.press_enter(&prepared.target, &now);
        if let Err(error) = services.store.save_delivery(&prepared.id, delivery) {
            tracing::warn!(code = %error.code, "delivery not saved");
        }
        // With nothing kept, a failed save must not leave the audio behind either.
        if self.settings.retention_days == 0 && !matches!(delivery, Delivery::Failed { .. }) {
            save::drop_spool(services, &prepared.id);
        }
        let _ = self.inbox.send(Msg::HistoryChanged);
        let bar = if missed {
            BarState::EnterNotPressed
        } else {
            BarState::after(delivery, prepared.id, prepared.can_use_original)
        };
        self.report(Step::Delivered { bar });
    }

    /// `now` was seen just before the text was sent. Its field must be the one the user began to
    /// talk in, and must still have focus.
    fn press_enter(&self, start: &Target, now: &Target) -> bool {
        start.field == now.field && self.services.delivery.press_enter(now)
    }

    fn dictionary(&self) -> Vec<DictionaryEntry> {
        self.services.store.dictionary().unwrap_or_else(|error| {
            tracing::warn!(code = %error.code, "dictionary not read");
            Vec::new()
        })
    }

    fn alive(&self) -> Attempt<()> {
        if self.gate.is_cancelled() {
            Err(Halt::Cancelled)
        } else {
            Ok(())
        }
    }

    fn mark(&self, kept: &Kept, code: ErrorCode) {
        let Some(id) = &kept.id else { return };
        if let Err(error) = self.services.store.save_failure(id, code) {
            tracing::warn!(code = %error.code, "failure not saved");
        }
        let _ = self.inbox.send(Msg::HistoryChanged);
    }

    fn report(&self, step: Step) {
        let _ = self.inbox.send(Msg::Progress {
            run: self.run,
            step,
        });
    }
}

fn is_blank(text: &Private<String>) -> bool {
    text.expose().trim().is_empty()
}
