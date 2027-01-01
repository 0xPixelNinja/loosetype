//! The recordings folder, and writing files that only the current user can read.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use loosetype_contracts::*;

const FOLDER: &str = "recordings";
pub(crate) const PART: &str = ".part";

pub(crate) struct Recordings(PathBuf);

impl Recordings {
    pub fn open(dir: &Path) -> Result<Self> {
        let folder = dir.join(FOLDER);
        private_dir(&folder)?;
        sync_dir(dir)?;
        Ok(Self(folder))
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Writes the bytes under a temporary name and syncs them. `publish` gives them their name.
    pub fn write_part(&self, name: &str, bytes: &[u8]) -> Result<()> {
        write_part(&self.path(name), bytes)
    }

    pub fn publish(&self, name: &str) -> Result<()> {
        publish(&self.path(name))
    }

    pub fn read(&self, name: &str) -> Result<Vec<u8>> {
        fs::read(self.path(name)).map_err(error)
    }

    pub fn names(&self) -> Result<HashSet<String>> {
        names(&self.0)
    }

    pub fn remove_all<'a>(&self, names: impl IntoIterator<Item = &'a String>) -> Result<()> {
        remove_all(&self.0, names)
    }
}

/// Puts a whole file in place: after a crash it is there complete or not at all.
pub(crate) fn write_whole(path: &Path, bytes: &[u8]) -> Result<()> {
    write_part(path, bytes)?;
    publish(path)
}

fn part_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(PART);
    name.into()
}

fn write_part(path: &Path, bytes: &[u8]) -> Result<()> {
    let part = part_of(path);
    let written = private_options()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&part)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        });
    written.map_err(|e| {
        discard(&part);
        error(e)
    })
}

fn publish(path: &Path) -> Result<()> {
    let part = part_of(path);
    fs::rename(&part, path).map_err(|e| {
        discard(&part);
        error(e)
    })?;
    path.parent().map_or(Ok(()), sync_dir)
}

/// For clean-up after another failure, which is the one to report. What stays goes at the next
/// start.
fn discard(path: &Path) {
    if let Err(code) = remove(path) {
        tracing::warn!(%code, "a temporary file stayed behind");
    }
}

/// The files in a folder.
pub(crate) fn names(folder: &Path) -> Result<HashSet<String>> {
    let mut names = HashSet::new();
    for entry in fs::read_dir(folder).map_err(error)? {
        let entry = entry.map_err(error)?;
        if !entry.file_type().map_err(error)?.is_dir() {
            names.insert(entry.file_name().to_string_lossy().into_owned());
        }
    }
    Ok(names)
}

/// Removes every file it can and reports the first that stayed.
pub(crate) fn remove_all<'a>(
    folder: &Path,
    names: impl IntoIterator<Item = &'a String>,
) -> Result<()> {
    names
        .into_iter()
        .map(|name| remove(&folder.join(name)))
        .fold(Ok(()), Result::and)
}

/// A file that is already gone is not an error.
pub(crate) fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(error(e)),
        _ => Ok(()),
    }
}

/// On Windows the folder inherits the access list of the user's profile, which is private.
pub(crate) fn private_dir(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir).map_err(error)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(error)?;
    }
    Ok(())
}

#[cfg(unix)]
fn private_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}

#[cfg(not(unix))]
fn private_options() -> OpenOptions {
    OpenOptions::new()
}

/// Opens or creates a file without changing what is in it.
pub(crate) fn private_file(path: &Path) -> Result<File> {
    private_options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(error)
}

/// Makes new names in a folder survive a power cut. Windows cannot open a folder this way.
pub(crate) fn sync_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(dir)
        .and_then(|folder| folder.sync_all())
        .map_err(error)?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

pub(crate) fn error(error: io::Error) -> Error {
    let code = match error.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => ErrorCode::DiskFull,
        io::ErrorKind::NotFound => ErrorCode::NotFound,
        _ => ErrorCode::StorageFailed,
    };
    Error::with_detail(code, error)
}
