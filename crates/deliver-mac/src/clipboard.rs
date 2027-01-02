//! Writing to a pasteboard.

use objc2_app_kit::{NSPasteboard, NSPasteboardContentsOptions, NSPasteboardTypeString};
use objc2_foundation::{NSString, ns_string};

/// Replaces the content with `text`, which stays until the user copies something else.
///
/// It is marked as concealed, so that clipboard history does not keep dictated text, and it is
/// not offered to the user's other devices. It is not marked as transient: that says the content
/// is about to be taken away again, and this one waits to be pasted.
pub(crate) fn copy(pasteboard: &NSPasteboard, text: &str) -> bool {
    pasteboard.prepareForNewContentsWithOptions(NSPasteboardContentsOptions::CurrentHostOnly);
    // SAFETY: a constant of AppKit that never changes.
    let plain = unsafe { NSPasteboardTypeString };
    // The mark goes first, so that the text is never there without it.
    pasteboard.setString_forType(ns_string!(""), ns_string!("org.nspasteboard.ConcealedType"))
        && pasteboard.setString_forType(&NSString::from_str(text), plain)
}

#[cfg(test)]
mod tests {
    use objc2::msg_send;
    use objc2::rc::autoreleasepool;

    use super::*;

    #[test]
    fn the_text_replaces_what_was_there_and_is_concealed() {
        autoreleasepool(|_| {
            // Never the general one: that is the user's.
            let pasteboard = NSPasteboard::pasteboardWithUniqueName();
            assert!(copy(&pasteboard, "first"));
            assert!(copy(&pasteboard, "zweite 🙂\nline"));
            // SAFETY: a constant of AppKit that never changes.
            let plain = unsafe { NSPasteboardTypeString };
            let text = pasteboard.stringForType(plain).map(|text| text.to_string());
            assert_eq!(text.as_deref(), Some("zweite 🙂\nline"));
            let types = pasteboard.types().expect("types");
            let has = |name: &str| types.iter().any(|kind| kind.to_string() == name);
            assert!(has("org.nspasteboard.ConcealedType"));
            assert!(!has("org.nspasteboard.TransientType"));
            // SAFETY: takes and returns nothing; the pasteboard is not used again.
            let () = unsafe { msg_send![&pasteboard, releaseGlobally] };
        });
    }
}
