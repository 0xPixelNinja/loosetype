//! Chooses the language and gives the model a long recording in pieces.

use loosetype_contracts::{EngineFile, ErrorCode, LanguageTag, Private, Result};
use loosetype_worker::Engine;

use crate::chunks;
use crate::parakeet::{self, Parakeet};

#[derive(Default)]
pub struct Sherpa(Option<Parakeet>);

impl Engine for Sherpa {
    fn load(&mut self, files: &[EngineFile], threads: u16) -> Result<()> {
        // Two models at once would need twice the memory.
        self.0 = None;
        self.0 = Some(Parakeet::load(files, threads)?);
        Ok(())
    }

    fn transcribe(
        &mut self,
        samples: &[f32],
        languages: &[LanguageTag],
        _phrases: &[Private<String>],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(Private<String>, LanguageTag)> {
        let model = self.0.as_ref().ok_or(ErrorCode::EngineProtocol)?;
        let language = languages
            .iter()
            .find(|language| parakeet::supports(language))
            .ok_or(ErrorCode::LanguageMissing)?;
        let text = in_pieces(samples, cancelled, |piece| model.recognize(piece))?;
        Ok((Private::new(text), language.clone()))
    }
}

fn in_pieces(
    samples: &[f32],
    cancelled: &dyn Fn() -> bool,
    mut recognize: impl FnMut(&[f32]) -> Result<String>,
) -> Result<String> {
    let mut text = String::new();
    for piece in chunks::split(samples) {
        if cancelled() {
            return Err(ErrorCode::Cancelled.into());
        }
        let heard = recognize(piece)?;
        if !text.is_empty() && !heard.is_empty() {
            text.push(' ');
        }
        text.push_str(&heard);
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use loosetype_testkit::samples::speech_like;

    use super::*;

    #[test]
    fn joins_the_words_of_the_pieces_and_skips_silent_ones() {
        let mut heard = ["one", "", "three"].into_iter();
        let text = in_pieces(&speech_like(70_000), &|| false, |_| {
            Ok(heard.next().unwrap_or_default().to_owned())
        });
        assert_eq!(text.unwrap(), "one three");
    }

    #[test]
    fn starts_no_further_piece_once_cancelled() {
        let pieces = std::cell::Cell::new(0);
        let outcome = in_pieces(&speech_like(90_000), &|| pieces.get() == 1, |_| {
            pieces.set(pieces.get() + 1);
            Ok(String::new())
        });
        assert_eq!(outcome.unwrap_err().code, ErrorCode::Cancelled);
        assert_eq!(pieces.get(), 1);
    }

    #[test]
    fn refuses_to_transcribe_without_a_model() {
        let outcome = Sherpa::default().transcribe(&[], &[], &[], &|| false);
        assert_eq!(outcome.unwrap_err().code, ErrorCode::EngineProtocol);
    }
}
