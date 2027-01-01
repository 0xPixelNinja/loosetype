//! Window fixes for the floating bar on Windows.
#![cfg(windows)]

mod announce;
mod placement;
mod screen;
mod watch;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use loosetype_contracts::{BarPlacement, Error, ErrorCode, OverlayHost, Result};
use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOSIZE, SetWindowPos,
};

use crate::watch::Change;

/// The label of the bar's window in the app's configuration.
const LABEL: &str = "bar";
const CLOSE_DEADLINE: Duration = Duration::from_secs(5);

/// The bar's window. The page inside reloads after a display change or sleep, because the window
/// is made again: a transparent one can turn black.
pub struct OverlayWin(Arc<Bar>);

struct Bar {
    app: AppHandle,
    /// What the window should look like. Every change is applied from this, on the main thread.
    wanted: Mutex<Option<BarPlacement>>,
    rebuilding: AtomicBool,
}

impl OverlayWin {
    /// Hides the bar and starts to watch the screens.
    pub fn new(app: AppHandle) -> Result<Self> {
        let bar = Arc::new(Bar {
            app,
            wanted: Mutex::new(None),
            rebuilding: AtomicBool::new(false),
        });
        let watched = Arc::clone(&bar);
        bar.on_main(move |bar| {
            watch::start(move |change| watched.changed(change))?;
            bar.apply()
        })?;
        Ok(Self(bar))
    }

    fn want(&self, placement: Option<BarPlacement>) -> Result<()> {
        *self.0.wanted() = placement;
        self.0.on_main(Bar::apply)
    }
}

impl OverlayHost for OverlayWin {
    fn show(&self, placement: BarPlacement) -> Result<()> {
        self.want(Some(placement))
    }

    fn hide(&self) -> Result<()> {
        self.want(None)
    }

    fn announce(&self, message: &str) -> Result<()> {
        let message = message.to_owned();
        self.0.on_main(move |bar| {
            let window = bar.app.get_webview_window(LABEL);
            let window = window.ok_or(ErrorCode::NotFound)?;
            announce::raise(handle(&window)?, &message)
        })
    }
}

impl Bar {
    fn wanted(&self) -> std::sync::MutexGuard<'_, Option<BarPlacement>> {
        self.wanted.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs at once when the caller is already on the main thread.
    fn on_main<T: Send + 'static>(
        self: &Arc<Self>,
        work: impl FnOnce(&Arc<Self>) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let bar = Arc::clone(self);
        let (send, receive) = mpsc::channel();
        self.app
            .run_on_main_thread(move || {
                // The receiver waits until this is sent.
                let _ = send.send(work(&bar));
            })
            .map_err(internal)?;
        receive.recv().map_err(internal)?
    }

    /// Main thread only.
    fn apply(self: &Arc<Self>) -> Result<()> {
        let wanted = *self.wanted();
        let Some(window) = self.app.get_webview_window(LABEL) else {
            if wanted.is_some() {
                self.rebuild();
            }
            return Ok(());
        };
        match wanted {
            // A page with nothing to draw reports no size.
            Some(placement)
                if placement.width > 0
                    && placement.height > 0
                    && !screen::exclusive_full_screen() =>
            {
                place(&window, placement)
            }
            _ => window.hide().map_err(internal),
        }
    }

    fn changed(self: &Arc<Self>, change: Change) {
        match change {
            Change::Screens => self.rebuild(),
            Change::Surroundings => {
                if let Err(error) = self.apply() {
                    tracing::warn!(%error, "bar not moved");
                }
            }
        }
    }

    /// Makes the window again, away from the main thread: WebView2 deadlocks if a window is made
    /// inside an event handler.
    fn rebuild(self: &Arc<Self>) {
        if self.rebuilding.swap(true, Ordering::SeqCst) {
            return;
        }
        let bar = Arc::clone(self);
        thread::spawn(move || {
            let made = bar.remake();
            bar.rebuilding.store(false, Ordering::SeqCst);
            if let Err(error) = made.and_then(|()| bar.on_main(Bar::apply)) {
                tracing::warn!(%error, "bar not made again");
            }
        });
    }

    fn remake(&self) -> Result<()> {
        if let Some(window) = self.app.get_webview_window(LABEL) {
            window.destroy().map_err(internal)?;
        }
        let began = Instant::now();
        while self.app.get_webview_window(LABEL).is_some() {
            if began.elapsed() > CLOSE_DEADLINE {
                return Err(ErrorCode::Busy.into());
            }
            thread::sleep(Duration::from_millis(20));
        }
        let windows = &self.app.config().app.windows;
        let config = windows
            .iter()
            .find(|window| window.label == LABEL)
            .ok_or(ErrorCode::NotFound)?;
        WebviewWindowBuilder::from_config(&self.app, config)
            .and_then(|builder| builder.visible(false).focused(false).build())
            .map_err(internal)?;
        Ok(())
    }
}

fn place(window: &WebviewWindow, placement: BarPlacement) -> Result<()> {
    let hwnd = handle(window)?;
    let frame = screen::target()?.frame(placement);
    let move_to = |width, height, flags| {
        // SAFETY: the handle belongs to a live window of this thread.
        unsafe {
            SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                frame.x,
                frame.y,
                width,
                height,
                SWP_NOACTIVATE | flags,
            )
        }
        .map_err(internal)
    };
    // Moving first lets the framework react to the new screen's scale before the size is set.
    move_to(0, 0, SWP_NOSIZE)?;
    move_to(frame.width, frame.height, Default::default())?;
    window.show().map_err(internal)
}

fn handle(window: &WebviewWindow) -> Result<HWND> {
    let hwnd = window.hwnd().map_err(internal)?;
    Ok(HWND(hwnd.0.cast()))
}

fn internal(error: impl std::fmt::Display) -> Error {
    Error::with_detail(ErrorCode::Internal, error)
}
