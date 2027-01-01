//! `OverlayHost` on macOS. A call records what is wanted and asks the main thread to make the
//! screen match. It never waits for the main thread, so no caller can deadlock, and a late or
//! out-of-order turn still ends in the latest state.

use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use loosetype_contracts::{BarPlacement, Error, ErrorCode, OverlayHost, Result};
use objc2::MainThreadMarker;
use tauri::WebviewWindow;

use crate::panel::{self, LoosetypeBarPanel};
use crate::{announce, watch};

pub struct MacOverlay {
    bar: Arc<Bar>,
}

struct Bar {
    window: WebviewWindow,
    panel: OnceLock<LoosetypeBarPanel>,
    wanted: Mutex<Option<BarPlacement>>,
}

impl MacOverlay {
    /// Takes over the bar's window and hides it until the first `show`. One for each app.
    pub fn new(window: WebviewWindow) -> Result<Self> {
        let bar = Arc::new(Bar {
            window,
            panel: OnceLock::new(),
            wanted: Mutex::new(None),
        });
        bar.refresh()?;
        Ok(Self { bar })
    }

    fn want(&self, wanted: Option<BarPlacement>) -> Result<()> {
        *self
            .bar
            .wanted
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = wanted;
        self.bar.refresh()
    }
}

impl OverlayHost for MacOverlay {
    fn show(&self, placement: BarPlacement) -> Result<()> {
        self.want(Some(placement))
    }

    fn hide(&self) -> Result<()> {
        self.want(None)
    }

    fn announce(&self, message: &str) -> Result<()> {
        let message = message.to_owned();
        on_main(&self.bar.window, move |mtm| announce::post(&message, mtm))
    }
}

impl Bar {
    fn refresh(self: &Arc<Self>) -> Result<()> {
        let bar = Arc::clone(self);
        on_main(&self.window, move |mtm| bar.update(mtm))
    }

    fn update(self: &Arc<Self>, mtm: MainThreadMarker) {
        let panel = match self.panel.get() {
            Some(panel) => panel,
            None => match panel::convert(&self.window) {
                Ok(panel) => {
                    let bar = Arc::downgrade(self);
                    watch::start(move || {
                        if let Some(bar) = bar.upgrade()
                            && let Err(error) = bar.refresh()
                        {
                            tracing::warn!(code = %error, "bar not repaired");
                        }
                    });
                    self.panel.get_or_init(|| panel)
                }
                // Showing a window that is not a panel would take the focus.
                Err(error) => {
                    tracing::error!(%error, "bar window is not a panel");
                    return;
                }
            },
        };
        let wanted = *self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
        panel::arrange(panel, wanted, mtm);
    }
}

/// Runs `task` now if this is the main thread, and soon after if not.
fn on_main(
    window: &WebviewWindow,
    task: impl FnOnce(MainThreadMarker) + Send + 'static,
) -> Result<()> {
    window
        .run_on_main_thread(move || {
            if let Some(mtm) = MainThreadMarker::new() {
                task(mtm);
            }
        })
        .map_err(|error| Error::with_detail(ErrorCode::Internal, error))
}
