use loosetype_contracts::*;

use super::{App, lock};

const PROBLEM_FORM: &str = "https://github.com/0xPixelNinja/loosetype/issues/new?template=bug.yml";

impl AppService for App {
    fn subscribe(&self) -> Receiver<AppEvent> {
        let (sender, receiver) = unbounded();
        lock(&self.0.listeners).push(sender);
        receiver
    }

    fn app_info(&self) -> Result<AppInfo> {
        let platform = Platform::current();
        let computer = &self.0.computer;
        Ok(AppInfo {
            version: computer.about.app_version.as_str().to_owned(),
            api_version: APP_API_VERSION,
            platform,
            suggested_shortcuts: platform.suggested_shortcuts(),
            memory_mb: computer.memory_mb,
        })
    }

    fn settings(&self) -> Result<Settings> {
        self.0.settings()
    }

    fn change_setting(&self, change: SettingChange) -> Result<Settings> {
        self.0.change(change)
    }

    fn login_blocked(&self) -> Result<bool> {
        let asked = self.0.store.settings()?;
        Ok(asked.setup_done && asked.start_at_login && !self.0.starts_at_login(&asked))
    }

    fn shortcut_problem(&self) -> Result<Option<ErrorCode>> {
        Ok(*lock(&self.0.shortcut_problem))
    }

    fn pause_shortcuts(&self, paused: bool) -> Result<()> {
        self.0.pause_shortcuts(paused)
    }

    fn bar_state(&self) -> Result<BarState> {
        Ok(lock(&self.0.board).current().clone())
    }

    fn place_bar(&self, placement: BarPlacement) -> Result<()> {
        self.0.place_bar(placement)
    }

    fn drag_bar(&self) -> Result<()> {
        self.0.drag_bar()
    }

    fn start_dictation(&self, press_to_stop: bool) -> Result<()> {
        self.0
            .session(|session| session.start_dictation(press_to_stop))
    }

    fn keep_listening(&self) -> Result<()> {
        self.0.session(|session| session.keep_listening())
    }

    fn stop_dictation(&self) -> Result<()> {
        self.0.session(|session| session.stop_dictation())
    }

    fn cancel_dictation(&self) -> Result<()> {
        self.0.session(|session| session.cancel_dictation())
    }

    fn undo_cancel(&self, id: DictationId) -> Result<()> {
        self.0.session(|session| session.undo_cancel(id))
    }

    /// Always a copy: no part can take back what it typed.
    fn use_original(&self, id: DictationId) -> Result<()> {
        let last = self.0.store.last().filter(|last| last.id == id);
        let original = match last {
            Some(last) => Some(last.original),
            None => self.0.store.dictation(&id)?.original,
        };
        let original = original.ok_or(ErrorCode::NotFound)?;
        self.0.copy_and_show(id, &original)
    }

    fn copy_last(&self) -> Result<()> {
        let kept = self.0.store.history(&HistoryQuery::default())?.items;
        let kept = kept.into_iter().find_map(|dictation| {
            let text = dictation.cleaned.or(dictation.original)?;
            (!text.expose().trim().is_empty()).then_some((dictation.id, text))
        });
        let last = self.0.store.last().map(|last| (last.id, last.text));
        // Ids sort by the time they were spoken.
        let newest = [kept, last]
            .into_iter()
            .flatten()
            .max_by(|a, b| a.0.cmp(&b.0));
        let (id, text) = newest.ok_or(ErrorCode::NotFound)?;
        self.0.copy_and_show(id, &text)
    }

    fn open_bar_menu(&self) -> Result<()> {
        let menu = self.0.with_view(|view| view.for_bar())?;
        self.0.shell.show_bar_menu(menu)
    }

    fn history(&self, query: HistoryQuery) -> Result<HistoryPage> {
        self.0.store.history(&query)
    }

    fn dictation(&self, id: DictationId) -> Result<Dictation> {
        self.0.store.dictation(&id)
    }

    fn copy_text(&self, id: DictationId, version: TextVersion) -> Result<()> {
        let dictation = self.0.store.dictation(&id)?;
        let text = match version {
            TextVersion::Original => dictation.original,
            TextVersion::Cleaned => dictation.cleaned.or(dictation.original),
        };
        match self.0.copy(&text.ok_or(ErrorCode::NotFound)?) {
            Delivery::Failed { code } => Err(code.into()),
            _ => Ok(()),
        }
    }

    fn retry_dictation(&self, id: DictationId, language: Option<LanguageTag>) -> Result<()> {
        self.0
            .session(|session| session.retry_dictation(id, language))
    }

    fn delete_dictation(&self, id: DictationId) -> Result<()> {
        // No session while quitting, and then nothing is delivered anyway.
        let _ = self
            .0
            .session(|session| session.forget_dictation(Some(id.clone())));
        self.0.store.delete(&id, self.0.now())?;
        self.0.emit(AppEvent::HistoryChanged);
        Ok(())
    }

    fn undo_delete(&self, id: DictationId) -> Result<()> {
        self.0.store.undo_delete(&id)?;
        self.0.emit(AppEvent::HistoryChanged);
        Ok(())
    }

    fn delete_history(&self) -> Result<()> {
        let _ = self.0.session(|session| session.forget_dictation(None));
        self.0.store.delete_all()?;
        self.0.emit(AppEvent::HistoryChanged);
        Ok(())
    }

    fn context_read(&self, id: DictationId) -> Result<Option<ContextResult>> {
        self.0.store.context(&id)
    }

    fn count_expired(&self, retention_days: u16) -> Result<u32> {
        self.0.store.count_expired(retention_days, self.0.now())
    }

    fn recording(&self, id: DictationId) -> Result<EncodedAudio> {
        self.0.store.audio(&id)
    }

    fn dictionary(&self) -> Result<Vec<DictionaryEntry>> {
        self.0.store.dictionary()
    }

    fn add_word(&self, draft: DictionaryDraft) -> Result<DictionaryEntry> {
        let entry = self.0.store.add_word(&draft, self.0.now())?;
        self.0.emit(AppEvent::DictionaryChanged);
        Ok(entry)
    }

    fn change_word(&self, id: i64, draft: DictionaryDraft) -> Result<DictionaryEntry> {
        let entry = self.0.store.change_word(id, &draft)?;
        self.0.emit(AppEvent::DictionaryChanged);
        Ok(entry)
    }

    fn remove_word(&self, id: i64) -> Result<()> {
        self.0.store.remove_word(id)?;
        self.0.emit(AppEvent::DictionaryChanged);
        Ok(())
    }

    fn undo_remove_word(&self, id: i64) -> Result<()> {
        self.0.store.undo_remove_word(id)?;
        self.0.emit(AppEvent::DictionaryChanged);
        Ok(())
    }

    fn packs(&self) -> Result<Vec<PackView>> {
        self.0.packs()
    }

    fn recommend_packs(&self, languages: Vec<LanguageTag>) -> Result<Vec<PackId>> {
        let memory_mb = self.0.computer.memory_mb.into();
        Ok(self.0.services.packs.recommend(&languages, memory_mb))
    }

    fn download_pack(&self, id: PackId) -> Result<()> {
        self.0.download(&id)
    }

    fn cancel_download(&self, id: PackId) -> Result<()> {
        self.0.services.packs.cancel(&id)
    }

    fn import_pack(&self) -> Result<Option<PackId>> {
        let Some(file) = self.0.shell.pick_file() else {
            return Ok(None);
        };
        let id = self.0.services.packs.import(&file)?;
        let status = self.0.services.packs.status(&id)?;
        self.0.emit(AppEvent::Pack {
            progress: PackProgress {
                id: id.clone(),
                status,
            },
        });
        Ok(Some(id))
    }

    fn remove_pack(&self, id: PackId) -> Result<()> {
        self.0.remove_pack(id)
    }

    fn microphones(&self) -> Result<Vec<Device>> {
        lock(&self.0.devices).devices()
    }

    fn permissions(&self) -> Result<Vec<PermissionStatus>> {
        Ok(self.0.permissions())
    }

    fn request_permission(&self, capability: Capability) -> Result<()> {
        self.0.services.permissions.request(capability)
    }

    fn open_permission_settings(&self, capability: Capability) -> Result<()> {
        self.0.services.permissions.open_settings(capability)
    }

    fn open_screen(&self, screen: Screen) -> Result<()> {
        self.0.shell.open(screen);
        Ok(())
    }

    fn update_state(&self) -> Result<UpdateState> {
        Ok(self.0.updates.state())
    }

    fn check_for_update(&self) -> Result<UpdateState> {
        self.0.check_for_update(true)
    }

    fn restart_to_update(&self) -> Result<()> {
        self.0.restart_to_update()
    }

    fn restart(&self) -> Result<()> {
        self.0.restart()
    }

    fn report_problem(&self) -> Result<()> {
        let about = &self.0.computer.about;
        let system = match Platform::current() {
            Platform::Windows => "Windows",
            Platform::Mac => "macOS",
            Platform::Linux => "Linux",
        };
        self.0.shell.open_address(&format!(
            "{PROBLEM_FORM}&version={}&system={system}%20{}",
            about.app_version.as_str(),
            about.system_version.as_str(),
        ))
    }

    fn sent_reports(&self) -> Result<Vec<SentReport>> {
        self.0.reporter.sent()
    }

    fn report_fault(&self, fault: ScreenFault) -> Result<()> {
        self.0.faults.screen(fault)
    }
}
