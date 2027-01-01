//! What Windows says about the screens.

use loosetype_contracts::{ErrorCode, Result};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use windows::core::w;

use crate::placement::{Rect, Screen};

/// The screen with the focused window, or the first screen when no window has the focus.
pub(crate) fn target() -> Result<Screen> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut dpi, mut unused) = (0, 0);
    // SAFETY: both calls only write to the locals, and `cbSize` is set.
    let monitor = unsafe {
        let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused)
            .map_err(crate::internal)?;
        GetMonitorInfoW(monitor, &mut info)
    };
    if !monitor.as_bool() {
        return Err(ErrorCode::Internal.into());
    }
    let work = info.rcWork;
    Ok(Screen {
        work: Rect {
            x: work.left,
            y: work.top,
            width: work.right - work.left,
            height: work.bottom - work.top,
        },
        scale: f64::from(dpi) / 96.0,
        text_scale: text_scale(),
    })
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
