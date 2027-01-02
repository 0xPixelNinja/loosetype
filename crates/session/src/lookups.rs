//! The questions asked at key-down and while listening.

use loosetype_contracts::*;

use crate::message::Msg;
use crate::{Services, language};

/// The field where the user begins to talk, and the text near its cursor.
pub(crate) fn field(services: &Services, read_nearby: bool, run: u64, inbox: &Sender<Msg>) {
    let target = services.probe.snapshot();
    let _ = inbox.send(Msg::Field {
        run,
        target: target.clone(),
    });
    if target.refuses_listening().is_some() {
        return;
    }
    let context = if read_nearby {
        services.context.read(&target, limits::CONTEXT_DEADLINE_MS)
    } else {
        ContextResult::Skipped {
            reason: SkipReason::TurnedOff,
        }
    };
    let _ = inbox.send(Msg::Context { run, context });
}

/// The pack for the language the user talks in now, which is the first of the list.
pub(crate) fn pack(services: &Services, settings: &Settings) -> Result<InstalledPack> {
    let languages = &settings.dictation_languages;
    services
        .packs
        .resolve(&languages[..languages.len().min(1)], &settings.model)
}

/// Starts loading the engine while the user talks. A broken pack is reported by the
/// transcription; only a missing language is worth telling at once.
pub(crate) fn engine(services: &Services, settings: &Settings, run: u64, inbox: &Sender<Msg>) {
    language::prepare(services, settings);
    let loaded = pack(services, settings).and_then(|pack| services.transcriber.prepare(&pack));
    let Err(error) = loaded else { return };
    tracing::warn!(code = %error.code, "engine not loaded");
    if error.code == ErrorCode::LanguageMissing
        && let Some(language) = settings.dictation_languages.first()
    {
        let _ = inbox.send(Msg::NoLanguage {
            run,
            language: language.clone(),
        });
    }
}

pub(crate) fn look(services: &Services, run: u64, samples: usize, inbox: &Sender<Msg>) {
    let target = services.probe.snapshot();
    let _ = inbox.send(Msg::Look {
        run,
        target,
        samples,
    });
}
