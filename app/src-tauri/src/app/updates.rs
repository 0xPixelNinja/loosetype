//! Looking for a newer version, fetching it and installing it when the app closes.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use loosetype_contracts::*;

use super::{Inner, lock};

/// A tray app runs for weeks, so it looks again now and then.
const LOOK_EVERY_MS: u64 = 6 * 60 * 60 * 1000;
/// How soon switching automatic updates on is noticed.
const WAKE_EVERY: Duration = Duration::from_secs(60);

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

#[derive(Default)]
pub struct Updates {
    /// `None` without a public key: then there is no updating.
    releases: Option<Arc<dyn Releases>>,
    state: Mutex<UpdateState>,
    ready: Mutex<Option<Box<dyn Release>>>,
    /// One look at a time.
    looking: Mutex<()>,
    relaunch: AtomicBool,
}

impl Updates {
    pub fn new(releases: Option<Arc<dyn Releases>>) -> Self {
        Self {
            releases,
            ..Self::default()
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
            return Ok(known);
        }
        let Some(release) = releases.check()? else {
            self.set_update(UpdateState::None);
            return Ok(UpdateState::None);
        };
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
        match fetched {
            Ok(()) => {
                let version = release.version().to_owned();
                *lock(&self.updates.ready) = Some(release);
                self.set_update(UpdateState::Ready { version });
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

    fn set_update(&self, state: UpdateState) {
        let mut shown = lock(&self.updates.state);
        if *shown != state {
            *shown = state.clone();
            self.emit(AppEvent::Update { state });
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

    /// Only as the very last thing: on Windows the process ends here.
    pub fn install_update(&self) {
        let Some(release) = lock(&self.updates.ready).take() else {
            return;
        };
        if let Err(error) = release.install(self.updates.relaunch.load(Ordering::Relaxed)) {
            tracing::warn!(code = %error.code, "update not installed");
        }
    }
}

/// Looks for updates by itself while the setting is on. Failures say nothing.
pub(super) fn start(app: &Arc<Inner>) {
    if app.updates.releases.is_none() {
        return;
    }
    let app = Arc::downgrade(app);
    thread::spawn(move || {
        let mut looked = None;
        while let Some(app) = app.upgrade() {
            let now = app.services.clock.mono_ms();
            let due = looked.is_none_or(|then| now.saturating_sub(then) >= LOOK_EVERY_MS);
            if due && app.store.settings().is_ok_and(|s| s.auto_update) {
                looked = Some(now);
                if let Err(error) = app.check_for_update(false) {
                    tracing::debug!(code = %error.code, "no look for updates");
                }
            }
            drop(app);
            thread::sleep(WAKE_EVERY);
        }
    });
}
