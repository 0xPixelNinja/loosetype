//! The main window's own title strip: what its page is told, and what its buttons do.

use std::sync::{Mutex, MutexGuard, PoisonError};

use loosetype_contracts::{Error, ErrorCode, Result};
use serde::{Deserialize, Serialize};
use tauri::utils::config::WindowConfig;
use tauri::{AppHandle, Manager, RunEvent, WebviewWindow, WebviewWindowBuilder, WindowEvent, Wry};
use tauri_specta::Event;

pub const MAIN: &str = "main";

/// Where the pointer is, seen from the maximise button. Its page cannot tell on Windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum Pointer {
    #[default]
    Away,
    Over,
    Pressed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct FrameView {
    pub is_active: bool,
    pub is_maximized: bool,
    pub is_fullscreen: bool,
    pub maximize: Pointer,
}

/// Sent when any of it changed.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Event)]
#[serde(transparent)]
pub struct FrameNotice(pub FrameView);

#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum FrameAction {
    Minimize,
    /// Or back to the size before.
    Maximize,
    Close,
}

/// A part of the window, in the pixels of the screen.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type)]
pub struct Patch {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// What the page was told last.
#[derive(Default)]
pub struct Told(Mutex<FrameView>);

/// Linux shows only fake data and keeps the frame of the system.
pub fn builder<'a>(
    handle: &'a AppHandle,
    config: &WindowConfig,
) -> tauri::Result<WebviewWindowBuilder<'a, Wry, AppHandle>> {
    let builder = WebviewWindowBuilder::from_config(handle, config)?;
    #[cfg(windows)]
    let builder = builder.decorations(false);
    Ok(builder)
}

pub fn follow(handle: &AppHandle, event: &RunEvent) {
    if let RunEvent::WindowEvent {
        label,
        event: event @ (WindowEvent::Resized(_) | WindowEvent::Focused(_)),
        ..
    } = event
        && label == MAIN
        && let Some(window) = handle.get_webview_window(MAIN)
        && let Ok(now) = look(&window)
    {
        tell(handle, |view| {
            *view = FrameView {
                is_active: match event {
                    WindowEvent::Focused(is_active) => *is_active,
                    _ => now.is_active,
                },
                maximize: view.maximize,
                ..now
            }
        });
    }
}

fn look(window: &WebviewWindow) -> tauri::Result<FrameView> {
    Ok(FrameView {
        is_active: is_active(window)?,
        is_maximized: is_maximized(window)?,
        is_fullscreen: window.is_fullscreen()?,
        maximize: Pointer::default(),
    })
}

/// While Windows tells of the new size, the window library still has the old answer.
pub fn is_maximized(window: &WebviewWindow) -> tauri::Result<bool> {
    #[cfg(windows)]
    return Ok(crate::system::is_zoomed(window.hwnd()?.0 as isize));
    #[cfg(not(windows))]
    window.is_maximized()
}

/// On Windows the page has the focus, and the window then says that it has none.
fn is_active(window: &WebviewWindow) -> tauri::Result<bool> {
    #[cfg(windows)]
    return Ok(crate::system::is_in_front(window.hwnd()?.0 as isize));
    #[cfg(not(windows))]
    window.is_focused()
}

pub fn tell(handle: &AppHandle, change: impl FnOnce(&mut FrameView)) {
    let state = handle.state();
    let mut view = told(&state);
    let before = *view;
    change(&mut view);
    if *view != before
        && let Err(error) = FrameNotice(*view).emit(handle)
    {
        tracing::warn!(%error, "the window did not hear of its frame");
    }
}

fn told(state: &Told) -> MutexGuard<'_, FrameView> {
    state.0.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn view(handle: &AppHandle) -> Result<FrameView> {
    let now = look(&window(handle)?).map_err(failed)?;
    *told(&handle.state()) = now;
    Ok(now)
}

pub fn act(handle: &AppHandle, action: FrameAction) -> Result<()> {
    let window = window(handle)?;
    match action {
        FrameAction::Minimize => window.minimize(),
        FrameAction::Maximize if window.is_maximized().map_err(failed)? => window.unmaximize(),
        FrameAction::Maximize => window.maximize(),
        FrameAction::Close => window.close(),
    }
    .map_err(failed)
}

/// Tells Windows where the page draws the maximise button.
pub fn place_maximize(handle: &AppHandle, patch: Patch) -> Result<()> {
    #[cfg(windows)]
    {
        let window = window(handle)?;
        let hwnd = window.hwnd().map_err(failed)?.0 as isize;
        let app = handle.clone();
        handle
            .run_on_main_thread(move || crate::system::cover_maximize(hwnd, patch, app))
            .map_err(failed)?;
    }
    #[cfg(not(windows))]
    let _ = (handle, patch);
    Ok(())
}

fn window(handle: &AppHandle) -> Result<WebviewWindow> {
    Ok(handle.get_webview_window(MAIN).ok_or(ErrorCode::NotFound)?)
}

fn failed(error: tauri::Error) -> Error {
    Error::with_detail(ErrorCode::Internal, error)
}
