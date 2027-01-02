//! The calls into UI Automation. Only ever used from a pool thread, never from a window thread.
//! Nothing here asks for a name, a value or an address, and nothing moves focus or selection.

use std::sync::Once;
use std::thread;
use std::time::Instant;

use loosetype_contracts::{ContextResult, Private, SkipReason, limits};
use windows::Win32::Foundation::{E_ACCESSDENIED, ERROR_TIMEOUT};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Variant::{VariantClear, VariantToBooleanWithDefault};
use windows::Win32::UI::Accessibility::*;
use windows::core::Interface;

use crate::text;

/// How long one call may wait for the other app.
const CALL_MS: u32 = 100;
/// Read past the limit, so a cut can see which characters belong together.
const SPARE: usize = 16;

/// Why there is no text to give.
enum Stop {
    Skip(SkipReason),
    NoText,
    Late,
}

impl From<windows::core::Error> for Stop {
    fn from(error: windows::core::Error) -> Self {
        // A hung app makes some calls end with the system's own time-out instead.
        if error.code().0 as u32 == UIA_E_TIMEOUT || error.code() == ERROR_TIMEOUT.to_hresult() {
            Self::Late
        } else if error.code() == E_ACCESSDENIED {
            Self::Skip(SkipReason::NoAccess)
        } else {
            Self::NoText
        }
    }
}

struct Com;

impl Com {
    fn join() -> windows::core::Result<Self> {
        // SAFETY: paired with CoUninitialize on the same thread when this is dropped.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        Ok(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: this thread joined in `join`, and the value never leaves it.
        unsafe { CoUninitialize() }
    }
}

/// Makes the process's first UI Automation call, once, and returns when it is over. Threads that
/// make their first calls at the same moment get `E_FAIL`, so the app calls this before it starts
/// anything that uses UI Automation.
pub fn start_ui_automation() {
    static FIRST: Once = Once::new();
    FIRST.call_once(|| {
        // On a thread of its own, as the caller's may belong to another COM apartment.
        let first = thread::Builder::new().spawn(|| {
            if let Ok(uia) = Uia::open() {
                // SAFETY: a call on a live object. The desktop's own element waits for no app.
                let _ = unsafe { uia.automation.GetRootElement() };
            }
        });
        if !first.is_ok_and(|first| first.join().is_ok()) {
            tracing::warn!("UI Automation was not started ahead");
        }
    });
}

pub(crate) struct Uia {
    // Dropped before `_com`, as fields go in this order.
    automation: IUIAutomation,
    _com: Com,
}

impl Uia {
    pub(crate) fn new() -> windows::core::Result<Self> {
        start_ui_automation();
        Self::open()
    }

    fn open() -> windows::core::Result<Self> {
        let com = Com::join()?;
        // SAFETY: COM is up on this thread and the class is the system's own.
        let automation: IUIAutomation =
            unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }?;
        let limits: IUIAutomation2 = automation.cast()?;
        // SAFETY: plain setters on a live object.
        unsafe {
            limits.SetConnectionTimeout(CALL_MS)?;
            limits.SetTransactionTimeout(CALL_MS)?;
        }
        Ok(Self {
            automation,
            _com: com,
        })
    }

    pub(crate) fn read_focused(&self, until: Instant) -> ContextResult {
        // SAFETY: a call on a live object that returns a new reference.
        self.read(unsafe { self.automation.GetFocusedElement() }, until)
    }

    #[cfg(test)]
    pub(crate) fn read_window(
        &self,
        window: windows::Win32::Foundation::HWND,
        until: Instant,
    ) -> ContextResult {
        // SAFETY: a call on a live object; a dead handle comes back as an error.
        self.read(unsafe { self.automation.ElementFromHandle(window) }, until)
    }

    fn read(
        &self,
        element: windows::core::Result<IUIAutomationElement>,
        until: Instant,
    ) -> ContextResult {
        element
            .map_err(Stop::from)
            .and_then(|element| read_element(&element, until))
            .unwrap_or_else(|stop| match stop {
                Stop::Skip(reason) => ContextResult::Skipped { reason },
                Stop::NoText => ContextResult::Unavailable,
                Stop::Late => ContextResult::TimedOut,
            })
    }
}

fn in_time(until: Instant) -> Result<(), Stop> {
    (Instant::now() < until).then_some(()).ok_or(Stop::Late)
}

fn read_element(element: &IUIAutomationElement, until: Instant) -> Result<ContextResult, Stop> {
    in_time(until)?;
    check_field(element)?;
    in_time(until)?;
    // SAFETY: a call on a live element; a missing pattern comes back as an error.
    let pattern: IUIAutomationTextPattern =
        unsafe { element.GetCurrentPatternAs(UIA_TextPatternId) }?;
    let cursor = cursor(element, &pattern)?;
    in_time(until)?;
    if is_read_only(&cursor)? {
        return Err(Stop::NoText);
    }
    sides(&pattern, &cursor, until)
}

/// Nothing of the field is read until it has said that it is not a password field.
fn check_field(element: &IUIAutomationElement) -> Result<(), Stop> {
    let unknown = |error: windows::core::Error| match Stop::from(error) {
        Stop::NoText => Stop::Skip(SkipReason::UnknownField),
        other => other,
    };
    // SAFETY: property reads on a live element.
    unsafe {
        if element.CurrentIsPassword().map_err(unknown)?.as_bool() {
            return Err(Stop::Skip(SkipReason::PasswordField));
        }
        // The address bars of Chromium and Firefox hold addresses, which are never read.
        if element.CurrentClassName().map_err(unknown)? == "OmniboxViewViews"
            || element.CurrentAutomationId().map_err(unknown)? == "urlbar-input"
        {
            return Err(Stop::NoText);
        }
    }
    Ok(())
}

/// The selection, or where the caret stands when the app reports no selection.
fn cursor(
    element: &IUIAutomationElement,
    pattern: &IUIAutomationTextPattern,
) -> Result<IUIAutomationTextRange, Stop> {
    // SAFETY: calls on a live pattern and the array it returns.
    unsafe {
        if let Ok(ranges) = pattern.GetSelection()
            && ranges.Length()? > 0
        {
            return Ok(ranges.GetElement(0)?);
        }
    }
    // SAFETY: as above, for the newer pattern, which not every app has.
    unsafe {
        let caret: IUIAutomationTextPattern2 = element.GetCurrentPatternAs(UIA_TextPattern2Id)?;
        let mut active = windows::core::BOOL::default();
        Ok(caret.GetCaretRange(&mut active)?)
    }
}

fn is_read_only(range: &IUIAutomationTextRange) -> Result<bool, Stop> {
    // SAFETY: the variant is ours and is cleared once. A mixed answer is not a plain "yes".
    unsafe {
        let mut value = range.GetAttributeValue(UIA_IsReadOnlyAttributeId)?;
        let read_only = VariantToBooleanWithDefault(&value, false).as_bool();
        VariantClear(&mut value)?;
        Ok(read_only)
    }
}

fn sides(
    pattern: &IUIAutomationTextPattern,
    cursor: &IUIAutomationTextRange,
    until: Instant,
) -> Result<ContextResult, Stop> {
    use TextPatternRangeEndpoint_End as END;
    use TextPatternRangeEndpoint_Start as START;

    let limit = limits::CONTEXT_CHARS_EACH_SIDE;
    let reach = (limit + SPARE) as i32;
    // Enough for the reach even if every character takes several UTF-16 units.
    let cap = reach * 8;
    // SAFETY: calls on live ranges. Only clones are moved, so the selection stays as it is.
    unsafe {
        let field = pattern.DocumentRange()?;

        let before = cursor.Clone()?;
        before.MoveEndpointByRange(END, cursor, START)?;
        before.MoveEndpointByUnit(START, TextUnit_Character, -reach)?;
        // In a web page a move can run out of the field into the page around it.
        if before.CompareEndpoints(START, &field, START)? < 0 {
            before.MoveEndpointByRange(START, &field, START)?;
        }
        in_time(until)?;
        let before = before.GetText(cap)?;

        let after = cursor.Clone()?;
        after.MoveEndpointByRange(START, cursor, END)?;
        after.MoveEndpointByUnit(END, TextUnit_Character, reach)?;
        if after.CompareEndpoints(END, &field, END)? > 0 {
            after.MoveEndpointByRange(END, &field, END)?;
        }
        in_time(until)?;
        let after = after.GetText(cap)?;

        in_time(until)?;
        let selected = cursor.GetText(cap)?;

        Ok(ContextResult::Text {
            before: Private::new(text::last(&before, limit)),
            selected: Private::new(text::first(&selected, limit)),
            after: Private::new(text::first(&after, limit)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_kinds_of_time_out_count_as_late() {
        for code in [
            windows::core::HRESULT(UIA_E_TIMEOUT as i32),
            ERROR_TIMEOUT.to_hresult(),
        ] {
            let stop = Stop::from(windows::core::Error::from_hresult(code));
            assert!(matches!(stop, Stop::Late));
        }
    }
}
