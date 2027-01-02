//! The few questions the probe puts to the app in front, through the Accessibility interface
//! (AXUIElement.h). Each gets only the time that is left.

use std::ptr::{self, NonNull};
use std::time::{Duration, Instant};

use objc2_application_services::{AXError, AXUIElement};
use objc2_core_foundation::{CFHash, CFRetained, CFString, CFType, ConcreteType};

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
        let field = self.attribute::<AXUIElement>(&self.element, "AXFocusedUIElement");
        let text = |name| {
            let field = field.as_ref()?;
            let value = self.attribute::<CFString>(field, name)?;
            Some(value.to_string())
        };
        Focus {
            window,
            role: text("AXRole"),
            subrole: text("AXSubrole"),
        }
    }

    fn attribute<T: ConcreteType + 'static>(
        &self,
        element: &AXUIElement,
        name: &'static str,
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
        // SAFETY: `answer` is a valid place for the one pointer that is written.
        let error = unsafe {
            element
                .copy_attribute_value(&CFString::from_static_str(name), NonNull::from(&mut answer))
        };
        if error != AXError::Success {
            return None;
        }
        let answer = NonNull::new(answer.cast_mut())?;
        // SAFETY: a successful "copy" hands us one reference, which `CFRetained` releases once.
        let answer = unsafe { CFRetained::from_raw(answer) };
        answer.downcast::<T>().ok()
    }
}
