//! A native menu on a thread of its own, so that the windows go on while it is open.
//!
//! For the bar it must not take the focus from the app the user types in. Windows then leaves the
//! menu open when the user clicks elsewhere or presses Escape, so a timer watches for that.

use std::thread;

use loosetype_contracts::{Error, ErrorCode, Result};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_ESCAPE, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DestroyMenu, DestroyWindow, EndMenu,
    GetClassNameW, GetCursorPos, HMENU, KillTimer, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING,
    SetForegroundWindow, SetTimer, TPM_LAYOUTRTL, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TPM_VERTICAL, TPMPARAMS, TrackPopupMenuEx, WINDOW_STYLE, WS_EX_TOOLWINDOW, WindowFromPoint,
};
use windows::core::{HSTRING, w};

use crate::app::menu::{Action, Entry, Menu};

const WATCH_EVERY_MS: u32 = 30;
/// The window class of every native menu.
const MENU_CLASS: &str = "#32768";

pub enum Anchor {
    /// At the pointer if it is on this part of the screen, and otherwise beside it. The focus
    /// stays where it is.
    Beside(RECT),
    /// At the pointer, with the focus.
    Pointer,
}

pub fn show(menu: Menu, anchor: Anchor, choose: impl FnOnce(Action) + Send + 'static) {
    thread::spawn(move || match track(&menu, &anchor) {
        Ok(Some(action)) => choose(action),
        Ok(None) => {}
        Err(error) => tracing::warn!(code = %error.code, "menu not shown"),
    });
}

fn track(menu: &Menu, anchor: &Anchor) -> Result<Option<Action>> {
    let mut actions = Vec::new();
    let native = Native(build(menu, &mut actions)?);
    let mut flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_VERTICAL;
    if menu.iter().any(reads_right_to_left) {
        flags |= TPM_LAYOUTRTL;
    }
    let mut at = POINT::default();
    let mut around = TPMPARAMS {
        cbSize: size_of::<TPMPARAMS>() as u32,
        ..Default::default()
    };
    // SAFETY: the window and the menu live until the end of this function, on this thread.
    let chosen = unsafe {
        GetCursorPos(&mut at).map_err(failed)?;
        let owner = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            None,
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )
        .map_err(failed)?;
        match anchor {
            Anchor::Beside(bar) => {
                if !contains(bar, at) {
                    at = POINT {
                        x: bar.left,
                        y: bar.top,
                    };
                }
                around.rcExclude = *bar;
            }
            Anchor::Pointer => drop(SetForegroundWindow(owner)),
        }
        // Forget presses from before the menu.
        pressed();
        let timer = SetTimer(None, 0, WATCH_EVERY_MS, Some(watch));
        let chosen = TrackPopupMenuEx(native.0, flags.0, at.x, at.y, owner, Some(&around));
        if let Err(error) = KillTimer(None, timer).and(DestroyWindow(owner)) {
            tracing::debug!(%error, "menu not tidied up");
        }
        chosen.0
    };
    // Zero is no choice; the numbers start at one.
    let place = usize::try_from(chosen).unwrap_or(0).checked_sub(1);
    Ok(place.and_then(|place| actions.into_iter().nth(place)))
}

/// Destroying a menu destroys the menus inside it.
struct Native(HMENU);

impl Drop for Native {
    fn drop(&mut self) {
        // SAFETY: made by `build` and destroyed once.
        unsafe {
            let _ = DestroyMenu(self.0);
        }
    }
}

/// The number of an item is its place in `actions`, plus one.
fn build(entries: &[Entry], actions: &mut Vec<Action>) -> Result<HMENU> {
    // SAFETY: every string ends in zero, and Windows copies it.
    unsafe {
        let menu = CreatePopupMenu().map_err(failed)?;
        for entry in entries {
            match entry {
                Entry::Item {
                    label,
                    checked,
                    action,
                } => {
                    actions.push(action.clone());
                    let flags = if *checked {
                        MF_STRING | MF_CHECKED
                    } else {
                        MF_STRING
                    };
                    AppendMenuW(menu, flags, actions.len(), &visible(label))
                }
                Entry::Group { label, entries } => {
                    let inner = build(entries, actions)?;
                    AppendMenuW(menu, MF_POPUP, inner.0 as usize, &visible(label))
                }
                Entry::Separator => AppendMenuW(menu, MF_SEPARATOR, 0, None),
            }
            .map_err(failed)?;
        }
        Ok(menu)
    }
}

fn reads_right_to_left(entry: &Entry) -> bool {
    let (Entry::Item { label, .. } | Entry::Group { label, .. }) = entry else {
        return false;
    };
    // Hebrew, Arabic and their extensions.
    label.contains(|c| ('\u{590}'..='\u{8ff}').contains(&c))
}

/// A single `&` in a menu underlines the next letter.
fn visible(label: &str) -> HSTRING {
    label.replace('&', "&&").into()
}

fn contains(area: &RECT, point: POINT) -> bool {
    (area.left..area.right).contains(&point.x) && (area.top..area.bottom).contains(&point.y)
}

/// Whether a button or Escape is down or was pressed since the last time.
fn pressed() -> bool {
    let hit = |key: VIRTUAL_KEY| {
        // SAFETY: takes a number and returns a number.
        unsafe { GetAsyncKeyState(key.0.into()) != 0 }
    };
    // All are asked, as asking is what forgets an old press.
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_ESCAPE]
        .map(hit)
        .contains(&true)
}

unsafe extern "system" fn watch(_window: HWND, _message: u32, _timer: usize, _time: u32) {
    if !pressed() || on_a_menu() {
        return;
    }
    // SAFETY: closes the menu of this thread, and does nothing without one.
    unsafe {
        let _ = EndMenu();
    }
}

fn on_a_menu() -> bool {
    let mut at = POINT::default();
    let mut class = [0_u16; 16];
    // SAFETY: the buffers are valid for the calls. A window that is gone gives an empty name.
    let length = unsafe {
        if GetCursorPos(&mut at).is_err() || GetAsyncKeyState(VK_ESCAPE.0.into()) < 0 {
            return false;
        }
        GetClassNameW(WindowFromPoint(at), &mut class)
    };
    String::from_utf16_lossy(&class[..length.max(0) as usize]) == MENU_CLASS
}

fn failed(error: windows::core::Error) -> Error {
    Error::with_detail(ErrorCode::Internal, error)
}
