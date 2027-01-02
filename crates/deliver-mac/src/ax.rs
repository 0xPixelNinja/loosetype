//! The few questions the probe puts to the app in front, through the Accessibility interface
//! (AXUIElement.h). Each gets only the time that is left.

use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::time::{Duration, Instant};

use objc2_application_services::{AXError, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{CFHash, CFRange, CFRetained, CFString, CFType, ConcreteType};

use crate::policy::Focus;

/// Leaves room within the 50 ms that a snapshot may take.
const WAIT: Duration = Duration::from_millis(35);

/// Our own process must not be asked: such a question is answered on the asking thread, where
/// AppKit may not be used.
pub(crate) struct App {
    element: CFRetained<AXUIElement>,
    end: Instant,
}

impl App {
    pub fn new(pid: i32) -> Option<Self> {
        if u32::try_from(pid).is_ok_and(|pid| pid == std::process::id()) {
            return None;
        }
        // SAFETY: any number is allowed; a wrong one gives an element that answers with errors.
        let element = unsafe { AXUIElement::new_application(pid) };
        Some(Self {
            element,
            end: Instant::now() + WAIT,
        })
    }

    pub fn window(&self) -> Option<u64> {
        let window = self.attribute::<AXUIElement>(&self.element, "AXFocusedWindow")?;
        let window: &CFType = &window;
        u64::try_from(CFHash(Some(window))).ok()
    }

    pub fn focus(&self) -> Focus {
        let window = self.window();
        let field = self.field();
        let text = |name| {
            let field = field.as_ref()?;
            let value = self.attribute::<CFString>(field, name)?;
            Some(value.to_string())
        };
        Focus {
            window,
            field: field.as_ref().and_then(|field| {
                let field: &CFType = field;
                u64::try_from(CFHash(Some(field))).ok()
            }),
            role: text("AXRole"),
            subrole: text("AXSubrole"),
        }
    }

    /// Where the cursor or the selection of the focused field begins. `None` also when the field
    /// does not show its text, so that typing there could not be checked.
    pub fn caret(&self) -> Option<usize> {
        let field = self.field()?;
        let caret = self.selection(&field)?;
        self.text(&field, caret, 0)?;
        Some(caret)
    }

    /// The text between `start` and the cursor, unless that is more than `most` UTF-16 units.
    pub fn text_since(&self, start: usize, most: usize) -> Option<String> {
        let field = self.field()?;
        let length = self.selection(&field)?.checked_sub(start)?;
        if length > most {
            return None;
        }
        self.text(&field, start, length)
    }

    fn field(&self) -> Option<CFRetained<AXUIElement>> {
        self.attribute(&self.element, "AXFocusedUIElement")
    }

    fn selection(&self, field: &AXUIElement) -> Option<usize> {
        let value = self.attribute::<AXValue>(field, "AXSelectedTextRange")?;
        let mut range = CFRange {
            location: 0,
            length: 0,
        };
        // SAFETY: `range` is the structure that the requested type writes.
        let read = unsafe {
            value.value(
                AXValueType::CFRange,
                NonNull::from(&mut range).cast::<c_void>(),
            )
        };
        read.then(|| usize::try_from(range.location).ok())?
    }

    fn text(&self, field: &AXUIElement, start: usize, length: usize) -> Option<String> {
        let mut range = CFRange {
            location: isize::try_from(start).ok()?,
            length: isize::try_from(length).ok()?,
        };
        // SAFETY: the pointer is to a `CFRange`, as the type says, and is only read during the call.
        let range = unsafe {
            AXValue::new(
                AXValueType::CFRange,
                NonNull::from(&mut range).cast::<c_void>(),
            )
        }?;
        self.ask::<CFString>(field, |answer| {
            // SAFETY: the parameter is the range this attribute takes, and `answer` is a valid
            // place for the one pointer that is written.
            unsafe {
                field.copy_parameterized_attribute_value(
                    &CFString::from_static_str("AXStringForRange"),
                    &range,
                    answer,
                )
            }
        })
        .map(|text| text.to_string())
    }

    fn attribute<T: ConcreteType + 'static>(
        &self,
        element: &AXUIElement,
        name: &'static str,
    ) -> Option<CFRetained<T>> {
        self.ask(element, |answer| {
            // SAFETY: `answer` is a valid place for the one pointer that is written.
            unsafe { element.copy_attribute_value(&CFString::from_static_str(name), answer) }
        })
    }

    /// `question` is one of the "copy" functions.
    fn ask<T: ConcreteType + 'static>(
        &self,
        element: &AXUIElement,
        question: impl FnOnce(NonNull<*const CFType>) -> AXError,
    ) -> Option<CFRetained<T>> {
        let left = self.end.saturating_duration_since(Instant::now());
        // A timeout of zero would mean the system's default of several seconds.
        if left < Duration::from_millis(1) {
            return None;
        }
        // SAFETY: the element is retained by the caller and the timeout is positive.
        if unsafe { element.set_messaging_timeout(left.as_secs_f32()) } != AXError::Success {
            return None;
        }
        let mut answer: *const CFType = ptr::null();
        if question(NonNull::from(&mut answer)) != AXError::Success {
            return None;
        }
        let answer = NonNull::new(answer.cast_mut())?;
        // SAFETY: a successful "copy" hands us one reference, which `CFRetained` releases once.
        let answer = unsafe { CFRetained::from_raw(answer) };
        answer.downcast::<T>().ok()
    }
}
