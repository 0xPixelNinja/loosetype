//! TinyASR behind the worker protocol.

use loosetype_contracts::limits::SAMPLE_RATE;
use loosetype_contracts::{EngineFile, ErrorCode, Guess, LanguageTag, Private, Result};
use tinyasr::{DEFAULT_BEAM, Models, Transcription};

use crate::detect::Detector;
use crate::text;
use loosetype_worker::Engine;

/// Silence added at both ends: speech that starts at the first sample can give no text.
const PADDING: usize = SAMPLE_RATE as usize / 2;
/// The bonus for a hinted name: higher, and unrelated names start to change words that were right.
const PHRASE_SCORE: f32 = 0.6;
/// The first phrases used: each further one is one more chance to change a word that was right.
const MAX_PHRASES: usize = 30;

#[derive(Default)]
pub struct TinyAsr {
    models: Option<Models>,
    /// Set in the process that only detects the language.
    detector: Option<Detector>,
}

impl Engine for TinyAsr {
    fn load(&mut self, files: &[EngineFile], threads: u16) -> Result<()> {
        let file = |role| {
            let found = files.iter().find(|f| f.role == role);
            found.map(|f| &f.path).ok_or(ErrorCode::PackDamaged)
        };
        if let Ok(model) = file("lid") {
            self.detector = Some(Detector::load(model, file("vad")?, threads)?);
            return Ok(());
        }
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
            .find_map(|tag| Some((open(models, tag)?, tag)))
            .ok_or(ErrorCode::LanguageMissing)?;
        let language = written_in(transcription.lang(), language);
        transcription.set_context_phrases(&hints(phrases), PHRASE_SCORE);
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

    fn detect(&mut self, samples: &[f32], languages: &[LanguageTag]) -> Result<Option<Guess>> {
        let detector = self.detector.as_ref().ok_or(ErrorCode::EngineProtocol)?;
        Ok(detector.detect(samples, languages))
    }
}

/// `None` when the model does not have the language, neither as given nor without its region.
fn open<'m>(models: &'m Models, tag: &LanguageTag) -> Option<Transcription<'m>> {
    [tag.as_str(), tag.primary()]
        .into_iter()
        .find_map(|code| Transcription::new(models, code, DEFAULT_BEAM).ok())
}

fn hints(phrases: &[Private<String>]) -> Vec<&str> {
    let first = phrases.iter().take(MAX_PHRASES);
    first.map(|p| p.expose().as_str()).collect()
}

/// A model code with a script, such as `zh-Hans`, says how the text is written, whatever was
/// asked. Otherwise the text is in the language as asked.
fn written_in(model_code: &str, asked: &LanguageTag) -> LanguageTag {
    match LanguageTag::parse(model_code) {
        Ok(own) if own.as_str() != own.primary() => own,
        _ => asked.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_claims_a_script_the_model_does_not_write() {
        let tag = |t| LanguageTag::parse(t).unwrap();
        assert_eq!(written_in("zh-Hans", &tag("zh-Hant")), tag("zh-Hans"));
        assert_eq!(written_in("zh-Hans", &tag("zh")), tag("zh-Hans"));
        assert_eq!(written_in("en", &tag("en-GB")), tag("en-GB"));
    }

    #[test]
    fn uses_only_the_first_phrases() {
        let phrases: Vec<_> = (0..40).map(|n| Private::new(n.to_string())).collect();
        let used = hints(&phrases);
        assert_eq!((used.len(), used[0], used[29]), (30, "0", "29"));
    }
}
