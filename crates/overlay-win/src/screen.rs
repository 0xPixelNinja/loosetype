//! What Windows says about the screens.

use loosetype_contracts::{ErrorCode, Result};
use windows::Win32::Foundation::{ERROR_SUCCESS, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO,
    MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetShellWindow, GetWindowRect,
};
use windows::core::w;

use crate::placement::{Rect, Screen};

/// The screen with the focused window, or the first screen when no window has the focus.
pub(crate) fn focused() -> HMONITOR {
    // SAFETY: both calls only take and return handles.
    unsafe { MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY) }
}

/// The screen at a point, or the one closest to it.
pub(crate) fn under((x, y): (i32, i32)) -> HMONITOR {
    // SAFETY: takes a point and returns a handle.
    unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) }
}

/// Fails for a screen that is gone.
pub(crate) fn read(monitor: HMONITOR) -> Result<Screen> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut dpi, mut unused) = (0, 0);
    // SAFETY: both calls only write to the locals, and `cbSize` is set.
    let found = unsafe {
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused)
            .map_err(crate::internal)?;
        GetMonitorInfoW(monitor, &mut info)
    };
    if !found.as_bool() {
        return Err(ErrorCode::Internal.into());
    }
    let whole = rect(info.rcMonitor);
    Ok(Screen {
        monitor: whole,
        work: rect(info.rcWork),
        full_screen: window_in_front().is_some_and(|window| window.covers(whole)),
        scale: f64::from(dpi) / 96.0,
        text_scale: text_scale(),
    })
}

fn rect(area: RECT) -> Rect {
    Rect {
        x: area.left,
        y: area.top,
        width: area.right - area.left,
        height: area.bottom - area.top,
    }
}

/// The frame of the program window in front. The desktop is none.
fn window_in_front() -> Option<Rect> {
    let mut class = [0_u16; 16];
    let mut frame = RECT::default();
    // SAFETY: the buffers are valid for the calls, and a window that is gone gives an error.
    unsafe {
        let window = GetForegroundWindow();
        if window == GetShellWindow() {
            return None;
        }
        let length = GetClassNameW(window, &mut class);
        // The desktop moves into one of these when the wallpaper changes by itself.
        if String::from_utf16_lossy(&class[..length.max(0) as usize]) == "WorkerW" {
            return None;
        }
        GetWindowRect(window, &mut frame).ok()?;
    }
    Some(rect(frame))
}

/// Whether a program owns the whole screen. A window shown over it would throw it out of that
/// mode.
pub(crate) fn exclusive_full_screen() -> bool {
    // SAFETY: the call takes nothing and returns a number.
    let state = unsafe { SHQueryUserNotificationState() };
    state.is_ok_and(|state| state == QUNS_RUNNING_D3D_FULL_SCREEN)
}

/// The text size from the accessibility settings. WebView2 zooms the page by it.
fn text_scale() -> f64 {
    let mut percent = 0_u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the names are constant, and `size` is the size of `percent`.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Accessibility"),
            w!("TextScaleFactor"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut percent).cast()),
            Some(&mut size),
        )
    };
    // The value is missing until the user changes the setting.
    if status == ERROR_SUCCESS {
        f64::from(percent.clamp(100, 225)) / 100.0
    } else {
        1.0
    }
}
