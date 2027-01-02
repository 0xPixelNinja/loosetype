//! Which language a dictation is transcribed in, for a user with more than one.

use loosetype_contracts::*;
use loosetype_testkit::*;

use super::rig::*;
use crate::message::{Command, Msg};

fn tag(text: &str) -> LanguageTag {
    LanguageTag::parse(text).unwrap()
}

fn pack(id: &str, languages: &[&str]) -> Pack {
    let mut pack = example_manifest().packs.remove(1);
    pack.id = id.into();
    pack.languages = languages.iter().map(|l| tag(l)).collect();
    pack
}

/// A user of `spoken`, with one speech pack for each of `installed`, and the detector.
fn rig(spoken: &[&str], installed: &[&str]) -> Rig {
    let mut catalog = example_manifest().packs;
    let mut detector = catalog[0].clone();
    detector.id = DETECTOR_PACK.into();
    catalog.push(detector);
    catalog.extend(installed.iter().map(|l| pack(l, &[l])));
    let packs = installed.iter().fold(
        FakePacks::new(catalog).with_installed(DETECTOR_PACK),
        |packs, language| packs.with_installed(language),
    );
    let (keys, audio, _, clock, parts) = fakes("hello");
    let mut settings = settings(PressMode::Hold);
    settings.dictation_languages = spoken.iter().map(|l| tag(l)).collect();
    parts.store.save_settings(&settings).unwrap();
    Rig::start(keys, audio, packs, clock, parts)
}

impl Rig {
    /// The language of the newest dictation.
    fn language(&self) -> String {
        let newest = self.history().remove(0);
        newest.language.unwrap().to_string()
    }

    fn kept(&self) -> Vec<String> {
        let kept = self.kept.lock().unwrap();
        kept.iter().map(ToString::to_string).collect()
    }

    fn choose(&mut self) {
        self.core.handle(Msg::LanguageChosen);
    }
}

#[test]
fn with_one_language_nothing_is_loaded_or_asked() {
    let mut rig = rig(&["en"], &["en", "de"]);
    rig.identifier.hears("de", 1_000);
    rig.dictate();
    assert_eq!(rig.language(), "en");
    assert!(rig.identifier.asked().is_empty());
    assert!(!rig.identifier.is_loaded());
}

#[test]
fn the_detector_starts_to_load_at_key_down() {
    let mut rig = rig(&["en", "de"], &["en", "de"]);
    rig.press();
    assert!(rig.identifier.is_loaded());
}

#[test]
fn a_sure_answer_picks_the_language_and_keeps_it() {
    let mut rig = rig(&["en", "de"], &["en", "de"]);
    rig.identifier.hears("de", 950);
    rig.dictate();
    assert_eq!(rig.language(), "de");
    assert_eq!(rig.kept(), ["de"]);
    assert_eq!(rig.identifier.asked(), [[tag("en"), tag("de")]]);
}

#[test]
fn an_unsure_answer_or_none_keeps_the_last_language() {
    let mut rig = rig(&["en", "de"], &["en", "de"]);
    rig.identifier.hears("de", 949);
    rig.dictate();
    rig.dictate();
    rig.identifier.fail_next(ErrorCode::EngineTimeout);
    rig.dictate();
    assert!(rig.history().iter().all(|d| d.language == Some(tag("en"))));
    assert_eq!(rig.history().len(), 3);
    assert!(rig.kept().is_empty());
}

#[test]
fn without_the_detector_the_last_language_is_used() {
    let mut rig = rig(&["en", "de"], &["en", "de"]);
    rig.packs.remove(&DETECTOR_PACK.into()).unwrap();
    rig.identifier.hears("de", 1_000);
    rig.dictate();
    assert_eq!(rig.language(), "en");
    assert!(rig.identifier.asked().is_empty());
}

#[test]
fn hindi_and_urdu_are_never_told_apart() {
    for heard in ["hi", "ur"] {
        let mut rig = rig(&["en", "ur", "hi"], &["en", "ur", "hi"]);
        rig.identifier.hears(heard, 1_000);
        rig.dictate();
        assert_eq!(rig.language(), "en", "{heard}");
    }
    let mut rig = rig(&["en", "hi"], &["en", "hi"]);
    rig.identifier.hears("hi", 1_000);
    rig.dictate();
    assert_eq!(rig.language(), "hi");
}

#[test]
fn a_language_without_a_pack_is_never_chosen() {
    let mut rig = rig(&["en", "de", "fr"], &["en", "de"]);
    rig.identifier.hears("fr", 1_000);
    rig.dictate();
    assert_eq!(rig.identifier.asked(), [[tag("en"), tag("de")]]);
    assert_eq!(rig.language(), "en");
}

#[test]
fn a_choice_by_hand_holds_for_the_next_dictation_only() {
    let mut rig = rig(&["en", "de"], &["en", "de"]);
    rig.identifier.hears("de", 1_000);
    rig.choose();
    rig.dictate();
    assert_eq!(rig.language(), "en");
    assert!(rig.identifier.asked().is_empty());
    rig.dictate();
    assert_eq!(rig.language(), "de");
}

#[test]
fn a_choice_while_talking_holds_for_that_dictation() {
    let mut rig = rig(&["en", "de"], &["en", "de"]);
    rig.identifier.hears("de", 1_000);
    rig.press();
    rig.say(1_000);
    rig.choose();
    rig.release();
    assert_eq!(rig.language(), "en");
}

#[test]
fn a_late_answer_does_not_undo_a_choice_by_hand() {
    let mut rig = rig(&["en", "de"], &["en", "de"]);
    rig.identifier.hears("de", 1_000);
    rig.press();
    rig.say(1_000);
    rig.let_go();
    rig.run_job();
    // the answer is on its way when the user chooses
    let processing = rig.jobs.next_job().unwrap();
    processing();
    rig.choose();
    rig.settle();
    assert_eq!(rig.language(), "de");
    assert!(rig.kept().is_empty());
}

#[test]
fn try_again_in_a_chosen_language_asks_nobody() {
    let mut rig = rig(&["en", "de"], &["en", "de"]);
    rig.dictate();
    let id = rig.history()[0].id.clone();
    rig.identifier.hears("en", 1_000);
    let language = Some(tag("de"));
    rig.command(Command::Retry { id, language }).unwrap();
    assert_eq!(rig.language(), "de");
    assert_eq!(rig.identifier.asked().len(), 1);
}

#[test]
fn an_old_recording_tried_again_does_not_change_the_language_in_use() {
    let mut rig = rig(&["en", "de"], &["en", "de"]);
    rig.dictate();
    let id = rig.history()[0].id.clone();
    rig.identifier.hears("de", 1_000);
    rig.retry(id);
    assert_eq!(rig.language(), "de");
    assert!(rig.kept().is_empty());
}
