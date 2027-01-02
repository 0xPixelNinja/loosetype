//! The guide beside System Settings: a panel like the bar's, which follows that window while it
//! is in front.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::Duration;

use objc2::MainThreadMarker;
use objc2_app_kit::{NSRunningApplication, NSScreen, NSWorkspace};
use objc2_core_foundation::{CFDictionary, CFNumber, CFString, CFType, CGRect};
use objc2_core_graphics::{
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption,
    kCGNullWindowID, kCGWindowBounds, kCGWindowLayer, kCGWindowOwnerPID,
};
use objc2_foundation::{
    NSLocale, NSLocaleLanguageDirection, NSOperatingSystemVersion, NSPoint, NSProcessInfo, NSRect,
    NSSize, NSString,
};
use tauri::WebviewWindow;
use tauri_nspanel::{CollectionBehavior, Panel, PanelLevel};

use crate::panel::{self, LoosetypeBarPanel};
use crate::placement::Rect;
use crate::stand::{Front, Points, from_top, shows, stand};

const SETTINGS: &str = "com.apple.systempreferences";
/// How often the window is looked for, and how often while it moves.
const LOOK: Duration = Duration::from_millis(200);
const FOLLOW: Duration = Duration::from_millis(30);

/// From 27.3 on, macOS has another page for what Loosetype needs and asks a longer question.
pub fn is_split() -> bool {
    NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(NSOperatingSystemVersion {
        majorVersion: 27,
        minorVersion: 3,
        patchVersion: 0,
    })
}

pub struct MacGuide(Arc<Guide>);

struct Guide {
    window: WebviewWindow,
    panel: OnceLock<LoosetypeBarPanel>,
    /// Goes up with each `show` and `hide`, which ends the watching before it.
    turn: AtomicU32,
    is_moving: AtomicBool,
    state: Mutex<State>,
    points_to: Box<dyn Fn(Points) + Send + Sync>,
}

#[derive(Default)]
struct State {
    size: Option<(f64, f64)>,
    had_window: bool,
    frame: Option<Rect>,
    points: Points,
}

impl MacGuide {
    /// Takes over a hidden window. `points_to` runs on the main thread when the list is
    /// somewhere else, seen from the guide.
    pub fn new(window: WebviewWindow, points_to: impl Fn(Points) + Send + Sync + 'static) -> Self {
        Self(Arc::new(Guide {
            window,
            panel: OnceLock::new(),
            turn: AtomicU32::new(0),
            is_moving: AtomicBool::new(false),
            state: Mutex::default(),
            points_to: Box::new(points_to),
        }))
    }

    /// Shows the guide whenever System Settings is in front, until `hide`.
    pub fn show(&self) {
        let turn = self.0.next_turn();
        self.0.state().had_window = false;
        let guide = Arc::clone(&self.0);
        thread::spawn(move || {
            while guide.turn.load(Ordering::Relaxed) == turn {
                let looking = Arc::clone(&guide);
                let asked = guide.window.run_on_main_thread(move || {
                    // A `hide` may have come while this waited.
                    if looking.turn.load(Ordering::Relaxed) == turn
                        && let Some(mtm) = MainThreadMarker::new()
                    {
                        looking.look(mtm);
                    }
                });
                if asked.is_err() {
                    break;
                }
                let moving = guide.is_moving.load(Ordering::Relaxed);
                thread::sleep(if moving { FOLLOW } else { LOOK });
            }
        });
    }

    pub fn hide(&self) {
        self.0.next_turn();
        let guide = Arc::clone(&self.0);
        let asked = self.0.window.run_on_main_thread(move || guide.take_away());
        if let Err(error) = asked {
            tracing::warn!(%error, "the guide was not hidden");
        }
    }

    /// The size of what the page draws, in points.
    pub fn resize(&self, width: u16, height: u16) {
        self.0.state().size = Some((width.into(), height.into()));
    }

    pub fn points(&self) -> Points {
        self.0.state().points
    }
}

impl Guide {
    fn next_turn(&self) -> u32 {
        self.turn.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn take_away(&self) {
        if let Some(panel) = self.panel.get() {
            panel.hide();
        }
        self.state().frame = None;
    }

    fn look(&self, mtm: MainThreadMarker) {
        let panel = match self.panel.get() {
            Some(panel) => panel,
            None => match panel::convert(&self.window) {
                Ok(panel) => self.panel.get_or_init(|| panel),
                // Showing a window that is not a panel would take the focus.
                Err(error) => {
                    tracing::error!(%error, "guide window is not a panel");
                    return;
                }
            },
        };
        let front = front();
        let screens = screens(mtm);
        let window = match (front, main_height(mtm)) {
            (Front::Settings, Some(height)) => {
                settings_window().map(|window| from_top(window, height))
            }
            _ => None,
        };
        let mut state = self.state();
        let shown = shows(front, window.is_some(), state.had_window);
        state.had_window |= window.is_some();
        let place = state
            .size
            .filter(|_| shown)
            .and_then(|(width, height)| stand(window, &screens, width, height, is_mirrored()));
        let Some((frame, points)) = place else {
            drop(state);
            self.is_moving.store(false, Ordering::Relaxed);
            self.take_away();
            return;
        };
        let before = state.frame.replace(frame);
        let turned = std::mem::replace(&mut state.points, points) != points;
        drop(state);
        self.is_moving
            .store(before.is_some_and(|it| it != frame), Ordering::Relaxed);
        if turned {
            (self.points_to)(points);
        }
        if before == Some(frame) {
            return;
        }
        if before.is_none() {
            panel.set_level(PanelLevel::Floating.value());
            panel.set_collection_behavior(
                CollectionBehavior::new()
                    .can_join_all_spaces()
                    .full_screen_auxiliary()
                    .ignores_cycle()
                    .value(),
            );
        }
        panel.as_panel().setFrame_display(
            NSRect::new(
                NSPoint::new(frame.x, frame.y),
                NSSize::new(frame.width, frame.height),
            ),
            true,
        );
        panel.order_front_regardless();
    }
}

fn front() -> Front {
    let front = NSWorkspace::sharedWorkspace().frontmostApplication();
    let id = front.and_then(|app| app.bundleIdentifier());
    match id {
        Some(id) if id.to_string() == SETTINGS => Front::Settings,
        _ => Front::Other,
    }
}

fn rect(frame: NSRect) -> Rect {
    Rect {
        x: frame.origin.x,
        y: frame.origin.y,
        width: frame.size.width,
        height: frame.size.height,
    }
}

/// The usable parts of the screens, the one with the keyboard first.
fn screens(mtm: MainThreadMarker) -> Vec<Rect> {
    let main = NSScreen::mainScreen(mtm);
    let all = NSScreen::screens(mtm);
    main.into_iter()
        .chain(all.iter())
        .map(|screen| rect(screen.visibleFrame()))
        .collect()
}

/// The height of the screen with the menu bar, from which the window list counts.
fn main_height(mtm: MainThreadMarker) -> Option<f64> {
    let screen = NSScreen::screens(mtm).firstObject()?;
    Some(screen.frame().size.height)
}

fn is_mirrored() -> bool {
    let Some(language) = NSLocale::preferredLanguages().firstObject() else {
        return false;
    };
    let language = language.to_string();
    let code = NSString::from_str(language.split('-').next().unwrap_or_default());
    NSLocale::characterDirectionForLanguage(&code) == NSLocaleLanguageDirection::RightToLeft
}

/// The largest ordinary window of System Settings, counted from the top of the main screen.
/// Owner and bounds need no permission, unlike the names of windows, which are not read.
fn settings_window() -> Option<Rect> {
    let settings = NSString::from_str(SETTINGS);
    let running = NSRunningApplication::runningApplicationsWithBundleIdentifier(&settings);
    let pid = i64::from(running.firstObject()?.processIdentifier());
    let option =
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let list = CGWindowListCopyWindowInfo(option, kCGNullWindowID)?;
    // SAFETY: the function documents an array of dictionaries with string keys.
    let list = unsafe { list.cast_unchecked::<CFDictionary<CFString, CFType>>() };
    // SAFETY: constants of the framework.
    let (owner, layer, bounds) = unsafe { (kCGWindowOwnerPID, kCGWindowLayer, kCGWindowBounds) };
    let number = |window: &CFDictionary<CFString, CFType>, key: &CFString| {
        window.get(key)?.downcast_ref::<CFNumber>()?.as_i64()
    };
    list.iter()
        .filter(|window| number(window, owner) == Some(pid) && number(window, layer) == Some(0))
        .filter_map(|window| {
            let bounds = window.get(bounds)?;
            let bounds = bounds.downcast_ref::<CFDictionary>()?;
            let mut found = CGRect::default();
            // SAFETY: the dictionary is the one this function reads, and `found` is writable.
            let read =
                unsafe { CGRectMakeWithDictionaryRepresentation(Some(bounds), &raw mut found) };
            read.then_some(Rect {
                x: found.origin.x,
                y: found.origin.y,
                width: found.size.width,
                height: found.size.height,
            })
        })
        .max_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height)))
}

/// These run on the automatic Mac check, so none of them may open a window.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_list_can_be_read() {
        // The settings are seldom open there. This shows that nothing asks or fails.
        let _ = settings_window();
    }
}
