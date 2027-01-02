use std::path::Path;
use std::sync::{Arc, Mutex};

use loosetype_contracts::*;

pub fn example_manifest() -> PackManifest {
    PackManifest::from_json(include_str!("../../contracts/fixtures/pack-manifest.json")).unwrap()
}

/// A pack as it looks after an install. The files do not exist.
pub fn installed(pack: Pack) -> InstalledPack {
    let dir = Path::new("packs").join(&pack.id.0);
    let files = pack
        .files
        .iter()
        .map(|f| EngineFile {
            role: f.role.clone(),
            path: dir.join(&f.path),
        })
        .collect();
    InstalledPack {
        pack,
        dir,
        files,
        verified_at: 0,
    }
}

/// Installs at once, unless told to fail. Clones share one state.
#[derive(Clone)]
pub struct FakePacks(Arc<Mutex<State>>);

struct State {
    catalog: Vec<Pack>,
    installed: Vec<PackId>,
    fail: Option<ErrorCode>,
}

impl Default for FakePacks {
    fn default() -> Self {
        Self::new(example_manifest().packs)
    }
}

impl FakePacks {
    pub fn new(catalog: Vec<Pack>) -> Self {
        Self(Arc::new(Mutex::new(State {
            catalog,
            installed: Vec::new(),
            fail: None,
        })))
    }

    pub fn with_installed(self, id: &str) -> Self {
        self.0.lock().unwrap().installed.push(id.into());
        self
    }

    pub fn fail_next(&self, code: ErrorCode) {
        self.0.lock().unwrap().fail = Some(code);
    }
}

impl State {
    fn known(&self, id: &PackId) -> Result<&Pack> {
        self.catalog
            .iter()
            .find(|p| p.id == *id)
            .ok_or(ErrorCode::NotFound.into())
    }
}

impl PackManager for FakePacks {
    fn catalog(&self) -> Vec<Pack> {
        self.0.lock().unwrap().catalog.clone()
    }

    fn status(&self, id: &PackId) -> Result<PackStatus> {
        let state = self.0.lock().unwrap();
        state.known(id)?;
        Ok(if state.installed.contains(id) {
            PackStatus::Installed {
                update_available: false,
            }
        } else {
            PackStatus::Available
        })
    }

    fn recommend(&self, languages: &[LanguageTag], memory_mb: u64) -> Vec<PackId> {
        let state = self.0.lock().unwrap();
        let mut ids: Vec<PackId> = Vec::new();
        for language in languages {
            let fits = |p: &&Pack| {
                p.kind == PackKind::Speech
                    && p.supports(language)
                    && u64::from(p.memory_mb) * 4 <= memory_mb
            };
            if let Some(pack) = state.catalog.iter().find(fits)
                && !ids.contains(&pack.id)
            {
                ids.push(pack.id.clone());
            }
        }
        ids
    }

    fn install(&self, id: &PackId, progress: Sender<PackProgress>) -> Result<()> {
        let mut state = self.0.lock().unwrap();
        let total_bytes = state.known(id)?.download_bytes();
        let send = |status| {
            let _ = progress.send(PackProgress {
                id: id.clone(),
                status,
            });
        };
        send(PackStatus::Downloading {
            done_bytes: total_bytes / 2,
            total_bytes,
        });
        if let Some(code) = state.fail.take() {
            send(PackStatus::Stopped {
                code,
                percent: 50,
                retrying: false,
            });
            return Ok(());
        }
        send(PackStatus::Checking);
        state.installed.push(id.clone());
        send(PackStatus::Installed {
            update_available: false,
        });
        Ok(())
    }

    fn cancel(&self, id: &PackId) -> Result<()> {
        self.0.lock().unwrap().known(id).map(|_| ())
    }

    fn resume(&self, _progress: Sender<PackProgress>) -> Result<()> {
        Ok(())
    }

    fn import(&self, _file: &Path) -> Result<PackId> {
        Err(ErrorCode::HashMismatch.into())
    }

    fn remove(&self, id: &PackId) -> Result<()> {
        self.0.lock().unwrap().installed.retain(|i| i != id);
        Ok(())
    }

    fn installed(&self, id: &PackId) -> Option<InstalledPack> {
        let state = self.0.lock().unwrap();
        let pack = state.known(id).ok()?;
        state
            .installed
            .contains(id)
            .then(|| installed(pack.clone()))
    }

    fn resolve(&self, languages: &[LanguageTag], choice: &ModelChoice) -> Result<InstalledPack> {
        let state = self.0.lock().unwrap();
        let allowed = |p: &&Pack| {
            state.installed.contains(&p.id)
                && match choice {
                    ModelChoice::Automatic => true,
                    ModelChoice::Pack { id } => *id == p.id,
                }
        };
        let mut ready = languages.iter().flat_map(|l| {
            state
                .catalog
                .iter()
                .filter(allowed)
                .filter(|p| p.supports(l))
        });
        ready
            .next()
            .cloned()
            .map(installed)
            .ok_or(ErrorCode::LanguageMissing.into())
    }
}
