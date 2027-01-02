//! The list that ships with the app.

#![allow(clippy::unwrap_used)]

mod support;

use loosetype_contracts::*;
use loosetype_packs::Packs;
use support::{done, install, language};

#[test]
fn the_list_is_valid_and_offers_what_it_should() {
    let dir = tempfile::tempdir().unwrap();
    let packs = Packs::bundled(dir.path(), 16_000).unwrap();
    assert_eq!(
        packs.recommend(&language("en"), 16_000),
        ["tinyasr-en-ru-uk".into(), "parakeet-v3".into()]
    );
    assert_eq!(
        packs.recommend(&language("zh-Hant"), 16_000),
        ["tinyasr-zh".into()]
    );
    let parakeet = packs
        .catalog()
        .into_iter()
        .find(|p| p.id.0 == "parakeet-v3")
        .unwrap();
    assert!(parakeet.credit.is_some());
}

#[test]
#[ignore = "downloads 6 MB from the real addresses"]
fn installs_the_real_language_detector() {
    let dir = tempfile::tempdir().unwrap();
    let packs = Packs::bundled(dir.path(), 16_000).unwrap();
    assert_eq!(install(&packs, DETECTOR_PACK), done());
    let ready = packs.installed(&DETECTOR_PACK.into()).unwrap();
    let roles: Vec<&str> = ready.files.iter().map(|f| f.role.as_str()).collect();
    assert_eq!(roles, ["lid", "vad"]);
    assert!(ready.files.iter().all(|f| f.path.is_file()));
}

#[test]
#[ignore = "downloads 35 MB from the real addresses"]
fn installs_a_real_pack() {
    let dir = tempfile::tempdir().unwrap();
    let packs = Packs::bundled(dir.path(), 16_000).unwrap();
    assert_eq!(install(&packs, "tinyasr-en-ru-uk"), done());
    let ready = packs
        .resolve(&language("en"), &ModelChoice::Automatic)
        .unwrap();
    assert!(ready.files.iter().all(|f| f.path.is_file()));
}
