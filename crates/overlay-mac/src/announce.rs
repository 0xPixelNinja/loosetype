//! Messages for the screen reader. Main thread only.

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSAccessibilityAnnouncementKey, NSAccessibilityAnnouncementRequestedNotification,
    NSAccessibilityPostNotificationWithUserInfo, NSAccessibilityPriorityKey,
    NSAccessibilityPriorityLevel, NSApplication,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString};

pub(crate) fn post(message: &str, mtm: MainThreadMarker) {
    let app = NSApplication::sharedApplication(mtm);
    let details = details(message);
    // SAFETY: the application is an accessibility element, and `details` holds the types that
    // the announcement notification documents.
    unsafe {
        NSAccessibilityPostNotificationWithUserInfo(
            &app,
            NSAccessibilityAnnouncementRequestedNotification,
            Some(&details),
        );
    }
}

fn details(message: &str) -> Retained<NSDictionary<NSString, AnyObject>> {
    let text = NSString::from_str(message);
    // High, or the reader drops it while it is busy with the app in front.
    let priority = NSNumber::new_isize(NSAccessibilityPriorityLevel::High.0);
    let values: [&AnyObject; 2] = [&text, &priority];
    // SAFETY: AppKit sets these constants before any code of ours runs.
    let keys = unsafe { [NSAccessibilityAnnouncementKey, NSAccessibilityPriorityKey] };
    NSDictionary::from_slices(&keys, &values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carries_the_message_with_high_priority() {
        let details = details("Écoute 聞く");
        // SAFETY: AppKit sets these constants before any code of ours runs.
        let (text, priority) = unsafe {
            (
                details.objectForKey(NSAccessibilityAnnouncementKey),
                details.objectForKey(NSAccessibilityPriorityKey),
            )
        };
        let text = text.and_then(|value| value.downcast::<NSString>().ok());
        let priority = priority.and_then(|value| value.downcast::<NSNumber>().ok());
        assert_eq!(text.map(|t| t.to_string()).as_deref(), Some("Écoute 聞く"));
        assert_eq!(priority.map(|p| p.as_isize()), Some(90));
    }
}
