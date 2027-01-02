//! The database file: opening, checking, migrating and cleaning it.

use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use loosetype_contracts::*;
use rusqlite::Connection;
use rusqlite::config::DbConfig;
use rusqlite_migration::{M, Migrations};

use crate::files::{self, Recordings};
use crate::spool::Spools;

pub(crate) const DATABASE: &str = "loosetype.db";
pub(crate) const BACKUP: &str = "loosetype.db.bak";
const BACKUP_PART: &str = "loosetype.db.bak.part";
const LOCK: &str = "loosetype.lock";

const MIGRATIONS: &[M<'static>] = &[M::up(schema::V1)];

pub(crate) struct Db {
    pub conn: Connection,
    pub recordings: Recordings,
    pub spools: Spools,
    pub codec: Arc<dyn AudioCodec>,
    pub audio_limit: u64,
    pub dir: PathBuf,
    /// For undo. Only in memory, as the user wants it off the disk.
    pub removed_word: Option<DictionaryEntry>,
    /// Held as long as the store is open: repairing assumes nobody else is writing.
    pub _lock: Lock,
}

pub(crate) struct Lock(pub File);

impl Drop for Lock {
    /// Closing the file is not enough: a program started at this moment holds a copy of it, and
    /// the lock would last as long as that copy.
    fn drop(&mut self) {
        if let Err(error) = self.0.unlock() {
            tracing::warn!(%error, "the store lock was not released");
        }
    }
}

impl Db {
    pub fn open(dir: &Path, codec: Arc<dyn AudioCodec>) -> Result<Self> {
        files::private_dir(dir)?;
        let lock = lock(dir)?;

        let path = dir.join(DATABASE);
        // SQLite gives its journal files the permissions of the database.
        drop(files::private_file(&path)?);
        let mut conn = Connection::open(&path).map_err(sql)?;
        check(&conn)?;
        configure(&conn)?;
        migrate(&mut conn, dir, MIGRATIONS)?;

        let mut db = Self {
            conn,
            recordings: Recordings::open(dir)?,
            spools: Spools::open(dir)?,
            codec,
            audio_limit: limits::MAX_AUDIO_BYTES_ON_DISK,
            dir: dir.to_owned(),
            removed_word: None,
            _lock: lock,
        };
        // The settings come first: they say how long what is recovered is kept.
        db.salvage()?;
        // Then the spools, because a spool knows more about a recording than its file does.
        db.recover_spools()?;
        db.adopt_after_set_aside()?;
        db.repair()?;
        // Finishes a clean-up that a crash may have cut short.
        db.checkpoint()?;
        Ok(db)
    }

    /// Empties the write-ahead log, which still holds erased text.
    pub fn checkpoint(&self) -> Result<()> {
        let busy: bool = self
            .conn
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))
            .map_err(sql)?;
        if busy {
            return Err(ErrorCode::Busy.into());
        }
        Ok(())
    }

    /// A backup is a full copy of the text, so it must not outlive anything the user erases.
    pub fn remove_backups(&self) -> Result<()> {
        files::remove(&self.dir.join(BACKUP_PART))?;
        files::remove(&self.dir.join(BACKUP))
    }
}

/// Only one store, or one `set_aside`, works in a folder at a time.
pub(crate) fn lock(dir: &Path) -> Result<Lock> {
    let lock = files::private_file(&dir.join(LOCK))?;
    lock.try_lock().map_err(|e| match e {
        TryLockError::WouldBlock => Error::new(ErrorCode::Busy),
        TryLockError::Error(e) => files::error(e),
    })?;
    Ok(Lock(lock))
}

/// Refuses a database that is damaged or from a newer app, without changing it.
fn check(conn: &Connection) -> Result<()> {
    let no_checkpoint = DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE;
    conn.set_db_config(no_checkpoint, true).map_err(sql)?;
    if version(conn)? > schema::VERSION {
        return Err(ErrorCode::StorageTooNew.into());
    }
    let report: String = conn
        .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
        .map_err(sql)?;
    if report != "ok" {
        return Err(Error::with_detail(ErrorCode::StorageFailed, report));
    }
    conn.set_db_config(no_checkpoint, false).map_err(sql)?;
    Ok(())
}

fn configure(conn: &Connection) -> Result<()> {
    // The cache, in KiB, holds a long history whole: reading it from the system at every search
    // is too slow on Windows. Only what the database needs is ever used.
    conn.execute_batch(
        "PRAGMA cache_size = -65536;
         PRAGMA journal_mode = WAL;
         PRAGMA synchronous = FULL;
         PRAGMA fullfsync = ON;
         PRAGMA foreign_keys = ON;
         PRAGMA secure_delete = ON;
         PRAGMA temp_store = MEMORY;",
    )
    .map_err(sql)
}

fn version(conn: &Connection) -> Result<u32> {
    conn.query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(sql)
}

pub(crate) fn migrate(conn: &mut Connection, dir: &Path, steps: &[M<'_>]) -> Result<()> {
    let from = version(conn)?;
    if from > 0 && (from as usize) < steps.len() {
        back_up(conn, dir)?;
    }
    Migrations::from_slice(steps)
        .to_latest(conn)
        .map_err(|e| match e {
            rusqlite_migration::Error::RusqliteError { err, .. } => sql(err),
            other => Error::with_detail(ErrorCode::StorageFailed, other),
        })
}

fn back_up(conn: &Connection, dir: &Path) -> Result<()> {
    let part = dir.join(BACKUP_PART);
    files::remove(&part)?;
    // `VACUUM INTO` accepts an empty file, so the copy is private from its first byte.
    drop(files::private_file(&part)?);
    let target = part.to_str().ok_or(ErrorCode::StorageFailed)?;
    conn.execute("VACUUM INTO ?1", [target]).map_err(sql)?;
    File::options()
        .write(true)
        .open(&part)
        .and_then(|file| file.sync_all())
        .map_err(files::error)?;
    fs::rename(&part, dir.join(BACKUP)).map_err(files::error)?;
    files::sync_dir(dir)
}

pub(crate) fn sql(error: rusqlite::Error) -> Error {
    let code = match error.sqlite_error_code() {
        Some(rusqlite::ErrorCode::DiskFull) => ErrorCode::DiskFull,
        _ => ErrorCode::StorageFailed,
    };
    Error::with_detail(code, error)
}

pub(crate) fn json(error: serde_json::Error) -> Error {
    Error::with_detail(ErrorCode::StorageFailed, error)
}
