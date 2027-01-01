//! What Windows says about the screens.

use loosetype_contracts::{ErrorCode, Result};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use windows::core::{HRESULT, PCWSTR, link, w};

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
    link!("shell32.dll" "system" fn SHQueryUserNotificationState(state: *mut i32) -> HRESULT);
    const RUNNING_D3D_FULL_SCREEN: i32 = 3;
    let mut state = 0;
    // SAFETY: the call writes one number to the local.
    let asked = unsafe { SHQueryUserNotificationState(&mut state) };
    asked.is_ok() && state == RUNNING_D3D_FULL_SCREEN
}

/// The text size from the accessibility settings. WebView2 zooms the page by it.
fn text_scale() -> f64 {
    link!("advapi32.dll" "system" fn RegGetValueW(
        key: isize,
        subkey: PCWSTR,
        value: PCWSTR,
        flags: u32,
        kind: *mut u32,
        data: *mut u32,
        size: *mut u32,
    ) -> u32);
    const CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
    const ONLY_NUMBER: u32 = 0x10;
    let mut percent = 0;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the names are constant, and `size` is the size of `percent`.
    let status = unsafe {
        RegGetValueW(
            CURRENT_USER,
            w!("Software\\Microsoft\\Accessibility"),
            w!("TextScaleFactor"),
            ONLY_NUMBER,
            std::ptr::null_mut(),
            &mut percent,
            &mut size,
        )
    };
    // The value is missing until the user changes the setting.
    if status == 0 {
        f64::from(percent.clamp(100, 225)) / 100.0
    } else {
        1.0
    }
}
