//! `AppService` made of the real parts.

#[cfg(any(target_os = "macos", test))]
mod access;
mod attempts;
mod bar;
mod board;
mod cleaning;
mod downloads;
mod engine;
pub mod faults;
pub mod menu;
mod pause;
mod remember;
mod service;
mod settings;
#[cfg(test)]
mod tests;
pub mod texts;
pub mod updates;

use std::path::PathBuf;
#[cfg(any(target_os = "macos", test))]
use std::sync::atomic::AtomicU32;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::thread;
use std::time::Instant;

use loosetype_contracts::*;
use loosetype_session::{Devices, Services, Session};

use attempts::Attempts;
use board::Board;
use cleaning::Cleaner;
use engine::{Loaded, WatchedEngine};
use faults::Faults;
use menu::{Action, Menu, View};
use remember::RememberingStore;
use texts::Texts;
use updates::{Releases, Updates};

/// What the app asks of its windows.
pub trait Shell: Send + Sync {
    /// Opens the main window, or brings it to the front.
    fn open(&self, screen: Screen);
    /// Shows the menu without taking the focus. A choice goes to `App::choose`.
    fn show_bar_menu(&self, menu: Menu) -> Result<()>;
    /// `None` when the user closes the dialog.
    fn pick_file(&self) -> Option<PathBuf>;
    fn open_address(&self, address: &str) -> Result<()>;
    fn quit(&self);
    /// Quits and starts again.
    fn restart(&self);
    #[cfg(any(target_os = "macos", test))]
    /// Shows or takes away the guide beside the system's settings.
    fn show_guide(&self, _show: bool) {}
    #[cfg(any(target_os = "macos", test))]
    /// Brings our window before the other apps, on the screen it was on.
    fn come_forward(&self) {}
    /// Whether the main window was opened in this run.
    fn window_was_opened(&self) -> bool;
    /// Says that an update failed, and returns whether the user wants the releases page. Blocks
    /// until answered.
    fn update_failed(&self, texts: &Texts) -> bool;
}

/// Who ends the app.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// The app itself, as the user or an update asked for.
    Quit,
    /// Windows, which is ending all programs: an installer could be stopped halfway.
    BySystem,
}

/// The facts about this computer.
pub struct Computer {
    pub about: faults::Computer,
    pub memory_mb: u32,
    /// The system's languages, the preferred one first.
    pub languages: Vec<String>,
    /// What a language calls itself.
    pub language_name: fn(&LanguageTag) -> String,
}

/// Everything the app is made of.
pub struct Parts {
    pub computer: Computer,
    pub clock: Arc<dyn Clock>,
    pub store: Arc<dyn Store>,
    pub codec: Arc<dyn AudioCodec>,
    pub hotkeys: Box<dyn HotkeySource>,
    /// Opened twice: the session records with one, the other only lists the devices.
    pub microphone: Box<dyn Fn() -> Box<dyn AudioSource>>,
    pub probe: Arc<dyn TargetProbe>,
    pub context: Arc<dyn ContextReader>,
    pub delivery: Arc<dyn TextDelivery>,
    pub permissions: Arc<dyn Permissions>,
    pub engine: Arc<dyn Transcriber>,
    /// Runs in a process of its own, beside the speech engine.
    pub identifier: Arc<dyn LanguageIdentifier>,
    pub packs: Arc<dyn PackManager>,
    pub pack_loaded: Loaded,
    pub text: Arc<dyn TextProcessor>,
    pub sounds: Arc<dyn Sounds>,
    pub startup: Arc<dyn StartAtLogin>,
    pub reporter: Arc<dyn Reporter>,
    pub overlay: Arc<dyn OverlayHost>,
    pub shell: Arc<dyn Shell>,
    /// `None` when updating is not set up.
    pub releases: Option<Arc<dyn Releases>>,
    /// Where the last try to install an update is noted.
    pub update_record: PathBuf,
    /// The system started the app at login, without a window.
    pub at_login: bool,
}

#[derive(Clone)]
pub struct App(Arc<Inner>);

struct Inner {
    /// `None` once the app is quitting.
    session: RwLock<Option<Session>>,
    services: Services,
    store: Arc<RememberingStore>,
    hotkeys: Arc<Mutex<Box<dyn HotkeySource>>>,
    devices: Mutex<Box<dyn AudioSource>>,
    startup: Arc<dyn StartAtLogin>,
    reporter: Arc<dyn Reporter>,
    faults: Arc<Faults>,
    updates: Updates,
    overlay: Arc<dyn OverlayHost>,
    shell: Arc<dyn Shell>,
    computer: Computer,
    listeners: Mutex<Vec<Sender<AppEvent>>>,
    board: Mutex<Board>,
    /// What the bar's page asked for last.
    placement: Mutex<Option<BarPlacement>>,
    announcements: Sender<BarState>,
    downloads: Sender<PackProgress>,
    /// Why the dictation shortcut is not bound.
    shortcut_problem: Mutex<Option<ErrorCode>>,
    #[cfg(any(target_os = "macos", test))]
    /// Goes up with each start and stop of the wait for full access.
    access_turn: AtomicU32,
    /// When the pause of the shortcuts ends.
    paused: Mutex<Option<Instant>>,
    /// One change at a time: each reads the settings and writes them back.
    changing: Mutex<()>,
    /// What the windows were last told about the microphones, the permissions and starting at
    /// login.
    seen: Mutex<(Vec<Device>, Vec<PermissionStatus>, Option<bool>)>,
}

fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl App {
    /// Starts everything. Reads the disk, so call it before the first window opens.
    pub fn start(parts: Parts) -> Result<Self> {
        let (cleaner, asked) = Cleaner::new();
        let store = Arc::new(RememberingStore::new(parts.store, cleaner));
        let settings = store.settings()?;
        let language = interface_language(&settings, &parts.computer);
        let blank = faults::blank(&parts.computer.about, language);
        let faults = Arc::new(Faults::new(Arc::clone(&parts.reporter), blank));
        parts.reporter.set_consent(settings.crash_reports)?;

        let (heard, languages_heard) = unbounded();
        let services = Services {
            identifier: parts.identifier,
            heard: Arc::new(move |language: &LanguageTag| {
                // Fails only when the app is ending.
                let _ = heard.send(language.clone());
            }),
            clock: parts.clock,
            codec: parts.codec,
            probe: parts.probe,
            context: parts.context,
            delivery: parts.delivery,
            permissions: parts.permissions,
            transcriber: Arc::new(WatchedEngine {
                engine: parts.engine,
                loaded: parts.pack_loaded,
                faults: Arc::clone(&faults),
                worked: Mutex::default(),
            }),
            packs: parts.packs,
            text: parts.text,
            store: Arc::clone(&store) as Arc<dyn Store>,
            sounds: parts.sounds,
        };
        let hotkeys = Arc::new(Mutex::new(parts.hotkeys));
        let devices = Devices {
            hotkeys: Arc::clone(&hotkeys),
            audio: (parts.microphone)(),
        };
        let (events, news) = unbounded();
        let (announcements, to_announce) = unbounded();
        let (downloads, progress) = unbounded();
        let version = parts.computer.about.app_version.as_str().to_owned();
        let updates = Updates::new(
            parts.releases,
            Attempts::new(parts.update_record, version),
            parts.at_login,
            services.clock.mono_ms(),
        );
        let session = Session::start(devices, services.clone(), events)?;
        let app = Self(Arc::new(Inner {
            session: RwLock::new(Some(session)),
            services,
            store,
            hotkeys,
            devices: Mutex::new((parts.microphone)()),
            startup: parts.startup,
            reporter: parts.reporter,
            faults,
            updates,
            overlay: parts.overlay,
            shell: parts.shell,
            computer: parts.computer,
            listeners: Mutex::default(),
            board: Mutex::default(),
            placement: Mutex::default(),
            announcements,
            downloads,
            shortcut_problem: Mutex::default(),
            #[cfg(any(target_os = "macos", test))]
            access_turn: AtomicU32::new(0),
            paused: Mutex::default(),
            changing: Mutex::default(),
            seen: Mutex::default(),
        }));
        app.0.bind_again(&settings);
        app.listen(news, |app, event| app.session_event(event));
        app.listen(languages_heard, |app, language| {
            app.keep_language(&language)
        });
        app.listen(progress, |app, progress| app.downloaded(progress));
        app.listen(to_announce, |app, state| app.announce(&state));
        updates::start(&app.0);
        let inner = Arc::clone(&app.0);
        thread::spawn(move || {
            if let Err(error) = inner.services.packs.resume(inner.downloads.clone()) {
                tracing::warn!(code = %error.code, "downloads not resumed");
            }
            inner.get_detector();
            if let Err(error) = inner.remove_unused_packs() {
                tracing::warn!(code = %error.code, "unused packs not removed");
            }
        });
        let inner = Arc::downgrade(&app.0);
        let clock = Arc::clone(&app.0.services.clock);
        cleaning::start(app.0.services.store.clone(), clock, asked, move || {
            if let Some(app) = inner.upgrade() {
                app.emit(AppEvent::HistoryChanged);
            }
        });
        Ok(app)
    }

    fn listen<T: Send + 'static>(&self, news: Receiver<T>, handle: fn(&Arc<Inner>, T)) {
        let app = Arc::downgrade(&self.0);
        thread::spawn(move || {
            for item in news {
                let Some(app) = app.upgrade() else { return };
                handle(&app, item);
            }
        });
    }

    /// Returns when every recording is on disk, or after a few seconds if the disk hangs. A
    /// downloaded update is installed then, unless a dictation was under way or the system is
    /// ending the session; on Windows that ends the process.
    pub fn shut_down(&self, ending: Ending) {
        let install = ending == Ending::Quit && self.0.may_install();
        let session = self
            .0
            .session
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        drop(session);
        self.0.services.transcriber.unload();
        self.0.services.identifier.close();
        if install {
            self.0.install_update();
        }
    }

    pub fn tray_menu(&self) -> Result<Menu> {
        self.0.with_view(|view| view.for_tray())
    }

    /// Does what the user picked in a menu.
    pub fn choose(&self, action: Action) {
        let done = match action {
            Action::Microphone(id) => self.change_setting(SettingChange::Microphone(id)).map(drop),
            Action::Language(language) => self.0.use_first(language),
            Action::CopyLast => self.copy_last(),
            Action::Open(screen) => self.open_screen(screen),
            Action::Update => self.restart_to_update(),
            Action::Quit => {
                self.0.shell.quit();
                Ok(())
            }
        };
        if let Err(error) = done {
            tracing::warn!(code = %error.code, "menu entry failed");
        }
    }

    /// Looks whether the user changed something in the system while elsewhere, as no part reports
    /// it.
    pub fn look_around(&self) {
        self.0.bind_if_broken();
        self.0.get_detector();
        let devices = lock(&self.0.devices).devices().unwrap_or_default();
        let permissions = self.0.permissions();
        let settings = self.0.settings().ok();
        let login = settings.as_ref().map(|settings| settings.start_at_login);
        let mut seen = lock(&self.0.seen);
        let changed = (seen.0 != devices, seen.1 != permissions, seen.2 != login);
        *seen = (devices, permissions, login);
        drop(seen);
        if changed.0 {
            self.0.emit(AppEvent::MicrophonesChanged);
        }
        if changed.1 {
            self.0.emit(AppEvent::PermissionsChanged);
        }
        if changed.2
            && let Some(settings) = settings
        {
            self.0.emit(AppEvent::Settings { settings });
        }
    }
}

fn interface_language(settings: &Settings, computer: &Computer) -> LanguageTag {
    Texts::pick(settings.interface_language.as_ref(), &computer.languages).language()
}

impl Inner {
    fn emit(&self, event: AppEvent) {
        lock(&self.listeners).retain(|listener| listener.send(event.clone()).is_ok());
    }

    fn session<T>(&self, work: impl FnOnce(&Session) -> Result<T>) -> Result<T> {
        let session = self.session.read().unwrap_or_else(PoisonError::into_inner);
        session
            .as_ref()
            .ok_or_else(|| Error::new(ErrorCode::Internal))
            .and_then(work)
    }

    fn now(&self) -> i64 {
        self.services.clock.now_ms()
    }

    fn permissions(&self) -> Vec<PermissionStatus> {
        let check = |capability| PermissionStatus {
            capability,
            grant: self.services.permissions.check(capability, None),
        };
        Capability::ALL.map(check).into()
    }

    fn with_view<T>(&self, work: impl FnOnce(&View<'_>) -> T) -> Result<T> {
        let settings = self.store.settings()?;
        let microphones = lock(&self.devices).devices().unwrap_or_else(|error| {
            tracing::warn!(code = %error.code, "microphones not listed");
            Vec::new()
        });
        let chosen = settings.interface_language.as_ref();
        Ok(work(&View {
            texts: Texts::pick(chosen, &self.computer.languages),
            microphones: &microphones,
            microphone: settings.microphone.as_ref(),
            languages: &settings.dictation_languages,
            language_name: &self.computer.language_name,
            update: &self.updates.state(),
        }))
    }
}
