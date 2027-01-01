//! One element of another app, asked through the Accessibility interface. Every question gets
//! only the time that is left.

use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::time::{Duration, Instant};

use objc2_application_services::{AXError, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{CFNumber, CFRange, CFRetained, CFString, CFType, ConcreteType};

use crate::policy::{Fault, Field, Span};

pub(crate) struct Element {
    element: CFRetained<AXUIElement>,
    end: Instant,
}

impl Element {
    pub fn application(pid: i32, end: Instant) -> Self {
        // SAFETY: any number is allowed; a wrong one gives an element that answers with errors.
        let element = unsafe { AXUIElement::new_application(pid) };
        Self { element, end }
    }

    pub fn focused_element(&self) -> Result<Self, Fault> {
        Ok(Self {
            element: self.attribute("AXFocusedUIElement")?,
            end: self.end,
        })
    }

    /// Limits how long the next question may take. A timeout of zero would mean the system's
    /// default of several seconds, so it is never passed on.
    fn arm(&self) -> Result<(), Fault> {
        let left = self.end.saturating_duration_since(Instant::now());
        if left < Duration::from_millis(1) {
            return Err(Fault::TimedOut);
        }
        // SAFETY: the element is retained by `self` and the timeout is positive.
        check(unsafe { self.element.set_messaging_timeout(left.as_secs_f32()) })
    }

    fn attribute<T: ConcreteType + 'static>(
        &self,
        name: &'static str,
    ) -> Result<CFRetained<T>, Fault> {
        self.arm()?;
        let mut answer: *const CFType = ptr::null();
        // SAFETY: `answer` is a valid place for the one pointer that is written.
        let error = unsafe {
            self.element
                .copy_attribute_value(&CFString::from_static_str(name), NonNull::from(&mut answer))
        };
        take(error, answer)
    }
}

impl Field for Element {
    fn role(&self) -> Result<String, Fault> {
        let role = self.attribute::<CFString>("AXRole")?;
        Ok(role.to_string())
    }

    fn subrole(&self) -> Result<String, Fault> {
        let subrole = self.attribute::<CFString>("AXSubrole")?;
        Ok(subrole.to_string())
    }

    fn selection(&self) -> Result<Span, Fault> {
        let value = self.attribute::<AXValue>("AXSelectedTextRange")?;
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
        match (
            read,
            usize::try_from(range.location),
            usize::try_from(range.length),
        ) {
            (true, Ok(start), Ok(length)) => Ok(Span { start, length }),
            _ => Err(Fault::Failed),
        }
    }

    fn length(&self) -> Result<usize, Fault> {
        let count = self.attribute::<CFNumber>("AXNumberOfCharacters")?;
        count
            .as_i64()
            .and_then(|count| usize::try_from(count).ok())
            .ok_or(Fault::Failed)
    }

    fn text_in(&self, span: Span) -> Result<Vec<u16>, Fault> {
        let mut range = CFRange {
            location: isize::try_from(span.start).map_err(|_| Fault::Failed)?,
            length: isize::try_from(span.length).map_err(|_| Fault::Failed)?,
        };
        // SAFETY: the pointer is to a `CFRange`, as the type says, and is only read during the call.
        let range = unsafe {
            AXValue::new(
                AXValueType::CFRange,
                NonNull::from(&mut range).cast::<c_void>(),
            )
        }
        .ok_or(Fault::Failed)?;
        self.arm()?;
        let mut answer: *const CFType = ptr::null();
        // SAFETY: the parameter is the range this attribute takes, and `answer` is a valid place.
        let error = unsafe {
            self.element.copy_parameterized_attribute_value(
                &CFString::from_static_str("AXStringForRange"),
                &range,
                NonNull::from(&mut answer),
            )
        };
        let text = take::<CFString>(error, answer)?;
        Ok(units(&text))
    }

    fn value(&self, max: usize) -> Result<Vec<u16>, Fault> {
        let value = self.attribute::<CFString>("AXValue")?;
        if usize::try_from(value.length()).map_or(true, |length| length > max) {
            return Err(Fault::Absent);
        }
        Ok(units(&value))
    }
}

/// Takes ownership of what a "copy" function returned and checks its type.
fn take<T: ConcreteType + 'static>(
    error: AXError,
    answer: *const CFType,
) -> Result<CFRetained<T>, Fault> {
    check(error)?;
    let answer = NonNull::new(answer.cast_mut()).ok_or(Fault::Absent)?;
    // SAFETY: a successful "copy" hands us one reference, which `CFRetained` releases once.
    let answer = unsafe { CFRetained::from_raw(answer) };
    answer.downcast::<T>().map_err(|_| Fault::Failed)
}

fn check(error: AXError) -> Result<(), Fault> {
    match error {
        AXError::Success => Ok(()),
        AXError::NoValue
        | AXError::AttributeUnsupported
        | AXError::ParameterizedAttributeUnsupported => Err(Fault::Absent),
        AXError::APIDisabled => Err(Fault::NoAccess),
        // What the system answers when the messaging timeout runs out.
        AXError::CannotComplete => Err(Fault::TimedOut),
        _ => Err(Fault::Failed),
    }
}

fn units(string: &CFString) -> Vec<u16> {
    let length = string.length();
    let mut units = vec![0; usize::try_from(length).unwrap_or(0)];
    if !units.is_empty() {
        let all = CFRange {
            location: 0,
            length,
        };
        // SAFETY: the buffer holds exactly the `length` units of the range.
        unsafe { string.characters(all, units.as_mut_ptr()) };
    }
    units
}
