//! Window fixes for the floating bar on Windows.
#![cfg(windows)]

mod announce;
mod drag;
mod placement;
mod screen;
mod watch;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use loosetype_contracts::{BarPlacement, BarSpot, Error, ErrorCode, OverlayHost, Result};
use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowRect, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOSIZE, SetWindowPos,
};

use crate::drag::Pointer;
use crate::placement::{Grip, Rect};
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
    /// Set while the bar hangs on the pointer.
    grip: Mutex<Option<Grip>>,
    /// The screen the user put the bar on, and the window that had the focus then. The bar stays
    /// there until another window gets the focus.
    dropped: Mutex<Option<(usize, usize)>>,
}

impl OverlayWin {
    /// Hides the bar and starts to watch the screens.
    pub fn new(app: AppHandle) -> Result<Self> {
        let bar = Arc::new(Bar {
            app,
            wanted: Mutex::new(None),
            rebuilding: AtomicBool::new(false),
            grip: Mutex::new(None),
            dropped: Mutex::new(None),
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

    fn drag(&self) -> Result<Option<BarSpot>> {
        let bar = &self.0;
        let Some(grip) = bar.on_main(Bar::pick_up)? else {
            return Ok(None);
        };
        let mut pointer = drag::pointer();
        while pointer == Pointer::Held {
            thread::sleep(drag::STEP);
            if let Err(error) = bar.on_main(Bar::apply) {
                tracing::warn!(%error, "bar not moved");
            }
            pointer = drag::pointer();
        }
        let moved = bar.on_main(move |bar| bar.put_down(grip, pointer == Pointer::Released));
        let Some((from, to, spot)) = moved? else {
            return Ok(None);
        };
        bar.glide(from, to)?;
        bar.on_main(Bar::apply)?;
        Ok((pointer == Pointer::Released).then_some(spot))
    }

    fn announce(&self, message: &str) -> Result<()> {
        let message = message.to_owned();
        self.0.on_main(move |bar| {
            // Setup draws a bar on its own page, which is read there.
            if bar.wanted().is_none() {
                return Ok(());
            }
            let window = bar.app.get_webview_window(LABEL);
            let window = window.ok_or(ErrorCode::NotFound)?;
            announce::raise(handle(&window)?, &message)
        })
    }
}

impl Bar {
    fn wanted(&self) -> MutexGuard<'_, Option<BarPlacement>> {
        lock(&self.wanted)
    }

    /// Moves the bar to where it belongs now. Never call it from the main thread.
    fn follow(self: &Arc<Self>) -> Result<()> {
        if let Some((from, to)) = self.on_main(Bar::way_home)? {
            self.glide(from, to)?;
        }
        self.on_main(Bar::apply)
    }

    /// `None` when the bar is where it belongs, hidden or picked up.
    fn way_home(self: &Arc<Self>) -> Result<Option<(Rect, Rect)>> {
        let wanted = *self.wanted();
        let (Some(placement), Some(window)) = (wanted, self.app.get_webview_window(LABEL)) else {
            return Ok(None);
        };
        if lock(&self.grip).is_some() || !window.is_visible().map_err(internal)? {
            return Ok(None);
        }
        let from = frame_of(handle(&window)?)?;
        let to = self.screen()?.frame(placement);
        Ok((from != to).then_some((from, to)))
    }

    fn glide(self: &Arc<Self>, from: Rect, to: Rect) -> Result<()> {
        for part in drag::movement() {
            thread::sleep(drag::STEP);
            self.on_main(move |bar| bar.set_frame(from.towards(to, part)))?;
        }
        Ok(())
    }

    /// `None` when there is no bar to pick up.
    fn pick_up(self: &Arc<Self>) -> Result<Option<Grip>> {
        let (Some(_), Some(window)) = (*self.wanted(), self.app.get_webview_window(LABEL)) else {
            return Ok(None);
        };
        let Some(at) = drag::position() else {
            return Ok(None);
        };
        if lock(&self.grip).is_some() {
            return Err(ErrorCode::Busy.into());
        }
        let grip = screen::read(screen::under(at))?.grip(frame_of(handle(&window)?)?, at);
        drag::forget_escape();
        *lock(&self.grip) = Some(grip);
        Ok(Some(grip))
    }

    /// Lets go. Answers with the movement to the place, and the place.
    fn put_down(self: &Arc<Self>, grip: Grip, keep: bool) -> Result<Option<(Rect, Rect, BarSpot)>> {
        *lock(&self.grip) = None;
        let mut wanted = self.wanted();
        let (Some(placement), Some(window)) = (wanted.as_mut(), self.app.get_webview_window(LABEL))
        else {
            return Ok(None);
        };
        let from = frame_of(handle(&window)?)?;
        if keep && let Some(at) = drag::position() {
            let monitor = screen::under(at);
            let screen = screen::read(monitor)?;
            placement.spot = screen.nearest(*placement, screen.held(*placement, grip, at));
            // SAFETY: takes nothing and returns a handle.
            let focused = unsafe { GetForegroundWindow() };
            *lock(&self.dropped) = Some((monitor.0 as usize, focused.0 as usize));
        }
        let to = self.screen()?.frame(*placement);
        Ok(Some((from, to, placement.spot)))
    }

    /// The screen the bar belongs on.
    fn screen(&self) -> Result<placement::Screen> {
        let mut dropped = lock(&self.dropped);
        if let Some((monitor, window)) = *dropped {
            // SAFETY: takes nothing and returns a handle.
            let focused = unsafe { GetForegroundWindow() };
            if focused.0 as usize == window
                && let Ok(screen) = screen::read(HMONITOR(monitor as *mut _))
            {
                return Ok(screen);
            }
            *dropped = None;
        }
        screen::read(screen::focused())
    }

    fn set_frame(self: &Arc<Self>, frame: Rect) -> Result<()> {
        match self.app.get_webview_window(LABEL) {
            Some(window) => set_frame(handle(&window)?, frame),
            None => Ok(()),
        }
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
                let grip = *lock(&self.grip);
                match (grip, drag::position()) {
                    (Some(grip), Some(at)) => {
                        let screen = screen::read(screen::under(at))?;
                        set_frame(handle(&window)?, screen.held(placement, grip, at))
                    }
                    _ => {
                        set_frame(handle(&window)?, self.screen()?.frame(placement))?;
                        window.show().map_err(internal)
                    }
                }
            }
            _ => window.hide().map_err(internal),
        }
    }

    fn changed(self: &Arc<Self>, change: Change) {
        match change {
            Change::Screens => {
                *lock(&self.dropped) = None;
                self.rebuild();
            }
            Change::Surroundings => {
                let bar = Arc::clone(self);
                // The movement takes a while, and this is the main thread.
                thread::spawn(move || {
                    if let Err(error) = bar.follow() {
                        tracing::warn!(%error, "bar not moved");
                    }
                });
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

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn set_frame(hwnd: HWND, frame: Rect) -> Result<()> {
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
    move_to(frame.width, frame.height, Default::default())
}

fn frame_of(hwnd: HWND) -> Result<Rect> {
    let mut window = RECT::default();
    // SAFETY: a closed window gives an error.
    unsafe { GetWindowRect(hwnd, &mut window) }.map_err(internal)?;
    Ok(Rect {
        x: window.left,
        y: window.top,
        width: window.right - window.left,
        height: window.bottom - window.top,
    })
}

fn handle(window: &WebviewWindow) -> Result<HWND> {
    let hwnd = window.hwnd().map_err(internal)?;
    Ok(HWND(hwnd.0.cast()))
}

fn internal(error: impl std::fmt::Display) -> Error {
    Error::with_detail(ErrorCode::Internal, error)
}
