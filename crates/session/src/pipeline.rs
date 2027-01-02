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
    text: Private<String>,
    /// Where the user began to talk.
    target: Target,
    /// Set when it is only copied, which never has to wait for the keys to be up.
    pub copy: Option<CopyReason>,
    can_use_original: bool,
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
        let cleaned = self.clean(&transcript, &speech);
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
        if cleaned.expose().trim().is_empty() {
            return Err(Halt::Failed(ErrorCode::NoSpeech));
        }
        let can_use_original = changed.is_some();
        self.report(Step::Cleaned(Box::new(Prepared {
            id: speech.id,
            text: cleaned,
            target: speech.target,
            copy: speech.copy,
            can_use_original,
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

    fn clean(&self, transcript: &Transcript, speech: &Loaded) -> Private<String> {
        // Text bound for the clipboard does not go where the cursor was.
        let (before, after) = match (&speech.context, speech.copy) {
            (ContextResult::Text { before, after, .. }, None) => {
                (Some(before.clone()), Some(after.clone()))
            }
            _ => (None, None),
        };
        self.services.text.clean(
            &transcript.text,
            &CleanOptions {
                language: transcript.language.clone(),
                cleanup: self.settings.cleanup,
                dictionary: self.dictionary(),
                before,
                after,
                single_line: speech.target.is_single_line(),
            },
        )
    }

    /// Looks at the window, the permission and the field now, not when the text was ready.
    pub fn deliver(self, prepared: Prepared) {
        let _guard = Guard::new(self.run, &self.inbox, false);
        let services = &self.services;
        let mode = match prepared.copy {
            Some(reason) => DeliverMode::CopyOnly { reason },
            None => {
                let target = &prepared.target;
                let now = services.probe.snapshot();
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
        let delivery = services
            .delivery
            .deliver(&prepared.text, &prepared.target, mode);
        if let Err(error) = services.store.save_delivery(&prepared.id, delivery) {
            tracing::warn!(code = %error.code, "delivery not saved");
        }
        // With nothing kept, a failed save must not leave the audio behind either.
        if self.settings.retention_days == 0 && !matches!(delivery, Delivery::Failed { .. }) {
            save::drop_spool(services, &prepared.id);
        }
        let _ = self.inbox.send(Msg::HistoryChanged);
        self.report(Step::Delivered {
            id: prepared.id,
            delivery,
            can_use_original: prepared.can_use_original,
        });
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
