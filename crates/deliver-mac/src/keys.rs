//! Keys sent to the app in front, and the keyboard layout they are looked up in.

use std::ffi::c_void;
use std::ptr::NonNull;

use objc2_core_foundation::{CFData, CFRetained, CFString, CFType};
use objc2_core_graphics::{
    CGEvent, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
};

use crate::layout::{self, Layout};
use crate::text::Stroke;

/// `kVK_Return` in HIToolbox's Events.h.
const RETURN: u16 = 36;

// SAFETY: the declarations match HIToolbox's TextInputSources.h and Events.h, and CarbonCore's
// UnicodeUtilities.h.
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: &'static CFString;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *mut CFType;
    fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> *mut CFType;
    fn TISGetInputSourceProperty(source: &CFType, key: &CFString) -> *const c_void;
    safe fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const u8,
        key: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead_keys: *mut u32,
        room: usize,
        length: *mut usize,
        units: *mut u16,
    ) -> i32;
}

/// The layout data of one input source.
struct System(CFRetained<CFData>);

impl System {
    /// # Safety
    ///
    /// `source` must be what a "copy" function for a keyboard layout returned.
    unsafe fn from_source(source: *mut CFType) -> Option<Self> {
        // SAFETY: a "copy" hands us one reference, which `CFRetained` releases once.
        let source = unsafe { CFRetained::from_raw(NonNull::new(source)?) };
        // SAFETY: the source is alive, and the key is a constant of the framework.
        let data = unsafe { TISGetInputSourceProperty(&source, kTISPropertyUnicodeKeyLayoutData) };
        let data = NonNull::new(data.cast_mut().cast::<CFData>())?;
        // SAFETY: this property is a `CFData` owned by the source; we take our own reference.
        Some(Self(unsafe { CFRetained::retain(data) }))
    }
}

impl Layout for System {
    fn with_command(&self, key: u16) -> Option<char> {
        // `cmdKey >> 8` of Events.h, as UCKeyTranslate takes modifiers.
        const COMMAND: u32 = 1;
        const KEY_DOWN: u16 = 0;
        const NO_DEAD_KEYS: u32 = 1;
        let mut dead = 0;
        let mut length = 0;
        let mut units = [0_u16; 4];
        // SAFETY: the data is a `UCKeyboardLayout`, and every pointer is to room of the size given.
        let status = unsafe {
            UCKeyTranslate(
                self.0.byte_ptr(),
                key,
                KEY_DOWN,
                COMMAND,
                u32::from(LMGetKbdType()),
                NO_DEAD_KEYS,
                &mut dead,
                units.len(),
                &mut length,
                units.as_mut_ptr(),
            )
        };
        let typed = units.get(..length).filter(|_| status == 0)?;
        char::decode_utf16(typed.iter().copied()).next()?.ok()
    }
}

/// The key that pastes. Only on the main thread: the input source functions require it.
pub(crate) fn paste_key() -> u16 {
    // SAFETY: both are "copy" functions for a keyboard layout.
    let (current, ascii) = unsafe {
        (
            System::from_source(TISCopyCurrentKeyboardLayoutInputSource()),
            System::from_source(TISCopyCurrentASCIICapableKeyboardLayoutInputSource()),
        )
    };
    layout::paste_key(current.as_ref(), ascii.as_ref())
}

/// The state of the hardware (`CGEventSourceStateID` in CGEventTypes.h): the session's state also
/// holds the flags of the events that we post.
pub(crate) fn modifiers_down() -> bool {
    CGEventSource::flags_state(CGEventSourceStateID::HIDSystemState).intersects(
        CGEventFlags::MaskCommand
            | CGEventFlags::MaskShift
            | CGEventFlags::MaskAlternate
            | CGEventFlags::MaskControl,
    )
}

/// A key pressed and released with exactly these modifiers, whatever the keyboard holds. Posted at
/// the session tap: events at the HID tap are reported to be dropped with access to chosen apps.
fn tap(key: u16, flags: CGEventFlags, units: &[u16]) -> bool {
    let event = |down| {
        let event = CGEvent::new_keyboard_event(None, key, down)?;
        CGEvent::set_flags(Some(&event), flags);
        if !units.is_empty() {
            // SAFETY: the pointer and length are those of the slice, which the call copies.
            unsafe {
                CGEvent::keyboard_set_unicode_string(
                    Some(&event),
                    units.len() as _,
                    units.as_ptr(),
                );
            }
        }
        Some(event)
    };
    // Both are made first, so that a key is never left down.
    let (Some(down), Some(up)) = (event(true), event(false)) else {
        return false;
    };
    for event in [down, up] {
        CGEvent::post(CGEventTapLocation::SessionEventTap, Some(&event));
    }
    true
}

pub(crate) fn paste(key: u16) -> bool {
    tap(key, CGEventFlags::MaskCommand, &[])
}

pub(crate) fn enter() -> bool {
    tap(RETURN, CGEventFlags::empty(), &[])
}

/// A line break is Shift+Return, which starts a line without sending a message in chat apps.
pub(crate) fn type_stroke(stroke: &Stroke) -> bool {
    match stroke {
        Stroke::Units(units) => tap(0, CGEventFlags::empty(), units),
        Stroke::LineBreak => tap(RETURN, CGEventFlags::MaskShift, &[]),
    }
}
