//! The raw copy of a running recording, and what becomes of one that a crash left behind.
//!
//! A spool file is the length of a header, the `NewDictation` as JSON, and 16-bit samples.

use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use loosetype_contracts::*;

use crate::db::{Db, json};
use crate::dictations::safe_name;
use crate::files;

const FOLDER: &str = "spool";
const EXTENSION: &str = ".spool";
/// One recording is spooled at a time. The rest are room for those whose save failed.
const MAX_SPOOLS: usize = limits::MAX_WAITING + 1;
const MAX_SAMPLES: u64 =
    (limits::MAX_DICTATION_MS + limits::TAIL_MS) as u64 * limits::SAMPLE_RATE as u64 / 1000;
const LENGTH: u64 = 4;

pub(crate) struct Spools(PathBuf);

impl Spools {
    pub fn open(dir: &Path) -> Result<Self> {
        let folder = dir.join(FOLDER);
        files::private_dir(&folder)?;
        files::sync_dir(dir)?;
        Ok(Self(folder))
    }

    fn path(&self, id: &DictationId) -> Result<PathBuf> {
        Ok(self.0.join(format!("{}{EXTENSION}", safe_name(id)?)))
    }

    /// Adds to the spool, up to the longest recording there can be.
    pub fn append(&self, new: &NewDictation, samples: &[f32]) -> Result<()> {
        let path = self.path(&new.id)?;
        if !path.try_exists().map_err(files::error)? {
            self.create(new, &path)?;
        }
        let mut file = files::private_file(&path)?;
        let mut length = [0; LENGTH as usize];
        file.read_exact(&mut length).map_err(files::error)?;
        let start = LENGTH + u64::from(u32::from_le_bytes(length));
        let end = file.seek(SeekFrom::End(0)).map_err(files::error)?;
        let room = MAX_SAMPLES.saturating_sub(end.saturating_sub(start) / 2);
        let bytes: Vec<u8> = samples
            .iter()
            .take(room as usize)
            .flat_map(|s| ((s.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16).to_le_bytes())
            .collect();
        file.write_all(&bytes)
            .and_then(|()| file.sync_data())
            .map_err(|e| {
                // Half a sample would shift every later one.
                if let Err(cut) = file.set_len(end) {
                    tracing::warn!(kind = ?cut.kind(), "a spool could not be cut back");
                }
                files::error(e)
            })
    }

    /// The header appears whole or not at all.
    fn create(&self, new: &NewDictation, path: &Path) -> Result<()> {
        if self.ids()?.len() >= MAX_SPOOLS {
            return Err(ErrorCode::Busy.into());
        }
        let header = serde_json::to_vec(new).map_err(json)?;
        let mut bytes = (header.len() as u32).to_le_bytes().to_vec();
        bytes.extend(header);
        files::write_whole(path, &bytes)
    }

    pub fn remove(&self, id: &DictationId) -> Result<()> {
        files::remove(&self.path(id)?)
    }

    pub fn clear(&self) -> Result<()> {
        files::remove_all(&self.0, &files::names(&self.0)?)
    }

    /// Removes half-made files and lists the spools.
    fn ids(&self) -> Result<Vec<DictationId>> {
        let mut ids = Vec::new();
        for name in files::names(&self.0)? {
            match name.strip_suffix(EXTENSION) {
                Some(id) if safe_name(&id.into()).is_ok() => ids.push(id.into()),
                _ => files::remove(&self.0.join(name))?,
            }
        }
        Ok(ids)
    }

    /// `None` when the header cannot be read. Whatever follows it counts, up to a cut sample.
    fn read(&self, id: &DictationId) -> Result<Option<(NewDictation, Vec<f32>)>> {
        let bytes = match fs::read(self.path(id)?) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            read => read.map_err(files::error)?,
        };
        let parts = bytes
            .split_first_chunk()
            .and_then(|(length, rest)| rest.split_at_checked(u32::from_le_bytes(*length) as usize))
            .and_then(|(header, data)| {
                let new: NewDictation = serde_json::from_slice(header).ok()?;
                (new.id == *id).then_some((new, data))
            });
        Ok(parts.map(|(new, data)| {
            let (samples, _) = data.as_chunks::<2>();
            let samples = samples
                .iter()
                .map(|b| f32::from(i16::from_le_bytes(*b)) / f32::from(i16::MAX));
            (new, samples.collect())
        }))
    }
}

impl Db {
    /// Makes a dictation of each spool that has no row yet, and erases the others.
    pub fn recover_spools(&mut self) -> Result<()> {
        for id in self.spools.ids()? {
            let found = match self.spools.read(&id)? {
                Some((new, samples)) if !samples.is_empty() && !self.has_row(&id)? => {
                    Some((new, samples))
                }
                _ => None,
            };
            let Some((new, samples)) = found else {
                self.spools.remove(&id)?;
                continue;
            };
            let days = self.settings()?.retention_days;
            let kept = self
                .codec
                .encode(&samples)
                .and_then(|audio| self.keep_recording(&new, &audio, days));
            // The spool stays for the next start, and the app can still open.
            if let Err(code) = kept {
                tracing::warn!(%code, "a recording could not be recovered yet");
            }
        }
        Ok(())
    }

    /// Before a row is erased its spool must be gone, or the next start would bring it back.
    pub fn remove_saved_spools(&self) -> Result<()> {
        for id in self.spools.ids()? {
            if self.has_row(&id)? {
                self.spools.remove(&id)?;
            }
        }
        Ok(())
    }
}
