//! The pack manager: one download at a time, in the order asked for.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use loosetype_contracts::{
    EngineFile, Error, ErrorCode, InstalledPack, LanguageTag, ModelChoice, Pack, PackId, PackKind,
    PackManager, PackManifest, PackProgress, PackStatus, Result, Sender, limits,
};
use reqwest::blocking::Client;

use crate::fetch::Fetch;
use crate::shelf::{Found, Installed, Shelf};
use crate::{choose, disk, install};

const BUNDLED: &str = include_str!("../manifest.json");

pub struct Options {
    /// A download with nothing new for this long stops.
    pub stall_limit: Duration,
    /// The free space of the disk that holds a folder, or `None` if unknown.
    pub free_bytes: fn(&Path) -> Option<u64>,
    /// The memory of this computer, which decides whether a larger engine is used.
    pub memory_mb: u64,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            stall_limit: Duration::from_millis(limits::DOWNLOAD_STALL_MS.into()),
            free_bytes: disk::free_bytes,
            memory_mb: 0,
        }
    }
}

/// Language packs in one folder. Dropping it stops the download in progress, which goes on from
/// the same place the next time.
pub struct Packs {
    pub(crate) inner: Arc<Inner>,
    worker: Option<JoinHandle<()>>,
}

pub(crate) struct Inner {
    pub catalog: Vec<Pack>,
    /// The list as text, kept with each install.
    pub list: String,
    pub shelf: Shelf,
    pub options: Options,
    state: Mutex<State>,
    wake: Condvar,
}

#[derive(Default)]
pub(crate) struct State {
    queue: VecDeque<Job>,
    active: Option<Active>,
    stopped: HashMap<PackId, (ErrorCode, u8)>,
    closed: bool,
}

struct Job {
    id: PackId,
    cancel: Arc<AtomicBool>,
    progress: Sender<PackProgress>,
}

struct Active {
    id: PackId,
    cancel: Arc<AtomicBool>,
    status: PackStatus,
    /// Cancelled by a removal, so there is nothing left to report about it.
    removed: bool,
}

impl Packs {
    /// With the list that ships inside the app.
    pub fn bundled(root: &Path, memory_mb: u64) -> Result<Self> {
        Self::new(root, BUNDLED, memory_mb)
    }

    pub fn new(root: &Path, list: &str, memory_mb: u64) -> Result<Self> {
        let manifest = PackManifest::from_json(list)?;
        let options = Options {
            memory_mb,
            ..Options::default()
        };
        Self::with_manifest(root, manifest, list, options)
    }

    /// `manifest` is used without being validated, so that tests can point it at a server on
    /// this computer. `list` is its valid text.
    pub fn with_manifest(
        root: &Path,
        manifest: PackManifest,
        list: &str,
        options: Options,
    ) -> Result<Self> {
        let inner = Arc::new(Inner {
            catalog: manifest.packs,
            list: list.to_owned(),
            shelf: Shelf::open(root)?,
            options,
            state: Mutex::default(),
            wake: Condvar::new(),
        });
        let work = Arc::clone(&inner);
        let worker = thread::Builder::new()
            .name("packs".to_owned())
            .spawn(move || work.run())
            .map_err(|e| Error::with_detail(ErrorCode::Internal, e))?;
        Ok(Self {
            inner,
            worker: Some(worker),
        })
    }

    /// Call after an engine tried to load `pack`. When it worked, older versions are deleted. When
    /// it did not, this version is deleted if an older one can take its place.
    pub fn report_load(&self, pack: &InstalledPack, worked: bool) -> Result<()> {
        let inner = &self.inner;
        let _state = inner.lock();
        let id = &pack.pack.id;
        if !worked {
            return inner.shelf.remove_if_replaceable(id, &pack.dir);
        }
        inner.shelf.remove_other_versions(id, &pack.dir)?;
        for helper in &pack.pack.requires {
            if let Some(used) = inner.intact(helper) {
                inner.shelf.remove_other_versions(helper, &used.dir)?;
            }
        }
        Ok(())
    }
}

impl Drop for Packs {
    fn drop(&mut self) {
        let mut state = self.inner.lock();
        state.closed = true;
        if let Some(active) = &state.active {
            active.cancel.store(true, Ordering::SeqCst);
        }
        drop(state);
        self.inner.wake.notify_all();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Inner {
    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn listed(&self, id: &PackId) -> Option<&Pack> {
        self.catalog.iter().find(|p| p.id == *id)
    }

    fn find(&self, id: &PackId) -> Found {
        self.shelf
            .find(id, self.listed(id).map(|p| p.version.as_str()))
    }

    fn intact(&self, id: &PackId) -> Option<Installed> {
        match self.find(id) {
            Found::Intact(installed) => Some(*installed),
            _ => None,
        }
    }

    /// Whether the listed version of `pack` is installed and intact.
    fn is_current(&self, pack: &Pack) -> bool {
        self.intact(&pack.id)
            .is_some_and(|i| i.pack.version == pack.version)
    }

    fn known(&self, id: &PackId) -> Result<()> {
        if self.listed(id).is_some() || self.shelf.installed_ids().contains(id) {
            Ok(())
        } else {
            Err(ErrorCode::NotFound.into())
        }
    }

    /// The listed packs that `pack` needs, and `pack` last.
    fn with_helpers<'a>(&'a self, pack: &'a Pack) -> impl Iterator<Item = &'a Pack> {
        pack.requires
            .iter()
            .filter_map(|id| self.listed(id))
            .chain([pack])
    }

    /// What has to be put on disk to have the listed version of `pack`.
    pub fn missing(&self, pack: &Pack) -> Vec<Pack> {
        self.with_helpers(pack)
            .filter(|p| !self.is_current(p))
            .cloned()
            .collect()
    }

    /// How much of the download of `pack` is here, in percent, when some of it is.
    fn partial(&self, pack: &Pack) -> Option<u8> {
        let plan = self.missing(pack);
        let done: u64 = plan
            .iter()
            .flat_map(|p| &p.files)
            .map(|f| std::fs::metadata(self.shelf.part(&pack.id, f)).map_or(0, |m| m.len()))
            .sum();
        let total = plan.iter().map(Pack::download_bytes).sum();
        (done > 0).then(|| percent(done, total))
    }

    /// Puts checked downloads in place, unless the job was cancelled meanwhile.
    pub fn place(&self, id: &PackId, plan: &[Pack], cancel: &AtomicBool) -> Result<()> {
        for pack in plan {
            let stage = self.shelf.stage()?;
            install::unpack(&self.shelf, id, pack, &stage, cancel)
                .and_then(|()| {
                    let _state = self.lock();
                    if cancel.load(Ordering::SeqCst) {
                        return Err(ErrorCode::Cancelled.into());
                    }
                    self.shelf.commit(&stage, pack, &self.list)
                })
                .inspect_err(|_| {
                    // Half a large pack must not stay on a full disk.
                    let _ = std::fs::remove_dir_all(&stage);
                })?;
        }
        let _ = std::fs::remove_dir_all(self.shelf.downloads(id));
        Ok(())
    }

    /// A cancelled job that is still winding down does not count, so it can be asked for again.
    pub fn is_busy(state: &State, id: &PackId) -> bool {
        state
            .active
            .as_ref()
            .is_some_and(|a| a.id == *id && !a.cancel.load(Ordering::SeqCst))
            || state.queue.iter().any(|j| j.id == *id)
    }

    fn run(&self) {
        // The stall limit is kept by `Fetch`. This one, later, only ends a read nobody waits for.
        let client = Client::builder()
            // Sooner than the stall limit, to tell no connection from a silent one.
            .connect_timeout(self.options.stall_limit / 2)
            .timeout(self.options.stall_limit * 2)
            .build();
        loop {
            let job = {
                let mut state = self.lock();
                loop {
                    if state.closed {
                        return;
                    }
                    if let Some(job) = state.queue.pop_front() {
                        state.active = Some(Active {
                            id: job.id.clone(),
                            cancel: Arc::clone(&job.cancel),
                            status: PackStatus::Waiting,
                            removed: false,
                        });
                        break job;
                    }
                    state = self
                        .wake
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            };
            self.work(&job, client.as_ref());
        }
    }

    fn work(&self, job: &Job, client: std::result::Result<&Client, &reqwest::Error>) {
        let mut reached = 0;
        let result = client
            .map_err(|e| Error::with_detail(ErrorCode::DownloadFailed, e))
            .and_then(|client| self.install_job(job, client, &mut reached));
        let status = match result {
            Ok(()) => PackStatus::Installed {
                update_available: false,
            },
            Err(e) => {
                tracing::warn!(pack = %job.id, code = %e.code, "pack not installed");
                PackStatus::Stopped {
                    code: e.code,
                    percent: reached,
                }
            }
        };
        let mut state = self.lock();
        let removed = state.active.take().is_some_and(|a| a.removed);
        match status {
            PackStatus::Stopped { code, percent }
                if !removed && !Self::is_busy(&state, &job.id) =>
            {
                state.stopped.insert(job.id.clone(), (code, percent));
            }
            _ => {
                state.stopped.remove(&job.id);
            }
        }
        drop(state);
        report(job, status);
    }

    fn install_job(&self, job: &Job, client: &Client, reached: &mut u8) -> Result<()> {
        let pack = self.listed(&job.id).ok_or(ErrorCode::NotFound)?;
        let plan = self.missing(pack);
        install::check_space(&self.shelf, &job.id, &plan, self.options.free_bytes)?;
        std::fs::create_dir_all(self.shelf.downloads(&job.id)).map_err(disk::error)?;

        let total_bytes = plan.iter().map(Pack::download_bytes).sum();
        let fetch = Fetch {
            client,
            stall_limit: self.options.stall_limit,
            cancel: &job.cancel,
        };
        let mut before = 0;
        let mut told = None;
        for file in plan.iter().flat_map(|p| &p.files) {
            let part = self.shelf.part(&job.id, file);
            fetch.file(file, &part, &mut |have| {
                let done_bytes = before + have;
                *reached = percent(done_bytes, total_bytes);
                // A few hundred messages for a whole download are enough.
                let step = if done_bytes == total_bytes {
                    u64::MAX
                } else {
                    done_bytes / (total_bytes / 200).max(1)
                };
                if told != Some(step) {
                    told = Some(step);
                    self.tell(
                        job,
                        PackStatus::Downloading {
                            done_bytes,
                            total_bytes,
                        },
                    );
                }
            })?;
            before += file.download.bytes;
        }
        self.tell(job, PackStatus::Checking);
        self.place(&job.id, &plan, &job.cancel)
    }

    fn tell(&self, job: &Job, status: PackStatus) {
        if let Some(active) = self.lock().active.as_mut() {
            active.status = status.clone();
        }
        report(job, status);
    }

    /// Helpers that an installed or wanted pack still needs.
    fn needed(&self, state: &State) -> HashSet<PackId> {
        let installed = self.shelf.installed_ids().into_iter().filter_map(|id| {
            self.intact(&id)
                .map(|i| i.pack)
                .or_else(|| self.listed(&id).cloned())
        });
        let wanted = state
            .active
            .iter()
            .filter(|a| !a.cancel.load(Ordering::SeqCst))
            .map(|a| &a.id)
            .chain(state.queue.iter().map(|j| &j.id))
            .filter_map(|id| self.listed(id).cloned());
        installed.chain(wanted).flat_map(|p| p.requires).collect()
    }

    /// The installed pack with the files of its helpers, when all of them are intact.
    fn complete(&self, speech: Installed) -> Option<InstalledPack> {
        let mut files = engine_files(&speech);
        for id in &speech.pack.requires {
            files.extend(engine_files(&self.intact(id)?));
        }
        Some(InstalledPack {
            pack: speech.pack,
            dir: speech.dir,
            files,
            verified_at: speech.verified_at,
        })
    }
}

fn engine_files(installed: &Installed) -> Vec<EngineFile> {
    installed
        .pack
        .files
        .iter()
        .map(|f| EngineFile {
            role: f.role.clone(),
            path: installed.dir.join(&f.path),
        })
        .collect()
}

fn report(job: &Job, status: PackStatus) {
    // Nobody listening is not a reason to stop.
    let _ = job.progress.send(PackProgress {
        id: job.id.clone(),
        status,
    });
}

fn percent(done: u64, total: u64) -> u8 {
    (done.saturating_mul(100) / total.max(1)).min(100) as u8
}

impl PackManager for Packs {
    fn catalog(&self) -> Vec<Pack> {
        self.inner.catalog.clone()
    }

    fn status(&self, id: &PackId) -> Result<PackStatus> {
        let inner = &self.inner;
        inner.known(id)?;
        let state = inner.lock();
        if let Some(active) = state.active.as_ref().filter(|a| a.id == *id) {
            return Ok(active.status.clone());
        }
        if state.queue.iter().any(|j| j.id == *id) {
            return Ok(PackStatus::Waiting);
        }
        let stopped = state
            .stopped
            .get(id)
            .map(|&(code, percent)| PackStatus::Stopped { code, percent });
        let damaged = || PackStatus::Stopped {
            code: ErrorCode::PackDamaged,
            percent: 0,
        };
        Ok(match inner.find(id) {
            Found::Intact(installed) => {
                let listed = inner.listed(id);
                let update_available = listed.is_some_and(|p| !inner.missing(p).is_empty());
                if inner.complete(*installed).is_some() {
                    PackStatus::Installed { update_available }
                } else {
                    stopped.unwrap_or_else(damaged)
                }
            }
            Found::Damaged => stopped.unwrap_or_else(damaged),
            Found::Missing => stopped
                .or_else(|| {
                    // Left by an earlier run of the app.
                    inner
                        .listed(id)
                        .and_then(|p| inner.partial(p))
                        .map(|percent| PackStatus::Stopped {
                            code: ErrorCode::Cancelled,
                            percent,
                        })
                })
                .unwrap_or(PackStatus::Available),
        })
    }

    fn recommend(&self, languages: &[LanguageTag], memory_mb: u64) -> Vec<PackId> {
        choose::recommend(&self.inner.catalog, languages, memory_mb)
    }

    fn install(&self, id: &PackId, progress: Sender<PackProgress>) -> Result<()> {
        let inner = &self.inner;
        if inner.listed(id).is_none() {
            return Err(ErrorCode::NotFound.into());
        }
        let mut state = inner.lock();
        if Inner::is_busy(&state, id) {
            return Ok(());
        }
        state.stopped.remove(id);
        let job = Job {
            id: id.clone(),
            cancel: Arc::default(),
            progress,
        };
        // Never blocks while the lock is held.
        let _ = job.progress.try_send(PackProgress {
            id: job.id.clone(),
            status: PackStatus::Waiting,
        });
        state.queue.push_back(job);
        drop(state);
        inner.wake.notify_all();
        Ok(())
    }

    fn cancel(&self, id: &PackId) -> Result<()> {
        let inner = &self.inner;
        inner.known(id)?;
        let mut state = inner.lock();
        if let Some(active) = state.active.as_ref().filter(|a| a.id == *id) {
            active.cancel.store(true, Ordering::SeqCst);
        }
        if let Some(index) = state.queue.iter().position(|j| j.id == *id)
            && let Some(job) = state.queue.remove(index)
        {
            let percent = inner.listed(id).and_then(|p| inner.partial(p)).unwrap_or(0);
            let code = ErrorCode::Cancelled;
            state.stopped.insert(job.id.clone(), (code, percent));
            drop(state);
            report(&job, PackStatus::Stopped { code, percent });
        }
        Ok(())
    }

    fn import(&self, file: &Path) -> Result<PackId> {
        self.inner.import(file)
    }

    fn remove(&self, id: &PackId) -> Result<()> {
        let inner = &self.inner;
        inner.known(id)?;
        let requires: Vec<PackId> = match inner.intact(id) {
            Some(installed) => installed.pack.requires,
            None => inner
                .listed(id)
                .map(|p| p.requires.clone())
                .unwrap_or_default(),
        };
        let mut state = inner.lock();
        if inner.needed(&state).contains(id) {
            return Err(ErrorCode::Busy.into());
        }
        if let Some(active) = state.active.as_mut().filter(|a| a.id == *id) {
            active.cancel.store(true, Ordering::SeqCst);
            active.removed = true;
        }
        state.queue.retain(|j| j.id != *id);
        state.stopped.remove(id);
        inner.shelf.remove(id)?;
        let needed = inner.needed(&state);
        for helper in requires.iter().filter(|h| !needed.contains(h)) {
            inner.shelf.remove(helper)?;
        }
        Ok(())
    }

    fn installed(&self, id: &PackId) -> Option<InstalledPack> {
        let inner = &self.inner;
        inner.complete(inner.intact(id)?)
    }

    fn resolve(&self, languages: &[LanguageTag], choice: &ModelChoice) -> Result<InstalledPack> {
        let inner = &self.inner;
        let mut ids = inner.shelf.installed_ids();
        if let ModelChoice::Pack { id } = choice {
            ids.retain(|i| i == id);
        }
        // The default engine first, then the order of the list.
        ids.sort_by_key(|id| {
            let place = inner.catalog.iter().position(|p| p.id == *id);
            (
                place.map_or(1, |i| choose::rank(&inner.catalog[i])),
                place.unwrap_or(usize::MAX),
                id.clone(),
            )
        });
        let mut ready = Vec::new();
        let mut damaged = Vec::new();
        for id in ids {
            match inner.find(&id) {
                Found::Intact(installed) => match inner.complete(*installed) {
                    Some(pack) => ready.push(pack),
                    None => damaged.push(id),
                },
                Found::Damaged => damaged.push(id),
                Found::Missing => {}
            }
        }
        let speaks = |pack: &Pack, language: &LanguageTag| {
            pack.kind == PackKind::Speech && pack.supports(language)
        };
        for language in languages {
            // An installed larger engine was chosen for its accuracy, where it is offered.
            let best = ready
                .iter()
                .filter(|p| speaks(&p.pack, language))
                .min_by_key(|p| !choose::is_upgrade(&p.pack, language, inner.options.memory_mb));
            if let Some(pack) = best {
                return Ok(pack.clone());
            }
        }
        let spoken_by_damaged = damaged
            .iter()
            .filter_map(|id| inner.listed(id))
            .any(|p| languages.iter().any(|l| speaks(p, l)));
        Err(if spoken_by_damaged {
            ErrorCode::PackDamaged.into()
        } else {
            ErrorCode::LanguageMissing.into()
        })
    }
}
