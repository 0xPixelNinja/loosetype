#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;

use specta_typescript::Typescript;

#[test]
fn generated_types_are_current() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/generated/bindings.ts");
    let dir = tempfile::tempdir().unwrap();
    let fresh = dir.path().join("bindings.ts");
    loosetype_app_lib::interface()
        .export(Typescript::default(), &fresh)
        .unwrap();
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        fs::copy(&fresh, &path).unwrap();
    }
    let same = fs::read_to_string(&path).unwrap() == fs::read_to_string(&fresh).unwrap();
    assert!(same, "run `just generate`");
}
