//! The windows on all screens, to tell a full-screen space from an ordinary one. Their place,
//! layer and transparency need no permission.

use objc2_core_foundation::{
    CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect,
};
use objc2_core_graphics::{
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption,
    kCGWindowAlpha, kCGWindowBounds, kCGWindowLayer,
};

use crate::placement::{Rect, Window};

pub(crate) fn windows() -> Vec<Window> {
    let options =
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    // Zero means no window to start from.
    let Some(list) = CGWindowListCopyWindowInfo(options, 0) else {
        return Vec::new();
    };
    // SAFETY: every entry is a dictionary with strings as keys.
    let list =
        unsafe { CFRetained::cast_unchecked::<CFArray<CFDictionary<CFString, CFType>>>(list) };
    list.to_vec()
        .iter()
        .filter_map(|entry| read(entry))
        .collect()
}

fn read(entry: &CFDictionary<CFString, CFType>) -> Option<Window> {
    // SAFETY: the keys are constants of the system.
    let (layer, alpha, bounds) = unsafe { (kCGWindowLayer, kCGWindowAlpha, kCGWindowBounds) };
    let number = |key: &CFString| entry.get(key)?.downcast_ref::<CFNumber>()?.as_f64();
    let bounds = entry.get(bounds)?;
    let mut frame = CGRect::default();
    // SAFETY: a wrong dictionary gives false, and `frame` is a place for the answer.
    let read = unsafe {
        CGRectMakeWithDictionaryRepresentation(bounds.downcast_ref::<CFDictionary>(), &mut frame)
    };
    read.then_some(Window {
        layer: number(layer)? as i64,
        alpha: number(alpha)?,
        bounds: Rect {
            x: frame.origin.x,
            y: frame.origin.y,
            width: frame.size.width,
            height: frame.size.height,
        },
    })
}
