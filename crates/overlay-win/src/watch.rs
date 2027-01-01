//! Tells when the screens, the session or the window in front change.

use std::cell::OnceCell;

use loosetype_contracts::Result;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, EVENT_SYSTEM_FOREGROUND, KillTimer, PBT_APMRESUMEAUTOMATIC,
    RegisterClassW, SetTimer, WINDOW_EX_STYLE, WINDOW_STYLE, WINEVENT_OUTOFCONTEXT,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_POWERBROADCAST, WM_SETTINGCHANGE, WM_TIMER,
    WM_WTSSESSION_CHANGE, WNDCLASSW, WTS_CONSOLE_CONNECT, WTS_REMOTE_CONNECT, WTS_SESSION_UNLOCK,
};
use windows::core::w;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Change {
    /// Displays were added, removed or resized, the computer woke, or the session moved.
    Screens,
    /// Only the place of the bar may be wrong.
    Surroundings,
}

/// Timer names. A new change restarts the timer, so a burst of messages is handled once.
const SCREENS: usize = 1;
const SURROUNDINGS: usize = 2;
const SCREENS_QUIET_MS: u32 = 1000;
const SURROUNDINGS_QUIET_MS: u32 = 200;

type Handler = Box<dyn Fn(Change)>;

thread_local! {
    static HANDLER: OnceCell<Handler> = const { OnceCell::new() };
}

/// Call once, on the thread that runs the message loop. The handler runs on that thread.
pub(crate) fn start(handler: impl Fn(Change) + 'static) -> Result<()> {
    HANDLER
        .with(|slot| slot.set(Box::new(handler)))
        .map_err(|_| loosetype_contracts::ErrorCode::Busy)?;
    let class = WNDCLASSW {
        lpfnWndProc: Some(receive),
        lpszClassName: w!("loosetype.watch"),
        ..Default::default()
    };
    // SAFETY: the class and the callbacks live as long as the program. The window is never shown;
    // it is a normal one because a message-only window gets no broadcasts.
    unsafe {
        RegisterClassW(&class);
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class.lpszClassName,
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
        .map_err(crate::internal)?;
        if let Err(error) = WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION) {
            tracing::warn!(%error, "session changes are not reported");
        }
        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        if hook.is_invalid() {
            tracing::warn!("window changes are not reported");
        }
    }
    Ok(())
}

fn tell(change: Change) {
    HANDLER.with(|slot| {
        if let Some(handler) = slot.get() {
            handler(change);
        }
    });
}

unsafe extern "system" fn receive(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let later = |timer, quiet| {
        // SAFETY: the window is the one that got this message.
        unsafe { SetTimer(Some(window), timer, quiet, None) };
    };
    match message {
        WM_DISPLAYCHANGE => later(SCREENS, SCREENS_QUIET_MS),
        WM_POWERBROADCAST if wparam.0 == PBT_APMRESUMEAUTOMATIC as usize => {
            later(SCREENS, SCREENS_QUIET_MS);
        }
        WM_WTSSESSION_CHANGE => match wparam.0 as u32 {
            WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => later(SCREENS, SCREENS_QUIET_MS),
            WTS_SESSION_UNLOCK => later(SURROUNDINGS, SURROUNDINGS_QUIET_MS),
            _ => {}
        },
        // The taskbar moved or changed size, or the scaling or text size changed.
        WM_SETTINGCHANGE | WM_DPICHANGED => later(SURROUNDINGS, SURROUNDINGS_QUIET_MS),
        WM_TIMER => {
            // SAFETY: as above.
            if let Err(error) = unsafe { KillTimer(Some(window), wparam.0) } {
                tracing::warn!(%error, "timer not stopped");
            }
            tell(if wparam.0 == SCREENS {
                Change::Screens
            } else {
                Change::Surroundings
            });
        }
        // SAFETY: passes the message on unchanged.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(1)
}

unsafe extern "system" fn foreground(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _window: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    tell(Change::Surroundings);
}
