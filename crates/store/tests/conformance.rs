//! The checks that every `Store` passes.
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use loosetype_store::SqliteStore;
use loosetype_testkit::{WavCodec, conformance};
use tempfile::TempDir;

fn open(folder: &TempDir) -> SqliteStore {
    SqliteStore::open(folder.path(), Arc::new(WavCodec)).unwrap()
}

/// What a crash leaves: the files as they are while the store is still open. The lock and the
/// scratch index belong to the running process.
fn copy_as_it_is(from: &Path, to: &Path) {
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let target = to.join(&name);
        if entry.file_type().unwrap().is_dir() {
            fs::create_dir(&target).unwrap();
            copy_as_it_is(&entry.path(), &target);
        } else if !["loosetype.lock", "loosetype.db-shm"].contains(&name.to_str().unwrap()) {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn passes_the_store_checks() {
    // The last one holds the store that a crash is asked for.
    let folders = RefCell::new(Vec::<TempDir>::new());
    conformance::store(
        || {
            let folder = tempfile::tempdir().unwrap();
            let store = open(&folder);
            folders.borrow_mut().push(folder);
            store
        },
        |store| {
            let left = tempfile::tempdir().unwrap();
            copy_as_it_is(folders.borrow().last().unwrap().path(), left.path());
            drop(store);
            let store = open(&left);
            folders.borrow_mut().push(left);
            store
        },
    );
}
