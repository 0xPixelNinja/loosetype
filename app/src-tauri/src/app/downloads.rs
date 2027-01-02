//! Language files: the list, the downloads and their place on the bar.

use std::sync::Arc;

use loosetype_contracts::*;

use super::{Inner, lock};

impl Inner {
    pub fn packs(&self) -> Result<Vec<PackView>> {
        let packs = &self.services.packs;
        let languages = self.store.settings()?.dictation_languages;
        let recommended = packs.recommend(&languages, self.computer.memory_mb.into());
        packs
            .catalog()
            .into_iter()
            .filter(|pack| pack.kind == PackKind::Speech)
            .map(|pack| {
                Ok(PackView {
                    status: packs.status(&pack.id)?,
                    download_bytes: pack.download_bytes(),
                    recommended: recommended.contains(&pack.id),
                    pack,
                })
            })
            .collect()
    }

    pub fn download(self: &Arc<Self>, id: &PackId) -> Result<()> {
        // The bar said that the language is missing, so it also shows the download.
        let missing = match lock(&self.board).current() {
            BarState::LanguageMissing { language } if self.speaks(id, language) => {
                Some(language.clone())
            }
            _ => None,
        };
        // Before it starts: a download can end at once, and its end takes this message away.
        if let Some(language) = missing.clone() {
            self.show(BarState::Downloading {
                language,
                percent: 0,
            });
        }
        let started = self.services.packs.install(id, self.downloads.clone());
        if started.is_err()
            && let Some(language) = missing
        {
            self.show(BarState::LanguageMissing { language });
        }
        started
    }

    /// Fetches the language detector, if the user has come to need it. A download that stopped is
    /// tried again.
    pub fn get_detector(self: &Arc<Self>) {
        let Ok(settings) = self.store.settings() else {
            return;
        };
        if settings.dictation_languages.len() < 2 {
            return;
        }
        let (packs, id) = (&self.services.packs, PackId::from(DETECTOR_PACK));
        // One that waits for its next try keeps its pause.
        if matches!(
            packs.status(&id),
            Ok(PackStatus::Installed { .. } | PackStatus::Stopped { retrying: true, .. })
        ) {
            return;
        }
        if let Err(error) = packs.install(&id, self.downloads.clone()) {
            tracing::warn!(code = %error.code, "language detector not downloaded");
        }
    }

    pub fn downloaded(self: &Arc<Self>, progress: PackProgress) {
        // The detector is fetched without a word.
        if progress.id.0 == DETECTOR_PACK {
            return;
        }
        let shown = match lock(&self.board).current() {
            BarState::Downloading { language, percent } => Some((language.clone(), *percent)),
            _ => None,
        };
        if let Some((language, shown)) = shown
            && self.speaks(&progress.id, &language)
        {
            match progress.status {
                PackStatus::Downloading {
                    done_bytes,
                    total_bytes,
                } => {
                    let percent = (done_bytes * 100 / total_bytes.max(1)).min(100) as u8;
                    if percent != shown {
                        self.show(BarState::Downloading { language, percent });
                    }
                }
                PackStatus::Stopped {
                    code: ErrorCode::Offline,
                    ..
                } => self.show(BarState::Offline),
                PackStatus::Installed { .. }
                | PackStatus::Stopped { .. }
                | PackStatus::Available => self.clear_bar(),
                PackStatus::Waiting | PackStatus::Checking => {}
            }
        }
        self.emit(AppEvent::Pack { progress });
    }

    fn speaks(&self, id: &PackId, language: &LanguageTag) -> bool {
        let catalog = self.services.packs.catalog();
        catalog
            .iter()
            .any(|pack| pack.id == *id && pack.supports(language))
    }

    /// Frees the disk from packs for languages the user no longer speaks. The chosen model stays,
    /// and helpers go with the last pack that needs them.
    pub fn remove_unused_packs(&self) -> Result<()> {
        let _one = lock(&self.changing);
        let settings = self.store.settings()?;
        let languages = &settings.dictation_languages;
        if !settings.setup_done || languages.is_empty() {
            return Ok(());
        }
        for InstalledPack { pack, .. } in self.store.installed_packs()? {
            let is_chosen = matches!(&settings.model, ModelChoice::Pack { id } if *id == pack.id);
            let is_spoken = languages.iter().any(|language| pack.supports(language));
            if pack.kind == PackKind::Speech && !is_chosen && !is_spoken {
                self.services.packs.remove(&pack.id)?;
                self.emit(AppEvent::Pack {
                    progress: PackProgress {
                        id: pack.id,
                        status: PackStatus::Available,
                    },
                });
            }
        }
        Ok(())
    }

    pub fn remove_pack(&self, id: PackId) -> Result<()> {
        // The engine keeps its files open, and ending it would end a dictation too.
        if self.session(|session| session.is_busy())? {
            return Err(ErrorCode::Busy.into());
        }
        self.services.transcriber.unload();
        self.services.packs.remove(&id)?;
        self.emit(AppEvent::Pack {
            progress: PackProgress {
                id,
                status: PackStatus::Available,
            },
        });
        Ok(())
    }
}
