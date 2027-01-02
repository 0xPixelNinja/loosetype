//! Waiting for full access while the user is in the system's settings. Only a Mac asks for it.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

use loosetype_contracts::*;

use super::App;

const LOOK_EVERY: Duration = Duration::from_secs(1);

impl App {
    /// Shows the guide and looks for the permission until it is granted, or until this is called
    /// with `false`.
    pub fn watch_access(&self, on: bool) {
        let turn = self.0.access_turn.fetch_add(1, Ordering::SeqCst) + 1;
        self.0.shell.show_guide(on);
        if !on {
            return;
        }
        // Making the guide the first time takes a moment, and the user may have moved on.
        if self.0.access_turn.load(Ordering::SeqCst) != turn {
            self.0.shell.show_guide(false);
            return;
        }
        let app = Arc::downgrade(&self.0);
        thread::spawn(move || {
            loop {
                thread::sleep(LOOK_EVERY);
                let Some(app) = app.upgrade() else { return };
                if app.access_turn.load(Ordering::SeqCst) != turn {
                    return;
                }
                let grant = app.services.permissions.check(Capability::SendPaste, None);
                if grant == Grant::Granted {
                    app.shell.show_guide(false);
                    app.emit(AppEvent::PermissionsChanged);
                    app.shell.come_forward();
                    return;
                }
            }
        });
    }
}
