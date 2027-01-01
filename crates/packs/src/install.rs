//! Brings packs onto the disk: downloads, unpacks and checks them, then puts them in place.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use flate2::read::GzDecoder;
use loosetype_contracts::{Compression, Error, ErrorCode, Pack, PackFile, PackId, Result};

use crate::disk;
use crate::shelf::{self, Shelf};

/// Checks that the disk can take what is still missing of `plan`.
pub(crate) fn check_space(
    shelf: &Shelf,
    id: &PackId,
    plan: &[Pack],
    free_bytes: fn(&Path) -> Option<u64>,
) -> Result<()> {
    let needed: u64 = plan
        .iter()
        .flat_map(|p| &p.files)
        .map(|file| {
            let have = fs::metadata(shelf.part(id, file)).map_or(0, |m| m.len());
            let unpacked = match file.compression {
                // Linked, not copied.
                Compression::None => 0,
                Compression::Gzip => file.installed.bytes,
            };
            file.download.bytes.saturating_sub(have) + unpacked
        })
        .sum();
    match free_bytes(shelf.root()) {
        Some(free) if free < needed => Err(ErrorCode::DiskFull.into()),
        _ => Ok(()),
    }
}

/// Unpacks the complete downloads of `pack` into `stage` and checks every file.
pub(crate) fn unpack(
    shelf: &Shelf,
    id: &PackId,
    pack: &Pack,
    stage: &Path,
    cancel: &AtomicBool,
) -> Result<()> {
    for file in &pack.files {
        if cancel.load(Ordering::SeqCst) {
            return Err(ErrorCode::Cancelled.into());
        }
        let part = shelf.part(id, file);
        unpack_file(&part, file, &Shelf::staged_file(stage, file)).inspect_err(|e| {
            if e.code == ErrorCode::HashMismatch {
                let _ = fs::remove_file(&part);
            }
        })?;
    }
    Ok(())
}

fn unpack_file(part: &Path, file: &PackFile, to: &Path) -> Result<()> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(disk::error)?;
    }
    let good = match file.compression {
        Compression::None => {
            // A link needs no more space. Some disks cannot make one.
            if fs::hard_link(part, to).is_err() {
                fs::copy(part, to).map_err(disk::error)?;
            }
            shelf::matches(to, &file.installed).map_err(disk::error)?
        }
        Compression::Gzip => {
            let from = File::open(part).map_err(disk::error)?;
            let mut out = File::create(to).map_err(disk::error)?;
            // One byte over the limit is enough to know that it is too large.
            let limited = GzDecoder::new(from).take(file.installed.bytes + 1);
            let (bytes, sha256) = shelf::hash(limited, &mut out).map_err(unpack_error)?;
            out.sync_all().map_err(disk::error)?;
            bytes == file.installed.bytes && sha256 == file.installed.sha256
        }
    };
    if good {
        Ok(())
    } else {
        Err(ErrorCode::HashMismatch.into())
    }
}

/// A broken archive is the download's fault, not the disk's.
fn unpack_error(e: io::Error) -> Error {
    match e.kind() {
        io::ErrorKind::InvalidData | io::ErrorKind::InvalidInput | io::ErrorKind::UnexpectedEof => {
            Error::with_detail(ErrorCode::HashMismatch, e)
        }
        _ => disk::error(e),
    }
}
