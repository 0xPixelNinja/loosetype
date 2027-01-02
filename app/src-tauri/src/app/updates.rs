//! Looking for a newer version, fetching it and installing it when that is safe.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use loosetype_contracts::*;

use super::attempts::Attempts;
use super::texts::Texts;
use super::{Inner, lock};

/// A tray app runs for weeks, so it looks again now and then.
const LOOK_EVERY_MS: u64 = 6 * 60 * 60 * 1000;
/// The pause after the first failed look, doubled after each further one.
const RETRY_AFTER_MS: u64 = 60 * 1000;
/// How long after a start at login the app may restart by itself to install.
const AFTER_LOGIN_MS: u64 = 15 * 60 * 1000;
/// How often the loop looks at what is due.
const WAKE_EVERY: Duration = Duration::from_secs(60);
/// Where the user gets a version that did not install itself.
pub const RELEASES_PAGE: &str = "https://github.com/0xPixelNinja/loosetype/releases/latest";

/// Where newer versions are published.
pub trait Releases: Send + Sync {
    /// The newer version, if one is listed. `Offline` without a connection.
    fn check(&self) -> Result<Option<Box<dyn Release>>>;
}

pub trait Release: Send {
    fn version(&self) -> &str;
    /// Keeps the file for `install` only if it is signed with our key.
    fn download(&mut self, percent: &mut dyn FnMut(u8)) -> Result<()>;
    /// On Windows this ends the process.
    fn install(&self, relaunch: bool) -> Result<()>;
}

/// When the last look ended, and how many failed in a row.
#[derive(Clone, Copy)]
struct Looked {
    at: u64,
    failures: u32,
}

impl Looked {
    fn pause(self) -> u64 {
        match self.failures {
            0 => LOOK_EVERY_MS,
            failures => {
                let doubled = 1u64.checked_shl(failures - 1).unwrap_or(u64::MAX);
                RETRY_AFTER_MS.saturating_mul(doubled).min(LOOK_EVERY_MS)
            }
        }
    }
}

pub struct Updates {
    /// `None` without a public key: then there is no updating.
    releases: Option<Arc<dyn Releases>>,
    attempts: Attempts,
    /// Windows started the app for the user, who has not asked for anything yet.
    at_login: bool,
    started: u64,
    state: Mutex<UpdateState>,
    ready: Mutex<Option<Box<dyn Release>>>,
    looked: Mutex<Option<Looked>>,
    /// One look at a time.
    looking: Mutex<()>,
    relaunch: AtomicBool,
    /// The user asked for this update, by looking for it or by restarting for it.
    asked: AtomicBool,
    /// The user heard in this run that an install failed, so no restart by itself now.
    told: AtomicBool,
    /// A plain restart leaves a waiting update alone.
    keep: AtomicBool,
}

impl Updates {
    pub fn new(
        releases: Option<Arc<dyn Releases>>,
        attempts: Attempts,
        at_login: bool,
        started: u64,
    ) -> Self {
        Self {
            releases,
            attempts,
            at_login,
            started,
            state: Mutex::default(),
            ready: Mutex::default(),
            looked: Mutex::default(),
            looking: Mutex::default(),
            relaunch: AtomicBool::new(false),
            asked: AtomicBool::new(false),
            told: AtomicBool::new(false),
            keep: AtomicBool::new(false),
        }
    }

    pub fn state(&self) -> UpdateState {
        lock(&self.state).clone()
    }
}

impl Inner {
    /// `asked` is a look by hand, whose failed download is shown.
    pub fn check_for_update(self: &Arc<Self>, asked: bool) -> Result<UpdateState> {
        let Some(releases) = &self.updates.releases else {
            return Ok(UpdateState::None);
        };
        let _one = lock(&self.updates.looking);
        let known = self.updates.state();
        if matches!(
            known,
            UpdateState::Downloading { .. } | UpdateState::Ready { .. }
        ) {
            if asked {
                self.updates.asked.store(true, Ordering::Relaxed);
            }
            return Ok(known);
        }
        let found = releases.check().inspect_err(|_| self.looked(false))?;
        let found =
            found.filter(|release| asked || !self.updates.attempts.gave_up(release.version()));
        let Some(release) = found else {
            self.looked(true);
            self.set_update(UpdateState::None);
            return Ok(UpdateState::None);
        };
        self.updates.asked.store(asked, Ordering::Relaxed);
        let state = UpdateState::Downloading { percent: 0 };
        self.set_update(state.clone());
        let app = Arc::clone(self);
        thread::spawn(move || app.fetch_update(release, asked));
        Ok(state)
    }

    fn fetch_update(&self, mut release: Box<dyn Release>, asked: bool) {
        let fetched = release.download(&mut |percent| {
            self.set_update(UpdateState::Downloading { percent });
        });
        self.looked(fetched.is_ok());
        match fetched {
            Ok(()) => {
                let version = release.version().to_owned();
                *lock(&self.updates.ready) = Some(release);
                self.set_update(UpdateState::Ready { version });
                // Switched off while it was on its way.
                if !self.updates_by_itself() {
                    self.drop_unasked_update();
                }
            }
            Err(error) => {
                tracing::warn!(code = %error.code, "update not downloaded");
                self.set_update(if asked {
                    UpdateState::Failed { code: error.code }
                } else {
                    UpdateState::None
                });
            }
        }
    }

    fn looked(&self, worked: bool) {
        let mut looked = lock(&self.updates.looked);
        let failures = match *looked {
            Some(last) if !worked => last.failures.saturating_add(1),
            None if !worked => 1,
            _ => 0,
        };
        *looked = Some(Looked {
            at: self.services.clock.mono_ms(),
            failures,
        });
    }

    pub fn look_is_due(&self, now: u64) -> bool {
        lock(&self.updates.looked).is_none_or(|last| now.saturating_sub(last.at) >= last.pause())
    }

    fn set_update(&self, state: UpdateState) {
        let mut shown = lock(&self.updates.state);
        if *shown != state {
            *shown = state.clone();
            self.emit(AppEvent::Update { state });
        }
    }

    fn updates_by_itself(&self) -> bool {
        self.store.settings().is_ok_and(|s| s.auto_update)
    }

    /// For when automatic updates go off: only what the user asked for may still be installed.
    pub fn drop_unasked_update(&self) {
        if self.updates.asked.load(Ordering::Relaxed) {
            return;
        }
        if lock(&self.updates.ready).take().is_some() {
            self.set_update(UpdateState::None);
            // So that switching on again looks at once.
            *lock(&self.updates.looked) = None;
        }
    }

    /// Nothing is being said and no result waits: any other state of the bar ends by itself.
    fn is_at_rest(&self) -> bool {
        matches!(
            self.session(|session| session.bar_state()),
            Ok(BarState::Idle)
        )
    }

    /// Whether closing now may install. A restart was only accepted at rest, and a message may
    /// still arrive just after, so then only a dictation stops it.
    pub fn may_install(&self) -> bool {
        match self.session(|session| session.bar_state()) {
            Ok(BarState::Idle) => true,
            Ok(BarState::Listening { .. } | BarState::Working) | Err(_) => false,
            Ok(_) => self.updates.relaunch.load(Ordering::Relaxed),
        }
    }

    pub fn restart_to_update(&self) -> Result<()> {
        self.restart_if_ready()?;
        self.updates.asked.store(true, Ordering::Relaxed);
        Ok(())
    }

    fn restart_if_ready(&self) -> Result<()> {
        if !matches!(self.updates.state(), UpdateState::Ready { .. }) {
            return Err(ErrorCode::NotFound.into());
        }
        if !self.is_at_rest() {
            return Err(ErrorCode::Busy.into());
        }
        self.updates.relaunch.store(true, Ordering::Relaxed);
        self.shell.restart();
        Ok(())
    }

    /// Many people only ever end a tray app by shutting down, when nothing may be installed. So
    /// soon after a start at login, and before the user comes to the app, it restarts by itself.
    pub fn install_at_login(&self) {
        let age = self
            .services
            .clock
            .mono_ms()
            .saturating_sub(self.updates.started);
        if self.updates.at_login
            && age < AFTER_LOGIN_MS
            && !self.updates.told.load(Ordering::Relaxed)
            && !self.shell.window_was_opened()
            && let Err(error) = self.restart_if_ready()
        {
            tracing::debug!(code = %error.code, "no restart to update yet");
        }
    }

    pub fn restart(&self) -> Result<()> {
        if !self.is_at_rest() {
            return Err(ErrorCode::Busy.into());
        }
        self.updates.keep.store(true, Ordering::Relaxed);
        self.shell.restart();
        Ok(())
    }

    /// Only as the very last thing: on Windows the process ends here.
    pub fn install_update(&self) {
        if self.updates.keep.load(Ordering::Relaxed) {
            return;
        }
        let Some(release) = lock(&self.updates.ready).take() else {
            return;
        };
        let asked = self.updates.asked.load(Ordering::Relaxed);
        if !asked && !self.updates_by_itself() {
            return;
        }
        if let Err(error) = self.updates.attempts.note(release.version()) {
            tracing::warn!(%error, "update try not noted");
            // Without the note, a failing install could repeat for ever.
            if !asked {
                return;
            }
        }
        if let Err(error) = release.install(self.updates.relaunch.load(Ordering::Relaxed)) {
            tracing::warn!(code = %error.code, "update not installed");
        }
    }

    /// Says so when the last install left the old version running.
    fn tell_of_failed_update(self: &Arc<Self>) {
        if !self.updates.attempts.news_of_failure() {
            return;
        }
        self.updates.told.store(true, Ordering::Relaxed);
        let app = Arc::clone(self);
        thread::spawn(move || {
            let settings = app.store.settings().ok();
            let chosen = settings.and_then(|settings| settings.interface_language);
            let texts = Texts::pick(chosen.as_ref(), &app.computer.languages);
            if app.shell.update_failed(texts)
                && let Err(error) = app.shell.open_address(RELEASES_PAGE)
            {
                tracing::warn!(code = %error.code, "releases page not opened");
            }
        });
    }
}

/// Looks for updates by itself while the setting is on. A look that fails says nothing.
pub(super) fn start(app: &Arc<Inner>) {
    if app.updates.releases.is_none() {
        return;
    }
    app.tell_of_failed_update();
    let app = Arc::downgrade(app);
    thread::spawn(move || {
        while let Some(app) = app.upgrade() {
            // First, so that a minute passes in which the app finishes starting.
            app.install_at_login();
            if app.look_is_due(app.services.clock.mono_ms())
                && app.updates_by_itself()
                && let Err(error) = app.check_for_update(false)
            {
                tracing::debug!(code = %error.code, "no look for updates");
            }
            drop(app);
            thread::sleep(WAKE_EVERY);
        }
    });
}
