//! The Dock that hides itself. Its place is asked through the Accessibility interface, which
//! needs full access, and only while the pointer has brought it out.

use std::ffi::c_void;
use std::ptr::{self, NonNull};

use block2::RcBlock;
use objc2_app_kit::{NSEvent, NSEventMask, NSRunningApplication};
use objc2_application_services::{AXError, AXIsProcessTrusted, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{CFArray, CFRetained, CFString, CFType, CGPoint, CGSize, ConcreteType};
use objc2_foundation::NSString;

use crate::placement::Rect;

/// A question the Dock does not answer must not hold the watch up for long.
const ANSWER_WITHIN: f32 = 0.1;

/// Calls `moved` for each movement of the pointer over other programs, for as long as the app
/// runs. Watching the mouse needs no permission. Call it once, on the main thread.
pub(crate) fn on_pointer_moved(moved: impl Fn() + 'static) {
    let handler = RcBlock::new(move |_event: NonNull<NSEvent>| moved());
    let mask = NSEventMask::MouseMoved | NSEventMask::LeftMouseDragged;
    match NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &handler) {
        // Dropping the monitor would not stop it, and it is never stopped.
        Some(monitor) => std::mem::forget(monitor),
        None => tracing::warn!("the pointer is not watched"),
    }
}

/// The row of icons. It answers with its frame, from the top left of the first screen.
pub(crate) struct Dock(CFRetained<AXUIElement>);

impl Dock {
    /// `None` without full access.
    pub fn find() -> Option<Self> {
        // SAFETY: takes nothing and returns a flag.
        if !unsafe { AXIsProcessTrusted() } {
            return None;
        }
        let name = NSString::from_str("com.apple.dock");
        let dock = NSRunningApplication::runningApplicationsWithBundleIdentifier(&name);
        let pid = dock.firstObject()?.processIdentifier();
        // SAFETY: any number is allowed; a wrong one gives an element that answers with errors.
        let app = unsafe { AXUIElement::new_application(pid) };
        // SAFETY: the element is retained and the timeout is positive.
        unsafe { app.set_messaging_timeout(ANSWER_WITHIN) };
        let children = attribute::<CFArray>(&app, "AXChildren")?;
        // SAFETY: the children of an element are elements.
        let children = unsafe { CFRetained::cast_unchecked::<CFArray<AXUIElement>>(children) };
        let list = children.to_vec().into_iter().find(|child| {
            attribute::<CFString>(child, "AXRole").is_some_and(|role| role.to_string() == "AXList")
        })?;
        // SAFETY: as above.
        unsafe { list.set_messaging_timeout(ANSWER_WITHIN) };
        Some(Self(list))
    }

    pub fn frame(&self) -> Option<Rect> {
        let mut at = CGPoint::default();
        let mut size = CGSize::default();
        let position = attribute::<AXValue>(&self.0, "AXPosition")?;
        let extent = attribute::<AXValue>(&self.0, "AXSize")?;
        // SAFETY: each pointer is to the structure that the type says.
        let read = unsafe {
            position.value(
                AXValueType::CGPoint,
                NonNull::from(&mut at).cast::<c_void>(),
            ) && extent.value(
                AXValueType::CGSize,
                NonNull::from(&mut size).cast::<c_void>(),
            )
        };
        read.then_some(Rect {
            x: at.x,
            y: at.y,
            width: size.width,
            height: size.height,
        })
    }
}

fn attribute<T: ConcreteType + 'static>(
    element: &AXUIElement,
    name: &'static str,
) -> Option<CFRetained<T>> {
    let mut answer: *const CFType = ptr::null();
    // SAFETY: `answer` is a valid place for the one pointer that is written.
    let error = unsafe {
        element.copy_attribute_value(&CFString::from_static_str(name), NonNull::from(&mut answer))
    };
    if error != AXError::Success {
        return None;
    }
    // SAFETY: a successful "copy" hands us one reference, which `CFRetained` releases once.
    let answer = unsafe { CFRetained::from_raw(NonNull::new(answer.cast_mut())?) };
    answer.downcast::<T>().ok()
}
