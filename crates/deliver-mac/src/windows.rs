//! The windows of an app in front, as the window server lists them. That needs no permission (only
//! titles and the sharing state do) and no answer from the app itself.

use objc2_core_foundation::{CFDictionary, CFNumber, CFString, CFType};
use objc2_core_graphics::{
    CGWindowListCopyWindowInfo, CGWindowListOption, kCGNullWindowID, kCGWindowLayer,
    kCGWindowNumber, kCGWindowOwnerPID,
};

use crate::policy;

fn number(window: &CFDictionary<CFString, CFType>, key: &CFString) -> Option<i64> {
    window.get(key)?.downcast::<CFNumber>().ok()?.as_i64()
}

/// What tells the front windows of this process from its others.
pub(crate) fn in_front(pid: i32) -> Option<u32> {
    // Front to back, as `OptionOnScreenOnly` promises.
    let windows = CGWindowListCopyWindowInfo(
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements,
        kCGNullWindowID,
    )?;
    // SAFETY: the function is documented to return an array of dictionaries, whose keys are strings.
    let windows = unsafe { windows.cast_unchecked::<CFDictionary<CFString, CFType>>() };
    // SAFETY: constants of the framework that never change.
    let (owner, level, id) = unsafe { (kCGWindowOwnerPID, kCGWindowLayer, kCGWindowNumber) };
    let own = windows
        .iter()
        .filter(|window| number(window, owner) == Some(pid.into()))
        .filter_map(|window| {
            let id = u32::try_from(number(&window, id)?).ok()?;
            Some((number(&window, level)?, id))
        });
    policy::in_front(own)
}
