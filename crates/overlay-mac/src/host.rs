//! `OverlayHost` on macOS. A call records what is wanted and asks the main thread to make the
//! screen match. It never waits for the main thread, so no caller can deadlock, and a late or
//! out-of-order turn still ends in the latest state.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use loosetype_contracts::{BarPlacement, BarSpot, Error, ErrorCode, OverlayHost, Result};
use objc2::MainThreadMarker;
use tauri::WebviewWindow;

use crate::dock::{self, Dock};
use crate::drag::{self, Pointer};
use crate::panel::{self, Dropped, LoosetypeBarPanel};
use crate::placement::{Grip, Rect, at_an_edge, dock_out, from_top_left, held};
use crate::{announce, watch};

/// A change of space or into full screen is drawn for about this long after it is announced.
const SETTLED_AFTER: Duration = Duration::from_millis(700);
/// How often a hidden Dock is looked at while the pointer is at an edge or on it.
const DOCK_STEP: Duration = Duration::from_millis(100);
/// The Dock waits a moment before it comes out. Without one after this long there is none here.
const DOCK_WAIT: Duration = Duration::from_secs(2);

pub struct MacOverlay {
    bar: Arc<Bar>,
}

struct Bar {
    window: WebviewWindow,
    panel: OnceLock<LoosetypeBarPanel>,
    wanted: Mutex<Option<BarPlacement>>,
    /// Set while the bar hangs on the pointer.
    grip: Mutex<Option<Grip>>,
    dropped: Mutex<Option<Dropped>>,
    /// The part of a hidden Dock that is out, which the bar makes room for.
    dock: Mutex<Option<Rect>>,
    watches_dock: AtomicBool,
}

impl MacOverlay {
    /// Takes over the bar's window and hides it until the first `show`. One for each app.
    pub fn new(window: WebviewWindow) -> Result<Self> {
        let bar = Arc::new(Bar {
            window,
            panel: OnceLock::new(),
            wanted: Mutex::new(None),
            grip: Mutex::new(None),
            dropped: Mutex::new(None),
            dock: Mutex::new(None),
            watches_dock: AtomicBool::new(false),
        });
        bar.refresh()?;
        Ok(Self { bar })
    }

    fn want(&self, wanted: Option<BarPlacement>) -> Result<()> {
        *lock(&self.bar.wanted) = wanted;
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

    fn drag(&self) -> Result<Option<BarSpot>> {
        let bar = &self.bar;
        let Some(grip) = bar.ask(Bar::pick_up)?? else {
            return Ok(None);
        };
        let mut pointer = Pointer::Held;
        while pointer == Pointer::Held {
            thread::sleep(drag::STEP);
            bar.refresh()?;
            pointer = drag::pointer();
        }
        let keep = pointer == Pointer::Released;
        let Some((from, to, spot)) = bar.ask(move |bar, mtm| bar.put_down(grip, keep, mtm))? else {
            return Ok(None);
        };
        bar.glide(from, to)?;
        bar.refresh()?;
        Ok(keep.then_some(spot))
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

    /// Runs `task` on the main thread and waits for its answer. Never call it from that thread.
    fn ask<T: Send + 'static>(
        self: &Arc<Self>,
        task: impl FnOnce(&Self, MainThreadMarker) -> T + Send + 'static,
    ) -> Result<T> {
        let bar = Arc::clone(self);
        let (send, receive) = mpsc::channel();
        on_main(&self.window, move |mtm| {
            // The receiver waits until this is sent.
            let _ = send.send(task(&bar, mtm));
        })?;
        receive
            .recv()
            .map_err(|error| Error::with_detail(ErrorCode::Internal, error))
    }

    /// Moves the bar to where it belongs now, and once more when the change has settled. Never
    /// call it from the main thread.
    fn follow(self: &Arc<Self>) -> Result<()> {
        for wait in [Duration::ZERO, SETTLED_AFTER] {
            thread::sleep(wait);
            if let Some((from, to)) = self.ask(Bar::way_home)? {
                self.glide(from, to)?;
            }
            self.refresh()?;
        }
        Ok(())
    }

    /// `None` when the bar is where it belongs, hidden or picked up.
    fn way_home(&self, mtm: MainThreadMarker) -> Option<(Rect, Rect)> {
        let (panel, placement) = (self.panel.get()?, (*lock(&self.wanted))?);
        if lock(&self.grip).is_some() {
            return None;
        }
        let from = panel::frame(panel);
        let screen = panel::screen(&mut lock(&self.dropped), mtm)?;
        let to = panel::home(screen, placement, *lock(&self.dock));
        (from != to).then_some((from, to))
    }

    fn glide(self: &Arc<Self>, from: Rect, to: Rect) -> Result<()> {
        for part in drag::movement() {
            thread::sleep(drag::STEP);
            self.ask(move |bar, _| {
                if let Some(panel) = bar.panel.get() {
                    panel::set_frame(panel, from.towards(to, part));
                }
            })?;
        }
        Ok(())
    }

    /// Starts to watch a hidden Dock when the pointer pushes against an edge. One watch at a time.
    fn pointer_moved(self: &Arc<Self>, mtm: MainThreadMarker) {
        if lock(&self.wanted).is_none()
            || self.watches_dock.load(Ordering::SeqCst)
            || !panel::pointer_at_an_edge(mtm)
        {
            return;
        }
        self.watches_dock.store(true, Ordering::SeqCst);
        let bar = Arc::clone(self);
        thread::spawn(move || {
            if let Err(error) = bar.watch_dock() {
                tracing::warn!(code = %error, "bar not moved off the Dock");
            }
            *lock(&bar.dock) = None;
            bar.watches_dock.store(false, Ordering::SeqCst);
        });
    }

    /// Follows the Dock until it is gone and the pointer has left. Without full access its place
    /// is unknown and the bar stays where it is.
    fn watch_dock(self: &Arc<Self>) -> Result<()> {
        let Some(dock) = Dock::find() else {
            // Not to be asked again at once while the pointer rests there.
            thread::sleep(DOCK_WAIT);
            return Ok(());
        };
        let mut since_out = Instant::now();
        loop {
            let frame = dock.frame();
            let Some(at_edge) = self.ask(move |bar, mtm| bar.see_dock(frame, mtm))? else {
                break;
            };
            if let Some((from, to)) = self.ask(Bar::way_home)? {
                self.glide(from, to)?;
            }
            if lock(&self.dock).is_some() {
                since_out = Instant::now();
            } else if !at_edge || since_out.elapsed() > DOCK_WAIT {
                break;
            }
            thread::sleep(DOCK_STEP);
        }
        *lock(&self.dock) = None;
        if let Some((from, to)) = self.ask(Bar::way_home)? {
            self.glide(from, to)?;
        }
        Ok(())
    }

    /// Notes what of the Dock is out on the bar's screen, and answers whether the pointer is at
    /// an edge. `None` when there is nothing to watch: no bar, or a Dock that does not hide.
    fn see_dock(&self, frame: Option<Rect>, mtm: MainThreadMarker) -> Option<bool> {
        let screen = panel::screen(&mut lock(&self.dropped), mtm)?;
        if lock(&self.wanted).is_none() || lock(&self.grip).is_some() || !screen.dock_hidden() {
            return None;
        }
        let pointer = drag::position();
        let first_height = panel::first_height(mtm)?;
        *lock(&self.dock) = frame.and_then(|frame| {
            let frame = from_top_left(frame, first_height);
            dock_out(frame, screen.frame, pointer)
        });
        Some(at_an_edge(screen.frame, pointer))
    }

    /// `None` when there is no bar to pick up.
    fn pick_up(&self, _: MainThreadMarker) -> Result<Option<Grip>> {
        let (Some(panel), Some(_)) = (self.panel.get(), *lock(&self.wanted)) else {
            return Ok(None);
        };
        let mut grip = lock(&self.grip);
        if grip.is_some() {
            return Err(ErrorCode::Busy.into());
        }
        *grip = Some(panel::frame(panel).grip(drag::position()));
        Ok(*grip)
    }

    /// Lets go. Answers with the movement to the place, and the place.
    fn put_down(
        &self,
        grip: Grip,
        keep: bool,
        mtm: MainThreadMarker,
    ) -> Option<(Rect, Rect, BarSpot)> {
        *lock(&self.grip) = None;
        let mut wanted = lock(&self.wanted);
        let (Some(placement), Some(panel)) = (wanted.as_mut(), self.panel.get()) else {
            return None;
        };
        let mut dropped = lock(&self.dropped);
        let screen = if keep {
            panel::drop_here(&mut dropped, mtm)
        } else {
            panel::screen(&mut dropped, mtm)
        }?;
        if keep {
            placement.spot = screen.nearest(*placement, held(*placement, grip, drag::position()));
        }
        Some((
            panel::frame(panel),
            screen.place(*placement),
            placement.spot,
        ))
    }

    fn update(self: &Arc<Self>, mtm: MainThreadMarker) {
        let panel = match self.panel.get() {
            Some(panel) => panel,
            None => match panel::convert(&self.window) {
                Ok(panel) => {
                    let bar = Arc::downgrade(self);
                    watch::start(move || {
                        if let Some(bar) = bar.upgrade() {
                            thread::spawn(move || {
                                if let Err(error) = bar.follow() {
                                    tracing::warn!(code = %error, "bar not repaired");
                                }
                            });
                        }
                    });
                    let bar = Arc::downgrade(self);
                    dock::on_pointer_moved(move || {
                        if let (Some(bar), Some(mtm)) = (bar.upgrade(), MainThreadMarker::new()) {
                            bar.pointer_moved(mtm);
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
        let wanted = *lock(&self.wanted);
        let grip = *lock(&self.grip);
        let dock = *lock(&self.dock);
        panel::arrange(panel, wanted, grip, dock, &mut lock(&self.dropped), mtm);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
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
