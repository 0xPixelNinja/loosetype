use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use loosetype_contracts::*;

/// A `LanguageIdentifier` without a process. It says what it was told to say, then "no speech".
/// Clones share one state.
#[derive(Clone, Default)]
pub struct FakeIdentifier(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    answers: VecDeque<Result<Option<Guess>>>,
    asked: Vec<Vec<LanguageTag>>,
    loaded: bool,
}

impl FakeIdentifier {
    pub fn hears(&self, language: &str, share_permille: u16) {
        let language = LanguageTag::parse(language).unwrap();
        let guess = Guess {
            language,
            share_permille,
        };
        self.0.lock().unwrap().answers.push_back(Ok(Some(guess)));
    }

    pub fn fail_next(&self, code: ErrorCode) {
        self.0.lock().unwrap().answers.push_back(Err(code.into()));
    }

    /// The languages of each question.
    pub fn asked(&self) -> Vec<Vec<LanguageTag>> {
        self.0.lock().unwrap().asked.clone()
    }

    pub fn is_loaded(&self) -> bool {
        self.0.lock().unwrap().loaded
    }
}

impl LanguageIdentifier for FakeIdentifier {
    fn warm(&self, _: &InstalledPack) -> Result<()> {
        self.0.lock().unwrap().loaded = true;
        Ok(())
    }

    fn identify(
        &self,
        _: &InstalledPack,
        _: &Private<Vec<f32>>,
        languages: &[LanguageTag],
    ) -> Result<Option<Guess>> {
        let mut state = self.0.lock().unwrap();
        state.loaded = true;
        state.asked.push(languages.to_vec());
        state.answers.pop_front().unwrap_or(Ok(None))
    }

    fn close(&self) {
        self.0.lock().unwrap().loaded = false;
    }
}
