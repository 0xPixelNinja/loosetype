//! The checks that every `Store` passes.
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;

use loosetype_store::SqliteStore;
use loosetype_testkit::conformance;

#[test]
fn passes_the_store_checks() {
    let folders = RefCell::new(Vec::new());
    conformance::store(|| {
        let folder = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(folder.path()).unwrap();
        folders.borrow_mut().push(folder);
        store
    });
}
