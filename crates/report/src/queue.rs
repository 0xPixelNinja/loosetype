//! Reports on disk, one file each. No locks, so the panic hook can write at any moment.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use loosetype_contracts::{CrashReport, Error, ErrorCode, Result, SentReport};
use serde_json::from_slice;

const MAX_WAITING: usize = 20;
const MAX_SENT: usize = 50;

pub(crate) struct Queue {
    waiting: PathBuf,
    sent: PathBuf,
}

impl Queue {
    pub fn open(folder: &Path) -> Result<Self> {
        let queue = Self {
            waiting: folder.join("waiting"),
            sent: folder.join("sent"),
        };
        fs::create_dir_all(&queue.waiting).map_err(failed)?;
        fs::create_dir_all(&queue.sent).map_err(failed)?;
        Ok(queue)
    }

    /// Adds a waiting report and drops the oldest ones over the limit.
    pub fn push(&self, report: &CrashReport) -> Result<PathBuf> {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let age = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        // Sorts by age, and stays unique between threads and processes.
        let name = format!(
            "{:020}-{}-{:06}.json",
            age.as_micros(),
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        );
        let path = self.waiting.join(name);
        write(&path, &serde_json::to_vec(report).map_err(failed)?)?;
        trim(&self.waiting, MAX_WAITING)?;
        Ok(path)
    }

    /// Oldest first.
    pub fn waiting(&self) -> Result<Vec<PathBuf>> {
        list(&self.waiting)
    }

    /// `None` when the file is gone. A damaged file is deleted.
    pub fn read(&self, path: &Path) -> Option<CrashReport> {
        let bytes = fs::read(path).ok()?;
        let report = from_slice(&bytes).ok();
        if report.is_none() {
            let _ = remove(path);
        }
        report
    }

    /// Lists the report as sent, then takes it off the queue.
    pub fn mark_sent(&self, path: &Path, sent: &SentReport) -> Result<()> {
        let Some(name) = path.file_name() else {
            return Err(ErrorCode::Internal.into());
        };
        write(
            &self.sent.join(name),
            &serde_json::to_vec(sent).map_err(failed)?,
        )?;
        remove(path)?;
        trim(&self.sent, MAX_SENT)
    }

    /// Oldest first.
    pub fn sent(&self) -> Result<Vec<SentReport>> {
        Ok(list(&self.sent)?
            .iter()
            .filter_map(|path| from_slice(&fs::read(path).ok()?).ok())
            .collect())
    }

    /// Deletes everything that has not been sent, half-written files too.
    pub fn clear_waiting(&self) -> Result<()> {
        for entry in fs::read_dir(&self.waiting).map_err(failed)? {
            remove(&entry.map_err(failed)?.path())?;
        }
        Ok(())
    }
}

pub(crate) fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(failed(error)),
        _ => Ok(()),
    }
}

/// A reader sees the whole file or none of it.
fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let part = path.with_extension("part");
    fs::write(&part, bytes)
        .and_then(|()| fs::rename(&part, path))
        .map_err(failed)
}

fn list(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut paths = fs::read_dir(folder)
        .and_then(|entries| {
            entries
                .map(|entry| entry.map(|e| e.path()))
                .collect::<io::Result<Vec<_>>>()
        })
        .map_err(failed)?;
    paths.retain(|path| path.extension().is_some_and(|e| e == "json"));
    paths.sort();
    Ok(paths)
}

fn trim(folder: &Path, limit: usize) -> Result<()> {
    let paths = list(folder)?;
    let excess = paths.len().saturating_sub(limit);
    paths[..excess].iter().try_for_each(|path| remove(path))
}

fn failed(error: impl std::fmt::Display) -> Error {
    Error::with_detail(ErrorCode::StorageFailed, error)
}
