//! The calls into macOS.

use std::sync::Arc;

use block2::RcBlock;
use loosetype_contracts::{Capability, ErrorCode, Grant, Permissions, Private, Result};
use objc2::runtime::Bool;
use objc2_app_kit::NSWorkspace;
use objc2_application_services::{
    AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt,
};
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use objc2_core_foundation::{CFBoolean, CFDictionary, kCFBooleanTrue};
use objc2_core_graphics::{CGPreflightPostEventAccess, CGRequestPostEventAccess};
use objc2_foundation::{NSString, NSURL};

use crate::policy::{self, Microphone};

/// Checking never makes macOS ask the user anything.
#[derive(Clone)]
pub struct MacPermissions {
    answered: Arc<dyn Fn() + Send + Sync>,
}

impl MacPermissions {
    /// `answered` runs once the user has answered a question, on a thread of the system's.
    pub fn new(answered: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            answered: Arc::new(answered),
        }
    }
}

impl Permissions for MacPermissions {
    fn check(&self, capability: Capability, _app: Option<&Private<String>>) -> Grant {
        match capability {
            Capability::Microphone => microphone().grant(),
            // The system's shortcut service needs no permission.
            Capability::GlobalShortcut => Grant::Granted,
            Capability::ModifierShortcut => Grant::Unknown,
            // CGEvent.h: asks whether events may be posted, without a prompt.
            Capability::SendPaste => access(CGPreflightPostEventAccess()),
            // SAFETY: takes nothing and shows no prompt.
            Capability::ReadContext => access(unsafe { AXIsProcessTrusted() }),
        }
    }

    fn request(&self, capability: Capability) -> Result<()> {
        match capability {
            Capability::Microphone if microphone().can_ask() => {
                ask_for_microphone(self.answered.clone())?;
            }
            // Asking is what puts the app on the list in System Settings. Neither call asks a
            // user who has already allowed it.
            Capability::SendPaste => {
                CGRequestPostEventAccess();
            }
            Capability::ReadContext => ask_for_reading(),
            _ => {}
        }
        Ok(())
    }

    fn open_settings(&self, capability: Capability) -> Result<()> {
        let address = policy::settings_address(capability).ok_or(ErrorCode::NotFound)?;
        // Without this the page opened for the user may not have the app on it.
        if capability != Capability::Microphone {
            self.request(capability)?;
        }
        let url = NSURL::URLWithString(&NSString::from_str(address)).ok_or(ErrorCode::Internal)?;
        if NSWorkspace::sharedWorkspace().openURL(&url) {
            Ok(())
        } else {
            Err(ErrorCode::Internal.into())
        }
    }
}

fn microphone() -> Microphone {
    // SAFETY: a constant of the framework.
    let Some(audio) = (unsafe { AVMediaTypeAudio }) else {
        return Microphone::Unrecognised;
    };
    // SAFETY: audio is one of the two media types this accepts. It shows no prompt.
    match unsafe { AVCaptureDevice::authorizationStatusForMediaType(audio) } {
        AVAuthorizationStatus::NotDetermined => Microphone::NotAsked,
        AVAuthorizationStatus::Restricted => Microphone::Restricted,
        AVAuthorizationStatus::Denied => Microphone::Denied,
        AVAuthorizationStatus::Authorized => Microphone::Authorized,
        _ => Microphone::Unrecognised,
    }
}

/// Does not wait for the answer: `answered` says when a check will tell it.
fn ask_for_microphone(answered: Arc<dyn Fn() + Send + Sync>) -> Result<()> {
    // SAFETY: a constant of the framework.
    let audio = unsafe { AVMediaTypeAudio }.ok_or(ErrorCode::Internal)?;
    let answered = RcBlock::new(move |_is_granted: Bool| answered());
    // SAFETY: audio is a media type this accepts, and the system keeps its own copy of the block.
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &answered) };
    Ok(())
}

/// AXUIElement.h: with this option an app that is not trusted is listed and the user is told.
fn ask_for_reading() {
    // SAFETY: constants of the system that never change.
    let (key, yes) = unsafe { (kAXTrustedCheckOptionPrompt, kCFBooleanTrue) };
    let Some(yes) = yes else { return };
    let options = CFDictionary::<_, CFBoolean>::from_slices(&[key], &[yes]);
    // SAFETY: the dictionary holds the one key and value type that the function documents.
    unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) };
}

/// These run on the automatic Mac check, so none of them may make a question appear or open a
/// window.
/// A "no" is `Denied` from macOS 27.3 on too, although what the checks answer for access to
/// chosen apps only is not known. The screens and the session treat `Denied` and `Unknown` alike
/// (text is copied and access is offered), so there is nothing to gain from a case of its own.
fn access(allowed: bool) -> Grant {
    if allowed {
        Grant::Granted
    } else {
        Grant::Denied
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn permissions() -> MacPermissions {
        MacPermissions::new(|| {})
    }

    #[test]
    fn every_capability_can_be_checked() {
        for capability in Capability::ALL {
            permissions().check(capability, None);
        }
        assert_eq!(
            permissions().check(Capability::GlobalShortcut, None),
            Grant::Granted
        );
    }

    #[test]
    fn what_has_no_question_or_page_does_nothing() {
        use Capability::{GlobalShortcut, ModifierShortcut};
        for capability in Capability::ALL {
            // The others would put a question on the screen.
            if matches!(capability, GlobalShortcut | ModifierShortcut) {
                assert!(permissions().request(capability).is_ok(), "{capability:?}");
            }
            if policy::settings_address(capability).is_none() {
                assert_eq!(
                    permissions().open_settings(capability).map_err(|e| e.code),
                    Err(ErrorCode::NotFound)
                );
            }
        }
    }
}
