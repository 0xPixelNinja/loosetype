//! A full disk, a damaged database, a newer one, and files that are not what they should be.

use std::fs;
use std::path::Path;

use loosetype_contracts::*;
use rusqlite::Connection;
use rusqlite::config::DbConfig;
use rusqlite_migration::M;

use super::*;
use crate::db::{BACKUP, DATABASE, migrate};

/// Writing to `/dev/full` fails as a write to a full disk does.
#[cfg(target_os = "linux")]
#[test]
fn a_full_disk_while_writing_audio_saves_nothing() {
    let dir = folder();
    let store = open(dir.path());
    record(&store, "earlier");
    std::os::unix::fs::symlink("/dev/full", dir.path().join("recordings/a.wav.part")).unwrap();

    let error = store
        .save_recording(&dictation("a", NOW), &audio(), 14)
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::DiskFull);
    assert_eq!(recordings(dir.path()), ["earlier.wav"]);
    assert_eq!(all(&store).len(), 1);
    record(&store, "a");
}

#[test]
fn a_full_disk_while_writing_the_database_saves_nothing() {
    let dir = folder();
    let store = open(dir.path());
    let earlier = record(&store, "earlier");
    store
        .run(|db| {
            let pages: i64 = db
                .conn
                .query_row("PRAGMA page_count", [], |row| row.get(0))
                .unwrap();
            db.conn
                .execute_batch(&format!("PRAGMA max_page_count = {pages}"))
                .unwrap();
            Ok(())
        })
        .unwrap();

    let new = NewDictation {
        app_name: Some("long name ".repeat(10_000).as_str().into()),
        ..dictation("a", NOW)
    };
    let error = store.save_recording(&new, &audio(), 14).unwrap_err();
    assert_eq!(error.code, ErrorCode::DiskFull);
    assert_eq!(recordings(dir.path()), ["earlier.wav"]);
    assert_eq!(all(&store).len(), 1);
    assert!(store.audio(&earlier).is_ok());
}

/// The database and its log, not the scratch index.
fn database_files(dir: &Path) -> Vec<Vec<u8>> {
    [DATABASE.to_owned(), format!("{DATABASE}-wal")]
        .iter()
        .map(|name| fs::read(dir.join(name)).unwrap_or_default())
        .collect()
}

fn used_folder() -> tempfile::TempDir {
    let dir = folder();
    let store = open(dir.path());
    for n in 0..50 {
        let id = record(&store, &format!("{n:02}"));
        transcribe(&store, &id, &"words ".repeat(100));
    }
    dir
}

#[test]
fn a_file_that_is_no_database_is_left_as_it_is() {
    let dir = used_folder();
    fs::write(dir.path().join(DATABASE), "not a database ".repeat(1_000)).unwrap();
    let before = database_files(dir.path());
    assert_eq!(refused(dir.path()), ErrorCode::StorageFailed);
    assert_eq!(database_files(dir.path()), before);
    assert_eq!(recordings(dir.path()).len(), 50);
}

#[test]
fn a_database_with_a_damaged_page_is_left_as_it_is() {
    let dir = used_folder();
    let path = dir.path().join(DATABASE);
    let mut bytes = fs::read(&path).unwrap();
    bytes[4096..3 * 4096].fill(0xA5);
    fs::write(&path, bytes).unwrap();
    let before = database_files(dir.path());
    assert_eq!(refused(dir.path()), ErrorCode::StorageFailed);
    assert_eq!(database_files(dir.path()), before);
    assert_eq!(recordings(dir.path()).len(), 50);
}

#[test]
fn a_newer_database_is_refused_and_left_untouched() {
    let dir = used_folder();
    let conn = Connection::open(dir.path().join(DATABASE)).unwrap();
    // Leaves the new version only in the log, as a newer app that crashed would.
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)
        .unwrap();
    conn.execute_batch("PRAGMA user_version = 2").unwrap();
    drop(conn);
    // Would be removed as an orphan by a store that did open.
    fs::write(dir.path().join("recordings/newer.opus"), "x").unwrap();
    let before = database_files(dir.path());
    assert!(!before[1].is_empty());

    assert_eq!(refused(dir.path()), ErrorCode::StorageTooNew);
    assert_eq!(database_files(dir.path()), before);
    assert_eq!(recordings(dir.path()).len(), 51);
}

#[test]
fn the_database_is_backed_up_before_a_migration() {
    let dir = used_folder();
    let mut conn = Connection::open(dir.path().join(DATABASE)).unwrap();
    let steps = [
        M::up(schema::V1),
        M::up("ALTER TABLE dictation ADD COLUMN added TEXT"),
    ];
    migrate(&mut conn, dir.path(), &steps).unwrap();

    let backup = Connection::open(dir.path().join(BACKUP)).unwrap();
    let state: (u32, u32) = backup
        .query_row(
            "SELECT user_version, (SELECT COUNT(*) FROM dictation) FROM pragma_user_version",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(state, (1, 50));
}

#[test]
fn a_second_store_on_the_same_folder_is_refused() {
    let dir = folder();
    let store = open(dir.path());
    assert_eq!(refused(dir.path()), ErrorCode::Busy);
    drop(store);
    open(dir.path());
}

#[test]
fn a_changed_recording_is_not_returned() {
    let dir = folder();
    let store = open(dir.path());
    let id = record(&store, "a");
    fs::write(dir.path().join("recordings/a.wav"), "other").unwrap();
    assert_eq!(store.audio(&id).unwrap_err().code, ErrorCode::StorageFailed);
}

#[test]
fn an_id_cannot_name_a_file_elsewhere_or_replace_a_recording() {
    let dir = folder();
    let store = open(dir.path());
    record(&store, "a");
    for id in ["../a", "A", "", "a"] {
        let mut other = audio();
        other.bytes = Private::new(b"other".to_vec());
        let error = store
            .save_recording(&dictation(id, NOW), &other, 14)
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput, "{id:?}");
    }
    assert_eq!(store.audio(&"a".into()).unwrap(), audio());
}

#[cfg(unix)]
#[test]
fn only_the_current_user_can_read_the_files() {
    use std::os::unix::fs::PermissionsExt;

    let dir = folder();
    let data = dir.path().join("data");
    let store = open(&data);
    record(&store, "a");
    let mode = |path: &str| {
        let meta = fs::metadata(data.join(path)).unwrap();
        meta.permissions().mode() & 0o777
    };
    assert_eq!(mode(""), 0o700);
    assert_eq!(mode("recordings"), 0o700);
    for file in [
        DATABASE,
        "loosetype.db-wal",
        "loosetype.db-shm",
        "loosetype.lock",
        "recordings/a.wav",
    ] {
        assert_eq!(mode(file), 0o600, "{file}");
    }
}
