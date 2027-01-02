//! The calls into macOS.

use std::sync::Arc;

use block2::RcBlock;
use loosetype_contracts::{Capability, ErrorCode, Grant, Permissions, Private, Result};
use objc2::runtime::Bool;
use objc2_app_kit::NSWorkspace;
use objc2_application_services::AXIsProcessTrusted;
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use objc2_foundation::{NSOperatingSystemVersion, NSProcessInfo, NSString, NSURL};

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
            Capability::SendPaste | Capability::ReadContext => {
                // SAFETY: takes nothing and shows no prompt.
                policy::full_access(is_split(), || unsafe { AXIsProcessTrusted() })
            }
        }
    }

    fn request(&self, capability: Capability) -> Result<()> {
        if capability == Capability::Microphone && microphone().can_ask() {
            ask_for_microphone(self.answered.clone())?;
        }
        Ok(())
    }

    fn open_settings(&self, capability: Capability) -> Result<()> {
        let address = policy::settings_address(capability).ok_or(ErrorCode::NotFound)?;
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

/// From 27.3 on, full access is split into two settings, and what the check answers there has
/// not been tried on a real Mac.
fn is_split() -> bool {
    NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(NSOperatingSystemVersion {
        majorVersion: 27,
        minorVersion: 3,
        patchVersion: 0,
    })
}

/// These run on the automatic Mac check, so none of them may make a question appear or open a
/// window.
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
        for capability in Capability::ALL {
            if capability != Capability::Microphone {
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
