//! What is on disk.
//!
//! `installed/<id>/<version>` holds `files/`, the list it was installed from and the times its
//! files were last checked. A folder gets there by one rename, after every check has passed.
//! `downloads/<id>/<sha256>.part` holds downloads, `staging/` anything on its way in or out.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

use loosetype_contracts::{
    Clock, FileCheck, Pack, PackFile, PackId, PackManifest, Result, SystemClock,
};
use sha2::{Digest, Sha256};

use crate::disk;

const LIST: &str = "list.json";
const CHECKED: &str = "checked";
const FILES: &str = "files";

pub(crate) struct Shelf {
    root: PathBuf,
    staged: AtomicU64,
}

/// An installed version whose files are as they were when checked.
#[derive(Clone)]
pub(crate) struct Installed {
    pub pack: Pack,
    /// The folder the files are in.
    pub dir: PathBuf,
    pub verified_at: i64,
}

pub(crate) enum Found {
    Intact(Box<Installed>),
    Damaged,
    Missing,
}

impl Shelf {
    pub fn open(root: &Path) -> Result<Self> {
        fs::create_dir_all(root).map_err(disk::error)?;
        let shelf = Self {
            root: root.to_owned(),
            staged: AtomicU64::new(0),
        };
        // Left over from a run that ended in the middle of an install or a removal.
        let _ = fs::remove_dir_all(shelf.root.join("staging"));
        Ok(shelf)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn downloads(&self, id: &PackId) -> PathBuf {
        self.root.join("downloads").join(&id.0)
    }

    pub fn part(&self, id: &PackId, file: &PackFile) -> PathBuf {
        self.downloads(id)
            .join(format!("{}.part", file.download.sha256))
    }

    /// The ids with something installed, also those no longer in the list.
    pub fn installed_ids(&self) -> Vec<PackId> {
        entries(&self.root.join("installed"))
            .filter_map(|p| Some(PackId(p.file_name()?.to_str()?.to_owned())))
            .collect()
    }

    /// The version to use: `current` if it is intact, or else the latest intact one.
    pub fn find(&self, id: &PackId, current: Option<&str>) -> Found {
        let mut damaged = false;
        let mut best: Option<(bool, Installed)> = None;
        for version in entries(&self.root.join("installed").join(&id.0)) {
            let Some(found) = check(&version, id) else {
                damaged = true;
                continue;
            };
            let is_current = current == Some(found.pack.version.as_str());
            if best
                .as_ref()
                .is_none_or(|(c, b)| (is_current, found.verified_at) > (*c, b.verified_at))
            {
                best = Some((is_current, found));
            }
        }
        match best {
            Some((_, installed)) => Found::Intact(Box::new(installed)),
            None if damaged => Found::Damaged,
            None => Found::Missing,
        }
    }

    /// A new empty folder to put a version together in.
    pub fn stage(&self) -> Result<PathBuf> {
        let dir = self.spare();
        fs::create_dir_all(dir.join(FILES)).map_err(disk::error)?;
        Ok(dir)
    }

    pub fn staged_file(stage: &Path, file: &PackFile) -> PathBuf {
        stage.join(FILES).join(&file.path)
    }

    /// Makes a checked folder the installed version, in one step.
    pub fn commit(&self, stage: &Path, pack: &Pack, list: &str) -> Result<()> {
        write(&stage.join(LIST), list.as_bytes())?;
        let modified = pack
            .files
            .iter()
            .map(|f| modified(&Self::staged_file(stage, f)))
            .collect::<io::Result<Vec<_>>>()
            .map_err(disk::error)?;
        write_checked(stage, SystemClock::default().now_ms(), &modified)?;
        let parent = self.root.join("installed").join(&pack.id.0);
        fs::create_dir_all(&parent).map_err(disk::error)?;
        let target = parent.join(&pack.version);
        // Only a damaged copy of this version can be in the way.
        if target.exists() {
            self.discard(&target)?;
        }
        fs::rename(stage, target).map_err(disk::error)
    }

    /// Removes a folder so that it is never seen half removed.
    fn discard(&self, dir: &Path) -> Result<()> {
        if !dir.exists() {
            return Ok(());
        }
        let trash = self.spare();
        fs::create_dir_all(self.root.join("staging")).map_err(disk::error)?;
        fs::rename(dir, &trash).map_err(disk::error)?;
        // What cannot be deleted now goes at the next start.
        let _ = fs::remove_dir_all(trash);
        Ok(())
    }

    pub fn remove(&self, id: &PackId) -> Result<()> {
        let _ = fs::remove_dir_all(self.downloads(id));
        self.discard(&self.root.join("installed").join(&id.0))
    }

    /// Removes every version of `id` except the one whose files are in `keep`.
    pub fn remove_other_versions(&self, id: &PackId, keep: &Path) -> Result<()> {
        for version in entries(&self.root.join("installed").join(&id.0)) {
            if !keep.starts_with(&version) {
                self.discard(&version)?;
            }
        }
        Ok(())
    }

    /// Removes the version whose files are in `dir`, if an intact one would be left.
    pub fn remove_if_replaceable(&self, id: &PackId, dir: &Path) -> Result<()> {
        let versions = self.root.join("installed").join(&id.0);
        let has_other = entries(&versions).any(|v| !dir.starts_with(&v) && check(&v, id).is_some());
        match dir.parent() {
            Some(version) if has_other && version.starts_with(&versions) => self.discard(version),
            _ => Ok(()),
        }
    }

    fn spare(&self) -> PathBuf {
        let n = self.staged.fetch_add(1, Ordering::Relaxed);
        self.root.join("staging").join(n.to_string())
    }
}

/// `None` when the folder is not a complete, unchanged install. Sizes are compared every time,
/// hashes only when a file's time of change moved.
fn check(version: &Path, id: &PackId) -> Option<Installed> {
    let list = PackManifest::from_json(&fs::read_to_string(version.join(LIST)).ok()?).ok()?;
    let pack = list.packs.into_iter().find(|p| p.id == *id)?;
    let checked = fs::read_to_string(version.join(CHECKED)).ok()?;
    let mut lines = checked.lines();
    let verified_at: i64 = lines.next()?.parse().ok()?;
    let dir = version.join(FILES);
    let mut times = Vec::with_capacity(pack.files.len());
    let mut moved = false;
    for file in &pack.files {
        let path = dir.join(&file.path);
        if fs::metadata(&path).ok()?.len() != file.installed.bytes {
            return None;
        }
        let time = modified(&path).ok()?;
        if lines.next()?.parse() != Ok(time) {
            if !matches(&path, &file.installed).ok()? {
                return None;
            }
            moved = true;
        }
        times.push(time);
    }
    if moved {
        // Failing to note this only means hashing again next time.
        let _ = write_checked(version, verified_at, &times);
    }
    Some(Installed {
        pack,
        dir,
        verified_at,
    })
}

fn write_checked(version: &Path, verified_at: i64, modified: &[u128]) -> Result<()> {
    let mut text = format!("{verified_at}\n");
    for time in modified {
        text += &format!("{time}\n");
    }
    write(&version.join(CHECKED), text.as_bytes())
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    File::create(path)
        .and_then(|mut f| {
            f.write_all(bytes)?;
            f.sync_all()
        })
        .map_err(disk::error)
}

fn modified(path: &Path) -> io::Result<u128> {
    let time = fs::metadata(path)?.modified()?;
    Ok(time
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos())
}

fn entries(dir: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
}

/// Whether the file has this size and hash.
pub(crate) fn matches(path: &Path, check: &FileCheck) -> io::Result<bool> {
    let file = File::open(path)?;
    if file.metadata()?.len() != check.bytes {
        return Ok(false);
    }
    Ok(hash(file, io::sink())?.1 == check.sha256)
}

/// Copies `from` to `to` and returns the size and SHA-256 of what went through.
pub(crate) fn hash(mut from: impl Read, mut to: impl Write) -> io::Result<(u64, String)> {
    let mut sha = Sha256::new();
    let mut bytes = 0;
    let mut buffer = vec![0; 256 * 1024];
    loop {
        let n = from.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        sha.update(&buffer[..n]);
        to.write_all(&buffer[..n])?;
        bytes += n as u64;
    }
    let hex = sha.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok((bytes, hex))
}
