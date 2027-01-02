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
        self.services.packs.install(id, self.downloads.clone())?;
        // The bar said that the language is missing, so it also shows the download.
        let missing = match lock(&self.board).current() {
            BarState::LanguageMissing { language } => Some(language.clone()),
            _ => None,
        };
        if let Some(language) = missing
            && self.speaks(id, &language)
        {
            self.show(BarState::Downloading {
                language,
                percent: 0,
            });
        }
        Ok(())
    }

    pub fn downloaded(self: &Arc<Self>, progress: PackProgress) {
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

    pub fn remove_pack(&self, id: PackId) -> Result<()> {
        // The engine keeps its files open, and ending it would end a dictation too.
        if matches!(
            self.session(|session| session.bar_state())?,
            BarState::Listening { .. } | BarState::Working
        ) {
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
