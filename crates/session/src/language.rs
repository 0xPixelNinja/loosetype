//! Which language a dictation is in, for a user with more than one.

use loosetype_contracts::*;

use crate::Services;

/// Starts loading the detector while the user talks, when there is something to decide.
pub(crate) fn prepare(services: &Services, settings: &Settings) {
    if candidates(services, settings).len() < 2 {
        return;
    }
    if let Some(detector) = detector(services)
        && let Err(error) = services.identifier.warm(&detector)
    {
        tracing::warn!(code = %error.code, "language detector not loaded");
    }
}

/// The language the recording is surely in, among those the user can dictate in. `None` keeps
/// the one used last, which is the first of the list.
pub(crate) fn heard(
    services: &Services,
    settings: &Settings,
    samples: &Private<Vec<f32>>,
) -> Option<LanguageTag> {
    let candidates = candidates(services, settings);
    if candidates.len() < 2 {
        return None;
    }
    let detector = detector(services)?;
    let answer = services
        .identifier
        .identify(&detector, samples, &candidates);
    let guess = answer
        .inspect_err(|error| tracing::warn!(code = %error.code, "language not detected"))
        .ok()??;
    let sure =
        guess.share_permille >= limits::SURE_PERMILLE && candidates.contains(&guess.language);
    (sure && !is_hindi_or_urdu_of_both(&guess.language, &settings.dictation_languages))
        .then_some(guess.language)
}

/// The user's languages that have an installed pack.
fn candidates(services: &Services, settings: &Settings) -> Vec<LanguageTag> {
    let languages = &settings.dictation_languages;
    if languages.len() < 2 {
        return Vec::new();
    }
    let installed = |language: &&LanguageTag| {
        let one = std::slice::from_ref(*language);
        services.packs.resolve(one, &settings.model).is_ok()
    };
    languages.iter().filter(installed).cloned().collect()
}

fn detector(services: &Services) -> Option<InstalledPack> {
    services.packs.installed(&DETECTOR_PACK.into())
}

/// They sound too much alike to be told apart, so a user of both is never switched to either.
fn is_hindi_or_urdu_of_both(language: &LanguageTag, languages: &[LanguageTag]) -> bool {
    let speaks = |wanted| languages.iter().any(|l| l.primary() == wanted);
    matches!(language.primary(), "hi" | "ur") && speaks("hi") && speaks("ur")
}
