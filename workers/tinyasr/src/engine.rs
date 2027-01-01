//! TinyASR behind the worker protocol.

use loosetype_contracts::limits::SAMPLE_RATE;
use loosetype_contracts::{EngineFile, ErrorCode, LanguageTag, Private, Result};
use tinyasr::{DEFAULT_BEAM, DEFAULT_CONTEXT_SCORE, Models, Transcription};

use crate::text;
use loosetype_worker::Engine;

/// Silence added at both ends: speech that starts at the first sample can give no text.
const PADDING: usize = SAMPLE_RATE as usize / 2;

#[derive(Default)]
pub struct TinyAsr {
    models: Option<Models>,
}

impl Engine for TinyAsr {
    fn load(&mut self, files: &[EngineFile], threads: u16) -> Result<()> {
        let file = |role| {
            let found = files.iter().find(|f| f.role == role);
            found.map(|f| &f.path).ok_or(ErrorCode::PackDamaged)
        };
        // the old model goes first, so that two are never in memory
        self.models = None;
        let mut models =
            Models::load_file(file("model")?, file("vad")?).map_err(|_| ErrorCode::PackDamaged)?;
        models.set_threads(usize::from(threads));
        self.models = Some(models);
        Ok(())
    }

    fn transcribe(
        &mut self,
        samples: &[f32],
        languages: &[LanguageTag],
        phrases: &[Private<String>],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(Private<String>, LanguageTag)> {
        let models = self.models.as_ref().ok_or(ErrorCode::EngineProtocol)?;
        let (mut transcription, language) = languages
            .iter()
            .find_map(|tag| Some((open(models, tag)?, tag.clone())))
            .ok_or(ErrorCode::LanguageMissing)?;
        let phrases: Vec<&str> = phrases.iter().map(|p| p.expose().as_str()).collect();
        transcription.set_context_phrases(&phrases, DEFAULT_CONTEXT_SCORE);
        let silence = [0.0; PADDING];
        transcription.push(&silence);
        transcription.push(samples);
        transcription.push(&silence);
        transcription.finish();

        // one piece is at most 20 s of audio
        let mut words = Vec::new();
        while !cancelled() {
            let Some(piece) = transcription.next() else {
                return Ok((Private::new(text::join(&words)), language));
            };
            words.extend(piece);
        }
        Err(ErrorCode::Cancelled.into())
    }
}

/// `None` when the model does not have the language, neither as given nor without its region.
fn open<'m>(models: &'m Models, tag: &LanguageTag) -> Option<Transcription<'m>> {
    [tag.as_str(), tag.primary()]
        .into_iter()
        .find_map(|code| Transcription::new(models, code, DEFAULT_BEAM).ok())
}
