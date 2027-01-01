//! The system side: the app in front, the permission, and the translation to the contract.

use std::time::{Duration, Instant};

use loosetype_contracts::{
    AppKind, ContextReader, ContextResult, Known, Private, SkipReason, Target, limits,
};
use objc2::rc::autoreleasepool;
use objc2_app_kit::NSRunningApplication;
use objc2_application_services::AXIsProcessTrusted;
use objc2_foundation::NSString;

use crate::ax::Element;
use crate::deadline::within;
use crate::policy::{self, App, Fault, Outcome, Request, System};

// SAFETY: the declaration matches HIToolbox; the function takes nothing and only reads a flag.
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    safe fn IsSecureEventInputEnabled() -> u8;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MacContextReader;

impl ContextReader for MacContextReader {
    fn read(&self, target: &Target, deadline_ms: u32) -> ContextResult {
        let request = request(target);
        let limit = Duration::from_millis(deadline_ms.min(limits::CONTEXT_DEADLINE_MS).into());
        result(within(limit, move |end| {
            autoreleasepool(|_| policy::read(&Mac { end }, &request))
        }))
    }
}

struct Mac {
    end: Instant,
}

impl System for Mac {
    type Field = Element;

    fn secure_input(&self) -> bool {
        IsSecureEventInputEnabled() != 0
    }

    fn trusted(&self) -> bool {
        // SAFETY: takes nothing and shows no prompt.
        unsafe { AXIsProcessTrusted() }
    }

    /// Asks the target's own app, so text of an app the user switched to is never read.
    fn focused(&self, app_id: &str) -> Result<Element, Fault> {
        let apps = NSRunningApplication::runningApplicationsWithBundleIdentifier(
            &NSString::from_str(app_id),
        );
        let app = apps
            .iter()
            .find(|app| app.isActive())
            .or_else(|| apps.firstObject().filter(|_| apps.count() == 1))
            .ok_or(Fault::Absent)?;
        Element::application(app.processIdentifier(), self.end).focused_element()
    }
}

fn request(target: &Target) -> Request {
    Request {
        app_id: target.app_id.as_ref().map(|id| id.expose().clone()),
        app: match target.kind {
            AppKind::Terminal => App::Terminal,
            AppKind::PasswordManager => App::PasswordManager,
            AppKind::Normal | AppKind::RemoteDesktop => App::Readable,
        },
        password_field: target.password == Known::Yes,
        chars_each_side: limits::CONTEXT_CHARS_EACH_SIDE,
    }
}

fn result(outcome: Outcome) -> ContextResult {
    let reason = match outcome {
        Outcome::Text {
            before,
            selected,
            after,
        } => {
            return ContextResult::Text {
                before: Private::new(before),
                selected: Private::new(selected),
                after: Private::new(after),
            };
        }
        Outcome::Unavailable => return ContextResult::Unavailable,
        Outcome::TimedOut => return ContextResult::TimedOut,
        Outcome::PasswordField => SkipReason::PasswordField,
        Outcome::Terminal => SkipReason::Terminal,
        Outcome::PasswordManager => SkipReason::PasswordManager,
        Outcome::UnknownField => SkipReason::UnknownField,
        Outcome::NoAccess => SkipReason::NoAccess,
    };
    ContextResult::Skipped { reason }
}

#[cfg(test)]
mod tests {
    use loosetype_testkit::{MARKER, assert_unmarked};

    use super::*;

    #[test]
    fn what_is_read_cannot_be_printed() {
        let read = result(Outcome::Text {
            before: MARKER.into(),
            selected: MARKER.into(),
            after: MARKER.into(),
        });
        assert_unmarked(format!("{read:?}").as_bytes());
    }
}
