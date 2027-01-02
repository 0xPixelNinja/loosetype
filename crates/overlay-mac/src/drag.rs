//! The pointer while the bar is picked up, and the movement after it is let go.

use std::time::Duration;

use objc2_app_kit::{NSEvent, NSWorkspace};
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID};

/// How often the bar follows the pointer.
pub(crate) const STEP: Duration = Duration::from_millis(8);
const MOVEMENT: Duration = Duration::from_millis(160);
/// `kVK_Escape`.
const ESCAPE: u16 = 53;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pointer {
    Held,
    Released,
    /// Escape put the bar back.
    Lost,
}

/// In points on all screens, with `y` growing upwards.
pub(crate) fn position() -> (f64, f64) {
    let at = NSEvent::mouseLocation();
    (at.x, at.y)
}

pub(crate) fn pointer() -> Pointer {
    if CGEventSource::key_state(CGEventSourceStateID::CombinedSessionState, ESCAPE) {
        Pointer::Lost
    // The first bit is the main button, whichever side the user put it on.
    } else if NSEvent::pressedMouseButtons() & 1 != 0 {
        Pointer::Held
    } else {
        Pointer::Released
    }
}

/// How far along each step of a movement is, ending at 1. Only the end where the user asked for
/// less motion.
pub(crate) fn movement() -> impl Iterator<Item = f64> {
    let steps = if NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() {
        1
    } else {
        (MOVEMENT.as_millis() / STEP.as_millis()) as u32
    };
    // Fast at first, and slow into the place.
    (1..=steps).map(move |step| 1.0 - (1.0 - f64::from(step) / f64::from(steps)).powi(3))
}
