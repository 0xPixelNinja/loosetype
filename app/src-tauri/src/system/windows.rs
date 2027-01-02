use std::sync::Arc;

use loosetype_context_win::{WindowsContextReader, start_ui_automation};
use loosetype_contracts::{Clock, CodeName, Error, ErrorCode, LanguageTag, OverlayHost, Result};
use loosetype_deliver_win::{WindowsDelivery, WindowsProbe};
use loosetype_hotkeys_win::WindowsHotkeys;
use loosetype_overlay_win::OverlayWin;
use loosetype_permissions_win::WindowsPermissions;
use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_SNATIVELANGUAGENAME};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowRect, IsZoomed, SW_SHOWNORMAL,
};
use windows::core::{HSTRING, PCWSTR, w};
use windows_registry::LOCAL_MACHINE;

use super::SystemParts;
use super::popup::{self, Anchor};
use crate::app::menu::{Action, Menu};

pub fn parts(_app: &AppHandle, clock: Arc<dyn Clock>) -> Result<SystemParts> {
    // Before any part uses it on a thread of its own.
    start_ui_automation();
    Ok(SystemParts {
        hotkeys: Box::new(WindowsHotkeys::new(clock)?),
        probe: Arc::new(WindowsProbe::default()),
        context: Arc::new(WindowsContextReader::new()),
        delivery: Arc::new(WindowsDelivery::default()),
        permissions: Arc::new(WindowsPermissions),
    })
}

pub fn overlay(app: &AppHandle) -> Result<Arc<dyn OverlayHost>> {
    Ok(Arc::new(OverlayWin::new(app.clone())?))
}

pub fn computer() -> (CodeName, u32, fn(&LanguageTag) -> String) {
    (version(), memory_mb(), language_name)
}

fn version() -> CodeName {
    // The functions that ask for the version answer with what the program was made for.
    let build = LOCAL_MACHINE
        .open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .and_then(|key| key.get_string("CurrentBuildNumber"))
        .unwrap_or_default();
    match CodeName::parse(&format!("10.0.{build}")) {
        Ok(version) => version,
        Err(_) => super::unknown(),
    }
}

fn memory_mb() -> u32 {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `status` is valid and says how long it is.
    match unsafe { GlobalMemoryStatusEx(&mut status) } {
        Ok(()) => (status.ullTotalPhys / (1024 * 1024)) as u32,
        Err(_) => 0,
    }
}

fn language_name(tag: &LanguageTag) -> String {
    let mut name = [0_u16; 128];
    let locale = HSTRING::from(tag.as_str());
    // SAFETY: the name ends in zero and the buffer is passed with its length.
    let length = unsafe { GetLocaleInfoEx(&locale, LOCALE_SNATIVELANGUAGENAME, Some(&mut name)) };
    // The length counts the zero at the end.
    match usize::try_from(length) {
        Ok(length) if length > 1 => String::from_utf16_lossy(&name[..length - 1]),
        _ => tag.to_string(),
    }
}

pub fn open_address(address: &str) -> Result<()> {
    let address = HSTRING::from(address);
    // SAFETY: every string ends in zero and outlives the call.
    let opened = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &address,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // Values up to 32 are error numbers.
    if opened.0 as usize > 32 {
        Ok(())
    } else {
        Err(Error::with_detail(
            ErrorCode::Internal,
            windows::core::Error::from_thread(),
        ))
    }
}

pub fn is_in_front(window: isize) -> bool {
    // SAFETY: only asks.
    unsafe { GetForegroundWindow() }.0 as isize == window
}

pub fn is_zoomed(window: isize) -> bool {
    // SAFETY: only asks. A closed window is not maximised.
    unsafe { IsZoomed(HWND(window as *mut _)) }.as_bool()
}

pub fn show_bar_menu(
    app: &AppHandle,
    menu: Menu,
    choose: impl FnOnce(Action) + Send + 'static,
) -> Result<()> {
    let window = app.get_webview_window("bar").ok_or(ErrorCode::NotFound)?;
    let hwnd = window
        .hwnd()
        .map_err(|e| Error::with_detail(ErrorCode::Internal, e))?;
    let mut bar = RECT::default();
    // SAFETY: a closed window gives an error.
    unsafe { GetWindowRect(HWND(hwnd.0.cast()), &mut bar) }
        .map_err(|e| Error::with_detail(ErrorCode::Internal, e))?;
    popup::show(menu, Anchor::Beside(bar), choose);
    Ok(())
}

pub fn show_tray_menu(menu: Menu, choose: impl FnOnce(Action) + Send + 'static) {
    popup::show(menu, Anchor::Pointer, choose);
}
