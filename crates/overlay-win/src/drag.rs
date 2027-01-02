//! The pointer while the bar is picked up, and the movement after it is let go.

use std::time::Duration;

use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, SM_SWAPBUTTON, SPI_GETCLIENTAREAANIMATION,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::BOOL;

/// How often the bar follows the pointer.
pub(crate) const STEP: Duration = Duration::from_millis(8);
const MOVEMENT: Duration = Duration::from_millis(160);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pointer {
    Held,
    Released,
    /// Escape, or the pointer cannot be read, as behind a locked screen.
    Lost,
}

pub(crate) fn position() -> Option<(i32, i32)> {
    let mut at = POINT::default();
    // SAFETY: writes to the local.
    unsafe { GetCursorPos(&mut at) }.ok()?;
    Some((at.x, at.y))
}

/// Forgets an Escape pressed before the bar was picked up.
pub(crate) fn forget_escape() {
    // SAFETY: takes a number and returns a number.
    unsafe { GetAsyncKeyState(VK_ESCAPE.0.into()) };
}

pub(crate) fn pointer() -> Pointer {
    // SAFETY: all calls take a number and return a number.
    let (escape, button) = unsafe {
        // Left-handed people swap the buttons, and this call reads the physical ones.
        let main = if GetSystemMetrics(SM_SWAPBUTTON) == 0 {
            VK_LBUTTON
        } else {
            VK_RBUTTON
        };
        (
            GetAsyncKeyState(VK_ESCAPE.0.into()) != 0,
            GetAsyncKeyState(main.0.into()) < 0,
        )
    };
    if escape || position().is_none() {
        Pointer::Lost
    } else if button {
        Pointer::Held
    } else {
        Pointer::Released
    }
}

/// How far along each step of a movement is, ending at 1. Only the end where the system has
/// animations switched off.
pub(crate) fn movement() -> impl Iterator<Item = f64> {
    let mut animates = BOOL(1);
    // SAFETY: this setting writes one `BOOL`.
    let asked = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut animates).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    let steps = if asked.is_ok() && !animates.as_bool() {
        1
    } else {
        (MOVEMENT.as_millis() / STEP.as_millis()) as u32
    };
    // Fast at first, and slow into the place.
    (1..=steps).map(move |step| 1.0 - (1.0 - f64::from(step) / f64::from(steps)).powi(3))
}
