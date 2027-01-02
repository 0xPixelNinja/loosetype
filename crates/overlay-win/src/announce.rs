//! Messages for screen readers.
//!
//! A screen reader drops a notification from a program that is not in front, and the bar never
//! is. So the bar's window is a live region instead: its title is the message, and the event is
//! read from any window that stays on top. Nobody sees the title, as the bar has no frame and no
//! place in the taskbar.

use loosetype_contracts::Result;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::NotifyWinEvent;
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, EVENT_OBJECT_LIVEREGIONCHANGED, OBJID_CLIENT, SetWindowTextW,
};
use windows::core::HSTRING;

pub(crate) fn raise(bar: HWND, message: &str) -> Result<()> {
    // SAFETY: the handle belongs to a live window of this thread, and the text is copied.
    unsafe {
        SetWindowTextW(bar, &HSTRING::from(message)).map_err(crate::internal)?;
        NotifyWinEvent(
            EVENT_OBJECT_LIVEREGIONCHANGED,
            bar,
            OBJID_CLIENT.0,
            CHILDID_SELF as i32,
        );
    }
    Ok(())
}
