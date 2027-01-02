//! The shortcuts stay quiet while the settings window records a new one.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use loosetype_contracts::*;

use super::{Inner, lock};

const PAUSE: Duration = Duration::from_millis(limits::SHORTCUT_PAUSE_MS as u64);

impl Inner {
    pub fn pause_shortcuts(self: &Arc<Self>, paused: bool) -> Result<()> {
        let _one = lock(&self.changing);
        if !paused {
            return self.resume();
        }
        let end = Instant::now() + PAUSE;
        if lock(&self.paused).replace(end).is_some() {
            return Ok(());
        }
        if let Err(error) = lock(&self.hotkeys).bind(&[]) {
            *lock(&self.paused) = None;
            return Err(error);
        }
        let app = Arc::downgrade(self);
        thread::spawn(move || {
            let mut end = end;
            loop {
                thread::sleep(end.saturating_duration_since(Instant::now()));
                let Some(app) = app.upgrade() else { return };
                let _one = lock(&app.changing);
                let Some(later) = *lock(&app.paused) else {
                    return;
                };
                if later <= Instant::now() {
                    if let Err(error) = app.resume() {
                        tracing::warn!(code = %error.code, "the shortcut is gone after a pause");
                    }
                    return;
                }
                end = later;
            }
        });
        Ok(())
    }

    /// Does nothing when a change of the shortcut has ended the pause already.
    fn resume(&self) -> Result<()> {
        if lock(&self.paused).is_none() {
            return Ok(());
        }
        let settings = self.store.settings()?;
        self.telling(|| self.bind(&settings))
    }
}
