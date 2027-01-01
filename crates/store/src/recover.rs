//! Getting past a damaged database without losing the recordings.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use loosetype_contracts::*;
use rusqlite::Connection;

use crate::db::{DATABASE, Db, lock, sql};
use crate::dictations::{extension, safe_name};
use crate::files;

const SET_ASIDE: &str = "loosetype-damaged-";
/// Present from `set_aside` until the fresh database has taken over, and names the copy. Without
/// it a recording that has no row is one that was erased.
const ADOPT: &str = "loosetype.adopt";
/// A copy goes after the user's retention, and after this long at the latest.
const MAX_SET_ASIDE_DAYS: u16 = 30;
const DAY_MS: i64 = 86_400_000;

pub(crate) fn set_aside(dir: &Path) -> Result<PathBuf> {
    let _lock = lock(dir)?;
    let database = dir.join(DATABASE);
    if !database.try_exists().map_err(files::error)? {
        return Err(ErrorCode::NotFound.into());
    }
    let target = free_name(dir)?;
    // First, so that a crash half way through cannot get the recordings erased.
    let marker = dir.join(ADOPT);
    let earlier = marked_copy(dir)?;
    // A copy that nothing was taken from yet knows more than the database that followed it.
    if !earlier.as_ref().is_some_and(|copy| copy.exists()) {
        let name = target.file_name().ok_or(ErrorCode::Internal)?;
        files::write_whole(&marker, name.as_encoded_bytes())?;
    }
    if let Err(failed) = move_database(&database, &target) {
        // Nothing was moved, so this is an ordinary folder again.
        if earlier.is_none() {
            files::remove(&marker)?;
        }
        return Err(failed);
    }
    files::sync_dir(dir)?;
    Ok(target)
}

/// The copy that the marker names, if there is a marker.
fn marked_copy(dir: &Path) -> Result<Option<PathBuf>> {
    match fs::read_to_string(dir.join(ADOPT)) {
        Ok(name) => Ok(Some(dir.join(name))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(files::error(e)),
    }
}

/// All of the files or none: another program can hold one of them open.
fn move_database(database: &Path, target: &Path) -> Result<()> {
    let mut moved = Vec::new();
    // The database goes last: its log must never be left for a fresh one to read.
    for suffix in ["-wal", "-shm", ""] {
        let from = with_suffix(database, suffix);
        let to = with_suffix(target, suffix);
        let done = match from.try_exists() {
            Ok(true) => fs::rename(&from, &to).map(|()| moved.push((from, to))),
            other => other.map(drop),
        };
        if let Err(failed) = done {
            for (from, to) in moved.iter().rev() {
                fs::rename(to, from).map_err(files::error)?;
            }
            return Err(files::error(failed));
        }
    }
    Ok(())
}

fn free_name(dir: &Path) -> Result<PathBuf> {
    let date: String = Connection::open_in_memory()
        .and_then(|conn| {
            conn.query_row("SELECT strftime('%Y-%m-%d-%H%M%S', 'now')", [], |row| {
                row.get(0)
            })
        })
        .map_err(sql)?;
    let mut name = dir.join(format!("{SET_ASIDE}{date}.db"));
    let mut number = 1;
    while name.try_exists().map_err(files::error)? {
        number += 1;
        name = dir.join(format!("{SET_ASIDE}{date}-{number}.db"));
    }
    Ok(name)
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

impl Db {
    /// A database that was set aside holds text, so erasing everything takes it too.
    pub fn remove_set_aside(&self) -> Result<()> {
        for (path, _) in self.set_aside_files()? {
            files::remove(&path)?;
        }
        Ok(())
    }

    pub fn expire_set_aside(&self, now: i64) -> Result<()> {
        let days = self.settings()?.retention_days.min(MAX_SET_ASIDE_DAYS);
        let latest = now.saturating_sub(i64::from(days) * DAY_MS);
        for (path, name) in self.set_aside_files()? {
            if days == 0 || self.set_aside_at(&name)?.is_some_and(|at| at <= latest) {
                files::remove(&path)?;
            }
        }
        Ok(())
    }

    /// Each file of every copy, with what follows the prefix in its name.
    fn set_aside_files(&self) -> Result<Vec<(PathBuf, String)>> {
        let mut found = Vec::new();
        for entry in fs::read_dir(&self.dir).map_err(files::error)? {
            let entry = entry.map_err(files::error)?;
            if let Some(name) = entry.file_name().to_string_lossy().strip_prefix(SET_ASIDE) {
                found.push((entry.path(), name.to_owned()));
            }
        }
        Ok(found)
    }

    /// When a copy was made, from the date in its name.
    fn set_aside_at(&self, name: &str) -> Result<Option<i64>> {
        self.conn
            .query_row(
                "SELECT 1000 * unixepoch(substr(?1, 1, 10) || ' ' || substr(?1, 12, 2) || ':'
                     || substr(?1, 14, 2) || ':' || substr(?1, 16, 2))",
                [name],
                |row| row.get(0),
            )
            .map_err(sql)
    }

    pub fn copy_to_take_over(&self) -> Result<Option<PathBuf>> {
        marked_copy(&self.dir)
    }

    pub fn adopt_after_set_aside(&mut self) -> Result<()> {
        let marker = self.dir.join(ADOPT);
        if !marker.try_exists().map_err(files::error)? {
            return Ok(());
        }
        let listed: HashSet<String> = self
            .audio_files()?
            .into_iter()
            .map(|(_, file)| file)
            .collect();
        let retention_days = self.settings()?.retention_days;
        for name in self.recordings.names()?.difference(&listed) {
            if let Some((new, audio)) = self.found_recording(name)? {
                self.insert_recording(&new, &audio, name, retention_days)?;
            }
        }
        files::remove(&marker)
    }

    /// What can be told about a recording from its file alone. `None` for any other file, which
    /// `repair` then removes.
    fn found_recording(&self, name: &str) -> Result<Option<(NewDictation, EncodedAudio)>> {
        let Some((codec, id)) = [Codec::Flac, Codec::Wav].into_iter().find_map(|codec| {
            let id = name.strip_suffix(extension(codec))?.strip_suffix('.')?;
            Some((codec, DictationId::from(id)))
        }) else {
            return Ok(None);
        };
        if safe_name(&id).is_err() {
            return Ok(None);
        }
        let mut audio = EncodedAudio {
            codec,
            duration_ms: 0,
            bytes: Private::new(self.recordings.read(name)?),
        };
        let Ok(samples) = self.codec.decode(&audio) else {
            return Ok(None);
        };
        audio.duration_ms =
            (samples.expose().len() as u64 * 1000 / u64::from(limits::SAMPLE_RATE)) as u32;
        let written = fs::metadata(self.recordings.path(name))
            .and_then(|meta| meta.modified())
            .map_err(files::error)?
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as i64);
        let new = NewDictation {
            id,
            started_at: written - i64::from(audio.duration_ms),
            app_id: None,
            app_name: None,
            error: None,
        };
        Ok(Some((new, audio)))
    }
}
