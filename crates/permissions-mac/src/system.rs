//! The calls into macOS.

use loosetype_contracts::{Capability, Error, ErrorCode, Grant, Permissions, Private, Result};
use objc2_app_kit::NSWorkspace;
use objc2_application_services::AXIsProcessTrusted;
use objc2_av_foundation::{
    AVAuthorizationStatus, AVCaptureDevice, AVCaptureDeviceInput, AVMediaTypeAudio,
};
use objc2_foundation::{NSOperatingSystemVersion, NSProcessInfo, NSString, NSURL};

use crate::policy::{self, Microphone};

/// Checking never makes macOS ask the user anything.
#[derive(Clone, Copy, Default)]
pub struct MacPermissions;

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
            ask_for_microphone()?;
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

/// macOS shows its question when an input is made for a microphone it has not asked about, and
/// does not wait for the answer. The input itself is not needed.
fn ask_for_microphone() -> Result<()> {
    // SAFETY: a constant of the framework.
    let audio = unsafe { AVMediaTypeAudio }.ok_or(ErrorCode::Internal)?;
    // SAFETY: audio is a media type this accepts.
    let device = unsafe { AVCaptureDevice::defaultDeviceWithMediaType(audio) }
        .ok_or(ErrorCode::MicrophoneMissing)?;
    // SAFETY: the device is a live capture device.
    unsafe { AVCaptureDeviceInput::deviceInputWithDevice_error(&device) }
        .map(drop)
        .map_err(|error| Error::with_detail(ErrorCode::Internal, error))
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

    #[test]
    fn every_capability_can_be_checked() {
        for capability in Capability::ALL {
            MacPermissions.check(capability, None);
        }
        assert_eq!(
            MacPermissions.check(Capability::GlobalShortcut, None),
            Grant::Granted
        );
    }

    #[test]
    fn what_has_no_question_or_page_does_nothing() {
        for capability in Capability::ALL {
            if capability != Capability::Microphone {
                assert!(MacPermissions.request(capability).is_ok(), "{capability:?}");
            }
            if policy::settings_address(capability).is_none() {
                assert_eq!(
                    MacPermissions.open_settings(capability).map_err(|e| e.code),
                    Err(ErrorCode::NotFound)
                );
            }
        }
    }
}
