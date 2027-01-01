//! What happens to packs once they are on disk, and installing from files.

#![allow(clippy::unwrap_used)]

mod support;

use std::fs;

use loosetype_contracts::*;
use loosetype_packs::Options;
use loosetype_testkit::{LogCapture, MARKER, assert_unmarked};
use support::*;

fn resolve(packs: &dyn PackManager, tag: &str) -> Result<InstalledPack> {
    packs.resolve(&language(tag), &ModelChoice::Automatic)
}

fn model(pack: &InstalledPack) -> Vec<u8> {
    fs::read(&pack.files[0].path).unwrap()
}

#[test]
fn never_uses_a_damaged_pack_and_repairs_it() {
    let world = World::new();
    let list = world.list(&[vad(), small("1", 2)]);
    let packs = world.open(&list);
    install(&packs, "small");
    let ready = resolve(&packs, "en").unwrap();

    for path in [&ready.files[0].path, &ready.files[1].path] {
        let good = fs::read(path).unwrap();
        // Same size, other content; then too short.
        for damaged in [bytes(7, good.len()), good[..100].to_vec()] {
            fs::write(path, damaged).unwrap();
            assert_eq!(
                resolve(&packs, "en").unwrap_err().code,
                ErrorCode::PackDamaged
            );
            let status = packs.status(&"small".into()).unwrap();
            assert_eq!(code(&status), ErrorCode::PackDamaged);
        }
        // Written again with the right content, only the time differs.
        fs::write(path, &good).unwrap();
        assert!(resolve(&packs, "en").is_ok());
    }

    fs::remove_file(&ready.files[0].path).unwrap();
    assert_eq!(install(&packs, "small"), done());
    assert_eq!(model(&resolve(&packs, "en").unwrap()), bytes(2, 300_000));
}

#[test]
fn removes_a_helper_with_the_last_pack_that_needs_it() {
    let world = World::new();
    let mut list = world.list(&[vad(), small("1", 2)]);
    let mut second = list.manifest.packs[1].clone();
    second.id = "second".into();
    list.manifest.packs.push(second);
    let packs = world.open(&list);
    install(&packs, "small");
    assert_eq!(install(&packs, "second"), done());
    let vad_dir = world.root().join("installed/vad");

    assert_eq!(
        packs.remove(&"vad".into()).unwrap_err().code,
        ErrorCode::Busy
    );
    packs.remove(&"small".into()).unwrap();
    assert!(vad_dir.exists());
    assert_eq!(
        packs.status(&"small".into()).unwrap(),
        PackStatus::Available
    );
}

#[test]
fn removing_the_only_pack_removes_its_helper() {
    let world = World::new();
    let list = world.list(&[vad(), small("1", 2)]);
    let packs = world.open(&list);
    install(&packs, "small");

    packs.remove(&"small".into()).unwrap();

    assert!(!world.root().join("installed/vad").exists());
    assert_eq!(
        resolve(&packs, "en").unwrap_err().code,
        ErrorCode::LanguageMissing
    );
}

#[test]
fn keeps_the_old_version_until_the_new_one_has_loaded() {
    let world = World::new();
    let old = world.list(&[vad(), small("1", 2)]);
    install(&world.open(&old), "small");
    let new = world.list(&[vad(), small("2", 6)]);
    let packs = world.open(&new);
    let id = PackId::from("small");
    let update = PackStatus::Installed {
        update_available: true,
    };
    assert_eq!(packs.status(&id).unwrap(), update);

    // A broken download of the update leaves the old version in use.
    world.server.then(loosetype_testkit::ServerFault::Corrupt);
    assert_eq!(code(&install(&packs, "small")), ErrorCode::HashMismatch);
    assert_eq!(model(&resolve(&packs, "en").unwrap()), bytes(2, 300_000));

    assert_eq!(install(&packs, "small"), done());
    let loaded = resolve(&packs, "en").unwrap();
    assert_eq!(model(&loaded), bytes(6, 300_000));

    // The engine could not load it: back to the old one.
    packs.report_load(&loaded, false).unwrap();
    assert_eq!(model(&resolve(&packs, "en").unwrap()), bytes(2, 300_000));
    assert_eq!(packs.status(&id).unwrap(), update);

    install(&packs, "small");
    let loaded = resolve(&packs, "en").unwrap();
    packs.report_load(&loaded, true).unwrap();
    let versions = fs::read_dir(world.root().join("installed/small")).unwrap();
    assert_eq!(versions.count(), 1);

    // With no older version to go back to, a pack that does not load stays.
    packs.report_load(&loaded, false).unwrap();
    assert!(resolve(&packs, "en").is_ok());
}

#[test]
fn imports_files_with_the_same_checks() {
    let world = World::new();
    let parts = [vad(), small("1", 2)];
    let list = world.list(&parts);
    let packs = world.open(&list);
    let picked = tempfile::tempdir().unwrap();
    let model = picked.path().join(format!("{MARKER}.gz"));
    let logs = LogCapture::start();

    fs::write(&model, b"not a pack").unwrap();
    let wrong = packs.import(&model).unwrap_err();
    assert_eq!(wrong.code, ErrorCode::HashMismatch);

    // Without its helper the pack is not installed.
    fs::write(&model, &parts[1].files[0].download).unwrap();
    let alone = packs.import(&model).unwrap_err();
    assert_eq!(alone.code, ErrorCode::NotFound);
    assert!(resolve(&packs, "en").is_err());
    assert!(!world.root().join("installed/small").exists());

    fs::write(picked.path().join("voice.gz"), &parts[0].files[0].download).unwrap();
    assert_eq!(packs.import(&model).unwrap(), "small".into());
    assert!(resolve(&packs, "en").is_ok());
    assert!(world.server.ranges().is_empty());
    assert_unmarked(format!("{wrong:?} {wrong} {alone:?} {alone}").as_bytes());
    assert_unmarked(&logs.bytes());
}

#[test]
fn uses_an_installed_larger_engine_where_it_is_offered() {
    let world = World::new();
    let list = world.list(&[vad(), small("1", 2), large()]);
    let with_memory = |memory_mb| {
        world.open_with(
            &list,
            Options {
                memory_mb,
                ..options()
            },
        )
    };
    let packs = with_memory(16_000);
    let ids = |tag: &str, memory| packs.recommend(&language(tag), memory);
    assert_eq!(ids("en-GB", 16_000), ["small".into(), "large".into()]);
    assert_eq!(ids("en", 2_000), ["small".into()]);
    assert_eq!(ids("uk", 16_000), ["small".into()]);
    // Russian is not one of the languages the larger engine is offered for.
    assert!(ids("ru", 16_000).is_empty());

    install(&packs, "large");
    assert_eq!(resolve(&packs, "en").unwrap().pack.id, "large".into());
    install(&packs, "small");
    assert_eq!(resolve(&packs, "en").unwrap().pack.id, "large".into());
    // Not offered for Ukrainian or Russian, so the default stays first there.
    assert_eq!(resolve(&packs, "uk").unwrap().pack.id, "small".into());
    assert_eq!(resolve(&packs, "ru").unwrap().pack.id, "large".into());
    let chosen = ModelChoice::Pack { id: "large".into() };
    let ready = packs.resolve(&language("en"), &chosen).unwrap();
    assert_eq!(ready.files.len(), 2);
    assert_eq!(
        packs.resolve(&language("uk"), &chosen).unwrap_err().code,
        ErrorCode::LanguageMissing
    );
    drop(packs);
    let packs = with_memory(2_000);
    assert_eq!(resolve(&packs, "en").unwrap().pack.id, "small".into());
}
