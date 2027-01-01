//! Installs from files the user fetched some other way, for networks that block the download.
//! The picked file is looked for in the list by its hash. The other files its pack needs are
//! taken from the same folder.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use loosetype_contracts::{Error, ErrorCode, Pack, PackFile, PackId, PackKind, Result};

use crate::manager::Inner;
use crate::{disk, install, shelf};

impl Inner {
    pub(crate) fn import(&self, picked: &Path) -> Result<PackId> {
        let pack = self.pack_of(picked)?;
        let id = pack.id.clone();
        if Self::is_busy(&self.lock(), &id) {
            return Err(ErrorCode::Busy.into());
        }
        let plan = self.missing(&pack);
        install::check_space(&self.shelf, &id, &plan, self.options.free_bytes)?;
        fs::create_dir_all(self.shelf.downloads(&id)).map_err(disk::error)?;

        let mut complete = true;
        for file in plan.iter().flat_map(|p| &p.files) {
            let part = self.shelf.part(&id, file);
            if shelf::matches(&part, &file.download).unwrap_or(false) {
                continue;
            }
            match source(picked, file) {
                Some(from) => {
                    fs::copy(from, &part).map_err(disk::error)?;
                }
                None => complete = false,
            }
        }
        // What was found stays, so that a later download or import needs only the rest.
        if !complete {
            return Err(ErrorCode::NotFound.into());
        }
        self.place(&id, &plan, &AtomicBool::new(false))?;
        Ok(id)
    }

    /// The listed pack that `picked` is a download of, speech packs before helpers.
    fn pack_of(&self, picked: &Path) -> Result<Pack> {
        let missing = |e| Error::with_detail(ErrorCode::NotFound, e);
        let bytes = fs::metadata(picked).map_err(missing)?.len();
        let sized = self
            .catalog
            .iter()
            .flat_map(|p| p.files.iter().map(move |f| (p, f)))
            .filter(|(_, f)| f.download.bytes == bytes);
        let mut sha256 = None;
        let mut helper = None;
        for (pack, file) in sized {
            if sha256.is_none() {
                let from = fs::File::open(picked).map_err(missing)?;
                sha256 = Some(shelf::hash(from, std::io::sink()).map_err(missing)?.1);
            }
            if sha256.as_deref() == Some(file.download.sha256.as_str()) {
                match pack.kind {
                    PackKind::Speech => return Ok(pack.clone()),
                    PackKind::Helper => helper = Some(pack),
                }
            }
        }
        helper.cloned().ok_or(ErrorCode::HashMismatch.into())
    }
}

/// The picked file, or a file next to it, that is the download of `file`.
fn source(picked: &Path, file: &PackFile) -> Option<PathBuf> {
    let is_it = |path: &Path| shelf::matches(path, &file.download).unwrap_or(false);
    if is_it(picked) {
        return Some(picked.to_owned());
    }
    fs::read_dir(picked.parent()?)
        .ok()?
        .filter_map(|e| Some(e.ok()?.path()))
        .find(|path| path.is_file() && is_it(path))
}
