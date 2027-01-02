//! Which app and window are in front, and whether secure input is on.

use loosetype_contracts::{SameTarget, Target, TargetProbe};
use objc2::rc::autoreleasepool;
use objc2_app_kit::NSWorkspace;
use objc2_application_services::AXIsProcessTrusted;

use crate::ax::App;
use crate::policy::{self, Focus, Front};
use crate::windows;

// SAFETY: the declaration matches HIToolbox (CarbonEventsCore.h); the function takes nothing and
// only reads a flag.
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    safe fn IsSecureEventInputEnabled() -> u8;
}

pub(crate) fn secure_input() -> bool {
    IsSecureEventInputEnabled() != 0
}

/// `None` without full access.
fn asked(pid: i32) -> Option<App> {
    // SAFETY: takes nothing and shows no prompt.
    if unsafe { AXIsProcessTrusted() } {
        App::new(pid)
    } else {
        None
    }
}

/// The app in front, to be asked about its field. `None` without full access.
pub(crate) fn app_in_front() -> Option<App> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    asked(app.processIdentifier())
}

/// AppKit learns of a change of the app in front only while the main run loop runs.
#[derive(Clone, Copy, Debug, Default)]
pub struct MacProbe;

impl TargetProbe for MacProbe {
    fn snapshot(&self) -> Target {
        autoreleasepool(|_| {
            let app = NSWorkspace::sharedWorkspace().frontmostApplication();
            let front = app.map(|app| Front {
                pid: app.processIdentifier(),
                bundle_id: app.bundleIdentifier().map(|id| id.to_string()),
                name: app.localizedName().map(|name| name.to_string()),
                windows: windows::in_front(app.processIdentifier()),
            });
            let focus = front
                .as_ref()
                .and_then(|front| asked(front.pid))
                .map_or_else(Focus::default, |app| app.focus());
            policy::target(front, focus, secure_input())
        })
    }

    fn is_same(&self, target: &Target) -> SameTarget {
        autoreleasepool(|_| {
            let app = NSWorkspace::sharedWorkspace().frontmostApplication();
            let now = app.and_then(|app| {
                let pid = app.processIdentifier();
                let named = asked(pid).and_then(|app| app.window());
                policy::window(pid, named, windows::in_front(pid))
            });
            policy::same(now, target)
        })
    }
}
