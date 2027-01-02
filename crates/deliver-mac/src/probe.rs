//! Which app is in front, and whether secure input is on.

use loosetype_contracts::{SameTarget, Target, TargetProbe};
use objc2::rc::autoreleasepool;
use objc2_app_kit::NSWorkspace;

use crate::policy::{self, Front};

// SAFETY: the declaration matches HIToolbox; the function takes nothing and only reads a flag.
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    safe fn IsSecureEventInputEnabled() -> u8;
}

pub(crate) fn secure_input() -> bool {
    IsSecureEventInputEnabled() != 0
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
            });
            policy::target(front, secure_input())
        })
    }

    fn is_same(&self, target: &Target) -> SameTarget {
        autoreleasepool(|_| {
            let app = NSWorkspace::sharedWorkspace().frontmostApplication();
            policy::same(app.map(|app| app.processIdentifier()), target)
        })
    }
}
