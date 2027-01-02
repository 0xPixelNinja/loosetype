//! The published releases, read by Tauri's updater and checked against our public key.

use std::fs;
use std::future::Future;
use std::panic;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use loosetype_contracts::{Error, ErrorCode, Result};
use tauri::{AppHandle, Runtime};
use tauri_plugin_updater::{Error as UpdaterError, Update, UpdaterExt};

use crate::app::updates::{Release, Releases};

/// How long the list of releases and the file itself may take.
const ASK: Duration = Duration::from_secs(30);
const FETCH: Duration = Duration::from_secs(30 * 60);

struct Published<R: Runtime> {
    handle: AppHandle<R>,
    file: PathBuf,
}

/// `None` while `tauri.conf.json` has no public key. The downloaded file is kept in `folder`.
pub fn configured<R: Runtime>(handle: &AppHandle<R>, folder: &Path) -> Option<Arc<dyn Releases>> {
    let updater = handle.config().plugins.0.get("updater")?;
    if updater.get("pubkey")?.as_str()?.is_empty() {
        return None;
    }
    let file = folder.join("update.bin");
    // Left by the run that installed it, or that could not. There may be none.
    let _ = fs::remove_file(&file);
    Some(Arc::new(Published {
        handle: handle.clone(),
        file,
    }))
}

impl<R: Runtime> Releases for Published<R> {
    fn check(&self) -> Result<Option<Box<dyn Release>>> {
        let updater = self.handle.updater_builder().timeout(ASK).build();
        let updater = updater.map_err(failed)?;
        match wait(updater.check()) {
            Ok(Some(mut update)) => {
                update.timeout = Some(FETCH);
                let file = self.file.clone();
                Ok(Some(Box::new(Found { update, file })))
            }
            // A release without the list, or without a file for this system, is no news.
            Ok(None)
            | Err(
                UpdaterError::ReleaseNotFound
                | UpdaterError::TargetNotFound(_)
                | UpdaterError::TargetsNotFound(_),
            ) => Ok(None),
            Err(error) => Err(failed(error)),
        }
    }
}

struct Found {
    update: Update,
    file: PathBuf,
}

impl Release for Found {
    fn version(&self) -> &str {
        &self.update.version
    }

    fn download(&mut self, percent: &mut dyn FnMut(u8)) -> Result<()> {
        let mut done = 0;
        let (news, progress) = std::sync::mpsc::channel();
        let update = &self.update;
        let bytes = thread::scope(|scope| {
            let fetch = scope.spawn(move || {
                tauri::async_runtime::block_on(update.download(
                    |chunk, total| {
                        done += chunk as u64;
                        let total = total.unwrap_or(0).max(1);
                        // The receiver lives until this ends.
                        let _ = news.send((done * 100 / total).min(100) as u8);
                    },
                    || {},
                ))
            });
            progress.iter().for_each(&mut *percent);
            fetch
                .join()
                .unwrap_or_else(|panic| panic::resume_unwind(panic))
        })
        .map_err(failed)?;
        let stored = self.file.parent().map_or(Ok(()), fs::create_dir_all);
        stored
            .and_then(|()| fs::write(&self.file, bytes))
            .map_err(|error| Error::with_detail(ErrorCode::StorageFailed, error))
    }

    /// The updater checks the signature again, so a file changed since is refused.
    fn install(&self, relaunch: bool) -> Result<()> {
        let bytes = fs::read(&self.file)
            .map_err(|error| Error::with_detail(ErrorCode::StorageFailed, error))?;
        let update = self.update.clone().restart_after_install(relaunch);
        update.install(bytes).map_err(failed)
    }
}

/// On a thread of its own: the caller may already be one of the runtime's.
fn wait<T: Send>(work: impl Future<Output = T> + Send) -> T {
    thread::scope(|scope| {
        scope
            .spawn(|| tauri::async_runtime::block_on(work))
            .join()
            .unwrap_or_else(|panic| panic::resume_unwind(panic))
    })
}

fn failed(error: UpdaterError) -> Error {
    let code = match &error {
        UpdaterError::Reqwest(error) if error.is_connect() || error.is_timeout() => {
            ErrorCode::Offline
        }
        _ => ErrorCode::DownloadFailed,
    };
    Error::with_detail(code, error)
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
