use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use loosetype_contracts::*;

use crate::{
    FakeAudio, FakeDesktop, FakePacks, FakeStartup, MemoryStore, WavCodec, installed, samples,
};

/// What the next dictations run into.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scene {
    #[default]
    Normal,
    /// Setup is not done and nothing is installed or saved.
    FirstRun,
    WindowChanged,
    NoAccess,
    NoMicrophone,
    LanguageMissing,
    PasswordField,
    EngineCrash,
    NoSound,
    TimeAlmostUp,
    /// Too many dictations wait, so every start is refused.
    Busy,
    /// A check finds an update and downloads it.
    Update,
    /// The same, and the download fails.
    UpdateFailed,
}

impl Scene {
    /// The names for `LOOSETYPE_SCENE`.
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "normal" => Self::Normal,
            "first_run" => Self::FirstRun,
            "window_changed" => Self::WindowChanged,
            "no_access" => Self::NoAccess,
            "no_microphone" => Self::NoMicrophone,
            "language_missing" => Self::LanguageMissing,
            "password_field" => Self::PasswordField,
            "engine_crash" => Self::EngineCrash,
            "no_sound" => Self::NoSound,
            "time_almost_up" => Self::TimeAlmostUp,
            "busy" => Self::Busy,
            "update" => Self::Update,
            "update_failed" => Self::UpdateFailed,
            _ => return None,
        })
    }
}

const ORIGINAL: &str = "um so the meeting with Priya moved to thursday at three, can you uh bring \
                        the signed copies";
const CLEANED: &str =
    "The meeting with Priya moved to Thursday at three. Can you bring the signed copies?";
const WORK_MS: u64 = 950;

/// The whole app without a microphone, an engine or a disk. Every command works and every event
/// is sent, so screens can be built on it.
pub struct FakeApp(Arc<Inner>);

struct Inner {
    scene: Scene,
    store: MemoryStore,
    packs: FakePacks,
    desktop: FakeDesktop,
    bar: Mutex<BarState>,
    listeners: Mutex<Vec<Sender<AppEvent>>>,
    /// Goes up with each recording and each message on the bar, so that a late thread knows it is
    /// no longer wanted.
    turn: AtomicU64,
    started: Mutex<Instant>,
    /// The turns of finished recordings that are not delivered yet.
    waiting: Mutex<Vec<(u64, LanguageTag)>>,
    /// Kept in memory only, for a retention of 0.
    last: Mutex<Option<Dictation>>,
    startup: FakeStartup,
    update: Mutex<UpdateState>,
}

impl FakeApp {
    pub fn new(scene: Scene) -> Self {
        let packs = FakePacks::new(catalog()).with_installed("example-vad");
        let app = Self(Arc::new(Inner {
            scene,
            store: MemoryStore::default(),
            packs: if scene == Scene::FirstRun {
                packs
            } else {
                packs.with_installed("example-en-uk")
            },
            desktop: FakeDesktop::default(),
            bar: Mutex::default(),
            listeners: Mutex::default(),
            turn: AtomicU64::new(0),
            started: Mutex::new(Instant::now()),
            waiting: Mutex::default(),
            last: Mutex::default(),
            startup: FakeStartup::default(),
            update: Mutex::default(),
        }));
        if scene == Scene::FirstRun {
            return app;
        }
        if scene == Scene::NoAccess {
            for capability in [Capability::SendPaste, Capability::ReadContext] {
                app.0.desktop.set_grant(capability, Grant::Denied);
            }
        }
        app.0.add_history();
        let words = [("Priya Raman", None), ("Reykjavík", Some("rake ya vick"))];
        for (term, sounds_like) in words {
            let draft = DictionaryDraft {
                term: term.into(),
                sounds_like: sounds_like.map(Private::from),
                language: None,
            };
            app.0.store.add_word(&draft, now()).unwrap();
        }
        let mut settings = app.0.store.settings().unwrap();
        settings.setup_done = true;
        settings.dictation_languages = vec![LanguageTag::parse("en").unwrap()];
        app.0.store.save_settings(&settings).unwrap();
        app
    }
}

impl FakeApp {
    /// The system's own switch for starting at login.
    pub fn startup(&self) -> FakeStartup {
        self.0.startup.clone()
    }

    /// The clipboard and the windows that this app works on.
    pub fn desktop(&self) -> FakeDesktop {
        self.0.desktop.clone()
    }
}

fn now() -> i64 {
    SystemClock::default().now_ms()
}

fn catalog() -> Vec<Pack> {
    let mut packs = crate::example_manifest().packs;
    let others: [(&str, &[&str]); 5] = [
        ("example-es-it-pt", &["es", "it", "pt"]),
        ("example-fr-de", &["fr", "de"]),
        ("example-ar", &["ar"]),
        ("example-ja", &["ja"]),
        ("example-hi", &["hi"]),
    ];
    for (id, languages) in others {
        let mut pack = packs[1].clone();
        pack.id = id.into();
        pack.languages = languages
            .iter()
            .map(|l| LanguageTag::parse(l).unwrap())
            .collect();
        packs.push(pack);
    }
    packs
}

impl Inner {
    fn emit(&self, event: AppEvent) {
        self.listeners
            .lock()
            .unwrap()
            .retain(|l| l.send(event.clone()).is_ok());
    }

    fn set_bar(&self, state: BarState) {
        *self.bar.lock().unwrap() = state.clone();
        self.emit(AppEvent::Bar { state });
    }

    fn next_turn(&self) -> u64 {
        self.turn.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn is_current(&self, turn: u64) -> bool {
        self.turn.load(Ordering::SeqCst) == turn
    }

    fn is_listening(&self) -> bool {
        matches!(*self.bar.lock().unwrap(), BarState::Listening { .. })
    }

    fn save(
        &self,
        started_at: i64,
        language: LanguageTag,
        app: &str,
        (original, cleaned): (&str, &str),
    ) -> DictationId {
        let new = NewDictation {
            id: DictationId::generate(),
            started_at,
            app_id: Some(Private::new(format!("org.example.{}", app.to_lowercase()))),
            app_name: Some(app.into()),
            error: None,
        };
        let audio = WavCodec.encode(&samples::speech_like(3_000)).unwrap();
        self.store
            .save_recording(&new, &audio, self.settings().retention_days)
            .unwrap();
        let transcript = Transcript {
            text: original.into(),
            language,
            took_ms: 150,
        };
        let pack = installed(catalog().remove(1));
        self.store
            .save_transcript(&new.id, &transcript, Some(&cleaned.into()), &pack)
            .unwrap();
        new.id
    }

    fn add_history(&self) {
        let hour = 3_600_000;
        // Oldest first, because ids sort by the time they were made.
        let rows = [
            (
                200,
                "Documents",
                "the trains to uh Gdańsk were late",
                "The trains to Gdańsk were late.",
            ),
            (50, "Notes", "", ""),
            (
                30,
                "Chat",
                "um see you at the station",
                "See you at the station.",
            ),
            (2, "Mail", ORIGINAL, CLEANED),
        ];
        for (hours_ago, app, original, cleaned) in rows {
            let id = self.save(
                now() - hours_ago * hour,
                self.language(),
                app,
                (original, cleaned),
            );
            if original.is_empty() {
                let code = ErrorCode::MicrophoneLost;
                self.store.save_failure(&id, code).unwrap();
                continue;
            }
            self.store.save_delivery(&id, Delivery::Read).unwrap();
            let context = ContextResult::Text {
                before: "Hi Priya Raman, ".into(),
                selected: "".into(),
                after: "".into(),
            };
            self.store.save_context(&id, &context).unwrap();
        }
    }

    fn settings(&self) -> Settings {
        self.store.settings().unwrap()
    }

    fn language(&self) -> LanguageTag {
        let chosen = self.settings().dictation_languages.into_iter().next();
        chosen.unwrap_or_else(|| LanguageTag::parse("en").unwrap())
    }

    /// Shows a message, and after its time what comes next.
    fn show(self: &Arc<Self>, state: BarState) {
        let turn = self.next_turn();
        let shown_ms = state.shown_ms().unwrap_or_default();
        self.set_bar(state);
        let app = Arc::clone(self);
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(shown_ms.into()));
            if app.is_current(turn) {
                let idle = app.waiting.lock().unwrap().is_empty();
                app.set_bar(if idle {
                    BarState::Idle
                } else {
                    BarState::Working
                });
            }
        });
    }

    fn send_levels(&self, turn: u64) {
        let mut step = 0.0_f32;
        while self.is_current(turn) && self.is_listening() {
            let wave = (step * 0.37).sin() * 40.0 + (step * 0.61).sin() * 30.0 + 35.0;
            self.emit(AppEvent::Level {
                percent: if self.scene == Scene::NoSound {
                    0
                } else {
                    wave.clamp(0.0, 100.0) as u8
                },
            });
            step += 1.0;
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn remember(&self, id: &DictationId) -> Result<()> {
        *self.last.lock().unwrap() = Some(self.store.dictation(id)?);
        Ok(())
    }

    fn set_update(&self, state: UpdateState) {
        *self.update.lock().unwrap() = state.clone();
        self.emit(AppEvent::Update { state });
    }

    fn forget(&self, id: &DictationId) {
        self.last.lock().unwrap().take_if(|last| last.id == *id);
    }

    fn finish(self: &Arc<Self>, turn: u64) {
        thread::sleep(Duration::from_millis(WORK_MS));
        let language = {
            let mut waiting = self.waiting.lock().unwrap();
            let Some(place) = waiting.iter().position(|(w, _)| *w == turn) else {
                return;
            };
            waiting.remove(place).1
        };
        let id = self.save(now(), language, "Mail", (ORIGINAL, CLEANED));
        let delivery = match self.scene {
            Scene::WindowChanged => Delivery::CopiedOnly {
                reason: CopyReason::WindowChanged,
            },
            Scene::NoAccess => Delivery::CopiedOnly {
                reason: CopyReason::NoAccess,
            },
            Scene::EngineCrash => Delivery::Failed {
                code: ErrorCode::EngineCrashed,
            },
            _ => Delivery::Read,
        };
        match delivery {
            Delivery::Failed { code } => self.store.save_failure(&id, code).unwrap(),
            _ => {
                self.remember(&id).unwrap();
                self.store.save_delivery(&id, delivery).unwrap();
            }
        }
        let can_use_original = self.settings().cleanup == Cleanup::Light;
        if !self.is_listening() {
            self.show(BarState::after(delivery, id, can_use_original));
        }
        self.emit(AppEvent::HistoryChanged);
    }
}

impl AppService for FakeApp {
    fn subscribe(&self) -> Receiver<AppEvent> {
        let (sender, receiver) = unbounded();
        self.0.listeners.lock().unwrap().push(sender);
        receiver
    }

    fn app_info(&self) -> Result<AppInfo> {
        let platform = Platform::current();
        Ok(AppInfo {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            api_version: APP_API_VERSION,
            platform,
            suggested_shortcuts: platform.suggested_shortcuts(),
            memory_mb: 8_192,
        })
    }

    fn settings(&self) -> Result<Settings> {
        self.0.store.settings()
    }

    fn change_setting(&self, change: SettingChange) -> Result<Settings> {
        let mut settings = self.0.store.settings()?;
        if let SettingChange::StartAtLogin(on) = change {
            self.0.startup.set(on)?;
            settings.start_at_login = self.0.startup.is_set()?;
        } else {
            settings.apply(change);
        }
        self.0.store.save_settings(&settings)?;
        self.0.store.set_retention(settings.retention_days)?;
        self.0.emit(AppEvent::Settings {
            settings: settings.clone(),
        });
        if let BarState::Listening {
            language,
            press_to_stop,
            hint,
        } = self.bar_state()?
            && language != self.0.language()
        {
            let language = self.0.language();
            self.0.set_bar(BarState::Listening {
                language,
                press_to_stop,
                hint,
            });
        }
        Ok(settings)
    }

    fn login_blocked(&self) -> Result<bool> {
        Ok(self.0.startup.is_blocked())
    }

    fn shortcut_problem(&self) -> Result<Option<ErrorCode>> {
        Ok(None)
    }

    fn pause_shortcuts(&self, _paused: bool) -> Result<()> {
        Ok(())
    }

    fn bar_state(&self) -> Result<BarState> {
        Ok(self.0.bar.lock().unwrap().clone())
    }

    fn drag_bar(&self) -> Result<()> {
        Ok(())
    }

    fn place_bar(&self, _placement: BarPlacement) -> Result<()> {
        Ok(())
    }

    fn start_dictation(&self, press_to_stop: bool) -> Result<()> {
        let app = &self.0;
        if app.is_listening() {
            return Err(ErrorCode::Busy.into());
        }
        let too_many = app.waiting.lock().unwrap().len() >= limits::MAX_WAITING;
        if too_many || app.scene == Scene::Busy {
            app.show(BarState::Busy);
            return Err(ErrorCode::Busy.into());
        }
        let language = app.language();
        match app.scene {
            Scene::NoMicrophone => app.show(BarState::NoMicrophone),
            Scene::LanguageMissing => app.show(BarState::LanguageMissing { language }),
            Scene::PasswordField => app.show(BarState::PasswordField),
            scene => {
                let hint = match scene {
                    Scene::NoSound => Some(ListeningHint::NoSound {
                        microphone: FakeAudio::device().name,
                    }),
                    Scene::TimeAlmostUp => Some(ListeningHint::TimeAlmostUp),
                    _ => None,
                };
                let turn = app.next_turn();
                *app.started.lock().unwrap() = Instant::now();
                app.set_bar(BarState::Listening {
                    language,
                    press_to_stop,
                    hint,
                });
                let app = Arc::clone(app);
                thread::spawn(move || app.send_levels(turn));
            }
        }
        Ok(())
    }

    fn keep_listening(&self) -> Result<()> {
        if let BarState::Listening { language, hint, .. } = self.bar_state()? {
            self.0.set_bar(BarState::Listening {
                language,
                press_to_stop: true,
                hint,
            });
        }
        Ok(())
    }

    fn stop_dictation(&self) -> Result<()> {
        if self.0.is_listening() {
            let app = Arc::clone(&self.0);
            let turn = app.turn.load(Ordering::SeqCst);
            app.waiting.lock().unwrap().push((turn, app.language()));
            app.set_bar(BarState::Working);
            thread::spawn(move || app.finish(turn));
        }
        Ok(())
    }

    fn cancel_dictation(&self) -> Result<()> {
        let app = &self.0;
        let long =
            app.started.lock().unwrap().elapsed().as_millis() >= u128::from(limits::CANCEL_KEEP_MS);
        let cancelled = app.is_listening() || app.waiting.lock().unwrap().pop().is_some();
        if cancelled && long {
            let id = app.save(now(), app.language(), "Mail", (ORIGINAL, CLEANED));
            app.store.delete(&id, now())?;
            app.show(BarState::Cancelled { id });
        } else if cancelled {
            app.show(BarState::Idle);
        }
        Ok(())
    }

    fn undo_cancel(&self, id: DictationId) -> Result<()> {
        self.0.store.undo_delete(&id)?;
        self.retry_dictation(id.clone(), None)?;
        let reason = CopyReason::Requested;
        self.0.show(BarState::Copied { id, reason });
        Ok(())
    }

    fn use_original(&self, id: DictationId) -> Result<()> {
        let is_last = self
            .0
            .last
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|last| last.id == id);
        if !is_last {
            self.0.store.dictation(&id)?;
        }
        self.0.set_bar(BarState::Typed {
            id,
            can_use_original: false,
        });
        Ok(())
    }

    fn copy_last(&self) -> Result<()> {
        let app = &self.0;
        let text_of = |d: &Dictation| {
            let text = d.cleaned.clone().or(d.original.clone());
            text.filter(|text| !text.expose().is_empty())
        };
        let newest = app.last.lock().unwrap().clone().into_iter();
        let history = app.store.history(&HistoryQuery::default())?.items;
        let (id, text) = newest
            .chain(history)
            .find_map(|d| text_of(&d).map(|text| (d.id, text)))
            .ok_or(ErrorCode::NotFound)?;
        let reason = CopyReason::Requested;
        let mode = DeliverMode::CopyOnly { reason };
        app.desktop.deliver(&text, &app.desktop.snapshot(), mode);
        app.show(BarState::Copied { id, reason });
        Ok(())
    }

    fn open_bar_menu(&self) -> Result<()> {
        Ok(())
    }

    fn history(&self, query: HistoryQuery) -> Result<HistoryPage> {
        self.0.store.history(&query)
    }

    fn dictation(&self, id: DictationId) -> Result<Dictation> {
        self.0.store.dictation(&id)
    }

    fn copy_text(&self, id: DictationId, _version: TextVersion) -> Result<()> {
        self.0.store.dictation(&id).map(|_| ())
    }

    fn retry_dictation(&self, id: DictationId, _language: Option<LanguageTag>) -> Result<()> {
        let delivery = Delivery::CopiedOnly {
            reason: CopyReason::Requested,
        };
        self.0.remember(&id)?;
        self.0.store.save_delivery(&id, delivery)?;
        self.0.emit(AppEvent::HistoryChanged);
        Ok(())
    }

    fn delete_dictation(&self, id: DictationId) -> Result<()> {
        self.0.store.delete(&id, now())?;
        self.0.forget(&id);
        self.0.emit(AppEvent::HistoryChanged);
        Ok(())
    }

    fn undo_delete(&self, id: DictationId) -> Result<()> {
        self.0.store.undo_delete(&id)?;
        self.0.emit(AppEvent::HistoryChanged);
        Ok(())
    }

    fn delete_history(&self) -> Result<()> {
        self.0.store.delete_all()?;
        *self.0.last.lock().unwrap() = None;
        self.0.emit(AppEvent::HistoryChanged);
        Ok(())
    }

    fn context_read(&self, id: DictationId) -> Result<Option<ContextResult>> {
        self.0.store.context(&id)
    }

    fn count_expired(&self, retention_days: u16) -> Result<u32> {
        self.0.store.count_expired(retention_days, now())
    }

    fn recording(&self, id: DictationId) -> Result<EncodedAudio> {
        self.0.store.audio(&id)
    }

    fn dictionary(&self) -> Result<Vec<DictionaryEntry>> {
        self.0.store.dictionary()
    }

    fn add_word(&self, draft: DictionaryDraft) -> Result<DictionaryEntry> {
        let entry = self.0.store.add_word(&draft, now())?;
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
        let info = self.app_info()?;
        let languages = self.0.settings().dictation_languages;
        let recommended = self.0.packs.recommend(&languages, info.memory_mb.into());
        self.0
            .packs
            .catalog()
            .into_iter()
            .filter(|p| p.kind == PackKind::Speech)
            .map(|pack| {
                Ok(PackView {
                    status: self.0.packs.status(&pack.id)?,
                    download_bytes: pack.download_bytes(),
                    recommended: recommended.contains(&pack.id),
                    pack,
                })
            })
            .collect()
    }

    fn recommend_packs(&self, languages: Vec<LanguageTag>) -> Result<Vec<PackId>> {
        Ok(self
            .0
            .packs
            .recommend(&languages, self.app_info()?.memory_mb.into()))
    }

    fn download_pack(&self, id: PackId) -> Result<()> {
        let (sender, receiver) = unbounded();
        self.0.packs.install(&id, sender)?;
        let app = Arc::clone(&self.0);
        thread::spawn(move || {
            for progress in receiver {
                app.emit(AppEvent::Pack { progress });
                thread::sleep(Duration::from_millis(400));
            }
        });
        Ok(())
    }

    fn cancel_download(&self, id: PackId) -> Result<()> {
        self.0.packs.cancel(&id)
    }

    fn import_pack(&self) -> Result<Option<PackId>> {
        Ok(None)
    }

    fn remove_pack(&self, id: PackId) -> Result<()> {
        self.0.packs.remove(&id)?;
        let progress = PackProgress {
            id,
            status: PackStatus::Available,
        };
        self.0.emit(AppEvent::Pack { progress });
        Ok(())
    }

    fn microphones(&self) -> Result<Vec<Device>> {
        let headset = Device {
            id: "usb-headset".into(),
            name: "USB headset".into(),
            is_default: false,
            is_bluetooth: false,
            is_built_in: false,
        };
        Ok(vec![FakeAudio::device(), headset])
    }

    fn permissions(&self) -> Result<Vec<PermissionStatus>> {
        let check = |capability| PermissionStatus {
            capability,
            grant: self.0.desktop.check(capability, None),
        };
        Ok(Capability::ALL.map(check).into())
    }

    fn request_permission(&self, capability: Capability) -> Result<()> {
        self.0.desktop.set_grant(capability, Grant::Granted);
        self.0.emit(AppEvent::PermissionsChanged);
        Ok(())
    }

    fn open_permission_settings(&self, capability: Capability) -> Result<()> {
        self.request_permission(capability)
    }

    fn open_screen(&self, screen: Screen) -> Result<()> {
        self.0.emit(AppEvent::Open { screen });
        Ok(())
    }

    fn update_state(&self) -> Result<UpdateState> {
        Ok(self.0.update.lock().unwrap().clone())
    }

    fn check_for_update(&self) -> Result<UpdateState> {
        let state = self.update_state()?;
        let found = matches!(self.0.scene, Scene::Update | Scene::UpdateFailed);
        if !found
            || matches!(
                state,
                UpdateState::Downloading { .. } | UpdateState::Ready { .. }
            )
        {
            return Ok(state);
        }
        self.0.set_update(UpdateState::Downloading { percent: 0 });
        let app = Arc::clone(&self.0);
        thread::spawn(move || {
            for percent in [40, 80] {
                thread::sleep(Duration::from_millis(400));
                app.set_update(UpdateState::Downloading { percent });
            }
            thread::sleep(Duration::from_millis(400));
            app.set_update(if app.scene == Scene::UpdateFailed {
                UpdateState::Failed {
                    code: ErrorCode::DownloadFailed,
                }
            } else {
                UpdateState::Ready {
                    version: "0.2.0".into(),
                }
            });
        });
        Ok(UpdateState::Downloading { percent: 0 })
    }

    fn restart_to_update(&self) -> Result<()> {
        if !matches!(self.update_state()?, UpdateState::Ready { .. }) {
            return Err(ErrorCode::NotFound.into());
        }
        if self.0.is_listening() || !self.0.waiting.lock().unwrap().is_empty() {
            return Err(ErrorCode::Busy.into());
        }
        self.0.set_update(UpdateState::None);
        Ok(())
    }

    fn restart(&self) -> Result<()> {
        if self.0.is_listening() || !self.0.waiting.lock().unwrap().is_empty() {
            return Err(ErrorCode::Busy.into());
        }
        Ok(())
    }

    fn report_problem(&self) -> Result<()> {
        Ok(())
    }

    fn sent_reports(&self) -> Result<Vec<SentReport>> {
        Ok(Vec::new())
    }

    fn report_fault(&self, _fault: ScreenFault) -> Result<()> {
        Ok(())
    }
}
