//! Which of the user's languages is spoken, told by tinylid.

use std::path::Path;

use loosetype_contracts::limits::SAMPLE_RATE;
use loosetype_contracts::{ErrorCode, Guess, LanguageTag, Result};
use tinyasr::lid::{Mode, Model};

/// More speech than this tells nothing new and takes longer.
const SPEECH: usize = 10 * SAMPLE_RATE as usize;

pub struct Detector(Model);

impl Detector {
    pub fn load(model: &Path, vad: &Path, threads: u16) -> Result<Self> {
        let damaged = |_| ErrorCode::PackDamaged;
        let mut loaded = Model::from_file(model).map_err(damaged)?;
        let vad = std::fs::read(vad).map_err(|_| ErrorCode::PackDamaged)?;
        loaded.set_vad(&vad).map_err(damaged)?;
        loaded.set_threads(usize::from(threads));
        Ok(Self(loaded))
    }

    pub fn detect(&self, samples: &[f32], languages: &[LanguageTag]) -> Option<Guess> {
        // only the speech: music, noise and silence are not a language
        let mut speech = self.0.speech(samples)?;
        speech.truncate(SPEECH);
        if speech.is_empty() {
            return None;
        }
        let probabilities = self.0.predict_parallel(&speech, Mode::Fast);
        let codes: Vec<&str> = languages.iter().map(code).collect();
        let restricted = self.0.restrict(&probabilities, &codes);
        likeliest(self.0.languages(), &restricted, languages)
    }
}

/// The detector's code for a language.
fn code(language: &LanguageTag) -> &str {
    match language.primary() {
        "nb" => "no",
        primary => primary,
    }
}

/// The likeliest of `languages` and its share among them. `None` when the detector does not know
/// one of them, as it would then take its speech for another.
fn likeliest(known: &[String], probabilities: &[f32], languages: &[LanguageTag]) -> Option<Guess> {
    let mut total = 0.0;
    let mut counted: Vec<&str> = Vec::new();
    let mut best: Option<(&LanguageTag, f32)> = None;
    for language in languages {
        let wanted = code(language);
        // two variants of one language sound the same: the first listed stands for both
        if counted.contains(&wanted) {
            continue;
        }
        counted.push(wanted);
        // some languages come in variants, such as `ku-Sorani`
        let of_it = |name: &str| name.split('-').next() == Some(wanted);
        let mut share = None;
        for (name, probability) in known.iter().zip(probabilities) {
            if of_it(name) {
                *share.get_or_insert(0.0) += probability;
            }
        }
        let share = share?;
        total += share;
        if best.is_none_or(|(_, most)| share > most) {
            best = Some((language, share));
        }
    }
    let (language, share) = best.filter(|_| total > 0.0)?;
    Some(Guess {
        language: language.clone(),
        share_permille: (share / total * 1000.0) as u16,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guess(probabilities: [f32; 5], languages: &[&str]) -> Option<(String, u16)> {
        let known = ["de", "no", "ku-Sorani", "ku-Kurmanji", "other"].map(String::from);
        let languages: Vec<_> = languages
            .iter()
            .map(|l| LanguageTag::parse(l).unwrap())
            .collect();
        let guess = likeliest(&known, &probabilities, &languages)?;
        Some((guess.language.to_string(), guess.share_permille))
    }

    #[test]
    fn shares_add_up_among_the_users_languages_alone() {
        let heard = guess([0.3, 0.1, 0.0, 0.0, 0.6], &["nb", "de"]);
        assert_eq!(heard, Some(("de".into(), 750)));
        let heard = guess([0.2, 0.0, 0.3, 0.5, 0.0], &["de", "ku"]);
        assert_eq!(heard, Some(("ku".into(), 800)));
    }

    #[test]
    fn variants_of_one_language_count_once() {
        let heard = guess([0.5, 0.5, 0.0, 0.0, 0.0], &["de-CH", "de", "nb"]);
        assert_eq!(heard, Some(("de-CH".into(), 500)));
    }

    #[test]
    fn says_nothing_when_a_language_is_unknown() {
        assert_eq!(guess([1.0, 0.0, 0.0, 0.0, 0.0], &["de", "xx"]), None);
        assert_eq!(guess([0.0, 0.0, 0.0, 0.0, 1.0], &["de", "nb"]), None);
    }
}
