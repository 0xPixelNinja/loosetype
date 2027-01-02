//! The main window, the tray and the menus.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

#[cfg(target_os = "macos")]
use loosetype_contracts::UpdateState;
use loosetype_contracts::{
    AppEvent, AppService, ErrorCode, Receiver, Result, Screen, Settings, Theme,
};
use tauri::tray::{TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_specta::Event;

use crate::app::menu::{Action, Menu};
use crate::app::texts::Texts;
use crate::app::{App, Shell};
use crate::frame::{self, MAIN};
use crate::place::LastPlace;
use crate::{AppNotice, store, system};

const TRAY: &str = "tray";
/// The browser's menu offers to print and to save the page. Text fields keep theirs, to paste.
const NO_BROWSER_MENU: &str = "addEventListener('contextmenu', (event) => {
    if (!event.target.closest('input, textarea')) event.preventDefault();
});";
/// How often and how long a new page is asked whether it is drawn.
const DRAWN_EVERY: Duration = Duration::from_millis(50);
const DRAWN_TRIES: u32 = 200;
/// From the first drawing until the page listens.
const LISTENS: Duration = Duration::from_millis(150);

pub struct DesktopShell {
    handle: AppHandle,
    #[cfg(target_os = "macos")]
    menus: system::Menus,
    /// Made when it is first wanted.
    #[cfg(target_os = "macos")]
    guide: OnceLock<system::Guide>,
    /// Set once the service runs, which needs the shell first.
    app: OnceLock<App>,
    /// Two requests at once must not make two windows.
    opening: Mutex<()>,
    window_opened: AtomicBool,
    place: LastPlace,
}

impl DesktopShell {
    pub fn new(handle: AppHandle, place: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            #[cfg(target_os = "macos")]
            menus: system::Menus::new(handle.clone()),
            #[cfg(target_os = "macos")]
            guide: OnceLock::new(),
            handle,
            app: OnceLock::new(),
            opening: Mutex::default(),
            window_opened: AtomicBool::new(false),
            place: LastPlace::read(place),
        })
    }

    /// Adds the tray and keeps it and the theme in step with the settings.
    pub fn connect(self: &Arc<Self>, app: &App) -> tauri::Result<()> {
        // Called once.
        let _ = self.app.set(app.clone());
        self.add_tray()?;
        if let Ok(settings) = app.settings() {
            self.show_theme(&settings);
        }
        let shell = Arc::clone(self);
        let events = app.subscribe();
        thread::spawn(move || shell.follow(events));
        Ok(())
    }

    fn follow(&self, events: Receiver<AppEvent>) {
        for event in events {
            if let AppEvent::Settings { settings } = &event {
                self.show_theme(settings);
            }
            #[cfg(target_os = "macos")]
            if matches!(
                event,
                AppEvent::Settings { .. }
                    | AppEvent::MicrophonesChanged
                    | AppEvent::Update {
                        state: UpdateState::Ready { .. }
                    }
            ) {
                self.renew_tray_menu();
            }
        }
    }

    fn show_theme(&self, settings: &Settings) {
        self.handle.set_theme(match settings.theme {
            Theme::System => None,
            Theme::Light => Some(tauri::Theme::Light),
            Theme::Dark => Some(tauri::Theme::Dark),
        });
    }

    fn add_tray(self: &Arc<Self>) -> tauri::Result<()> {
        let mut tray = TrayIconBuilder::with_id(TRAY).tooltip("Loosetype");
        if let Some(icon) = self.handle.default_window_icon() {
            tray = tray.icon(icon.clone());
        }
        let shell = Arc::clone(self);
        tray.on_tray_icon_event(move |_, event| shell.tray_event(&event))
            .build(&self.handle)?;
        #[cfg(target_os = "macos")]
        {
            let shell = Arc::clone(self);
            self.handle.on_menu_event(move |_, event| {
                if let Some(action) = shell.menus.action(event.id()) {
                    shell.choose(action);
                }
            });
            self.renew_tray_menu();
        }
        Ok(())
    }

    /// Windows gets its menu made when it is asked for, so it always shows the microphones there
    /// are. A Mac wants the menu beforehand.
    fn tray_event(self: &Arc<Self>, event: &TrayIconEvent) {
        #[cfg(windows)]
        {
            use tauri::tray::{MouseButton, MouseButtonState};
            let TrayIconEvent::Click {
                button,
                button_state: MouseButtonState::Up,
                ..
            } = event
            else {
                return;
            };
            let shell = Arc::clone(self);
            match button {
                MouseButton::Left => drop(thread::spawn(move || shell.open_window(None))),
                MouseButton::Right => drop(thread::spawn(move || shell.show_tray_menu())),
                MouseButton::Middle => {}
            }
        }
        #[cfg(target_os = "macos")]
        if let TrayIconEvent::Enter { .. } = event
            && let Some(app) = self.app.get().cloned()
        {
            thread::spawn(move || app.look_around());
        }
    }

    #[cfg(windows)]
    fn show_tray_menu(self: Arc<Self>) {
        match self.app.get().map(App::tray_menu) {
            Some(Ok(menu)) => system::show_tray_menu(menu, move |action| self.choose(action)),
            Some(Err(error)) => tracing::warn!(code = %error.code, "tray menu not made"),
            None => {}
        }
    }

    #[cfg(target_os = "macos")]
    fn renew_tray_menu(&self) {
        let Some(app) = self.app.get() else { return };
        let made = app
            .tray_menu()
            .and_then(|menu| self.menus.build(&menu))
            .and_then(|menu| {
                let tray = self.handle.tray_by_id(TRAY).ok_or(ErrorCode::NotFound)?;
                tray.set_menu(Some(menu)).map_err(failed)
            });
        if let Err(error) = made {
            tracing::warn!(code = %error.code, "tray menu not made");
        }
    }

    /// On a thread of its own: most actions wait for the disk.
    fn choose(&self, action: Action) {
        if let Some(app) = self.app.get().cloned() {
            thread::spawn(move || app.choose(action));
        }
    }

    /// Not on the window thread, where making a window hangs on Windows.
    pub fn open_window(&self, screen: Option<Screen>) {
        let _one = self.opening.lock().unwrap_or_else(PoisonError::into_inner);
        self.window_opened.store(true, Ordering::Relaxed);
        let opened = match self.handle.get_webview_window(MAIN) {
            Some(window) => bring_to_front(&window),
            None => self.make_window().and_then(|window| {
                bring_to_front(&window)?;
                self.note_place();
                if screen.is_some() {
                    wait_until_drawn(&window);
                }
                Ok(())
            }),
        };
        if let Err(error) = opened {
            tracing::error!(%error, "the window did not open");
            return;
        }
        if let Some(screen) = screen
            && let Err(error) = AppNotice(AppEvent::Open { screen }).emit(&self.handle)
        {
            tracing::warn!(%error, "the window did not change its screen");
        }
    }

    #[cfg(target_os = "macos")]
    pub fn guide(&self) -> tauri::Result<&system::Guide> {
        let _one = self.opening.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(guide) = self.guide.get() {
            return Ok(guide);
        }
        let guide = system::guide(&self.handle)?;
        Ok(self.guide.get_or_init(|| guide))
    }

    /// `None` until the guide was first shown.
    #[cfg(target_os = "macos")]
    pub fn shown_guide(&self) -> Option<&system::Guide> {
        self.guide.get()
    }

    fn make_window(&self) -> tauri::Result<WebviewWindow> {
        let windows = &self.handle.config().app.windows;
        let config = windows
            .iter()
            .find(|window| window.label == MAIN)
            .ok_or(tauri::Error::WindowNotFound)?;
        let window = frame::builder(&self.handle, config)?
            .initialization_script(NO_BROWSER_MENU)
            .visible(false)
            .build()?;
        if let Err(error) = self.place.restore(&window) {
            tracing::warn!(%error, "the window did not go where it was");
        }
        Ok(window)
    }

    pub fn note_place(&self) {
        if let Some(window) = self.handle.get_webview_window(MAIN)
            && let Err(error) = self.place.note(&window)
        {
            tracing::debug!(%error, "the place of the window is not known");
        }
    }

    pub fn save_place(&self) {
        self.place.write();
    }
}

fn bring_to_front(window: &WebviewWindow) -> tauri::Result<()> {
    window.unminimize()?;
    window.show()?;
    window.set_focus()
}

/// A page that is still loading does not hear events.
fn wait_until_drawn(window: &WebviewWindow) {
    const ASK: &str = "document.getElementById('root')?.childElementCount ?? 0";
    for _ in 0..DRAWN_TRIES {
        let (answer, drawn) = mpsc::channel();
        let asked = window.eval_with_callback(ASK, move |count| {
            // Nobody waits for an answer that comes late.
            let _ = answer.send(count != "0");
        });
        if asked.is_ok() && drawn.recv_timeout(Duration::from_secs(1)) == Ok(true) {
            break;
        }
        thread::sleep(DRAWN_EVERY);
    }
    thread::sleep(LISTENS);
}

impl Shell for DesktopShell {
    fn open(&self, screen: Screen) {
        self.open_window(Some(screen));
    }

    #[cfg(windows)]
    fn show_bar_menu(&self, menu: Menu) -> Result<()> {
        let app = self.app.get().cloned().ok_or(ErrorCode::Internal)?;
        system::show_bar_menu(&self.handle, menu, move |action| app.choose(action))
    }

    #[cfg(target_os = "macos")]
    fn show_bar_menu(&self, menu: Menu) -> Result<()> {
        use tauri::menu::ContextMenu;
        let bar = self.handle.get_webview_window("bar");
        let bar = bar.ok_or(ErrorCode::NotFound)?;
        self.menus
            .build(&menu)?
            .popup(bar.as_ref().window())
            .map_err(failed)
    }

    fn open_address(&self, address: &str) -> Result<()> {
        system::open_address(address)
    }

    fn quit(&self) {
        self.handle.exit(0);
    }

    fn restart(&self) {
        self.handle.request_restart();
    }

    #[cfg(target_os = "macos")]
    fn show_guide(&self, show: bool) {
        if show {
            match self.guide() {
                Ok(guide) => guide.show(),
                Err(error) => tracing::warn!(%error, "the guide was not made"),
            }
        } else if let Some(guide) = self.guide.get() {
            guide.hide();
        }
    }

    #[cfg(target_os = "macos")]
    fn come_forward(&self) {
        self.open_window(None);
    }

    fn window_was_opened(&self) -> bool {
        self.window_opened.load(Ordering::Relaxed)
    }

    fn update_failed(&self, texts: &Texts) -> bool {
        store::update_failed(texts)
    }
}

#[cfg(target_os = "macos")]
fn failed(error: tauri::Error) -> loosetype_contracts::Error {
    loosetype_contracts::Error::with_detail(ErrorCode::Internal, error)
}
