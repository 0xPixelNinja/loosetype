//! Permission checks on Windows.
#![cfg(windows)]

mod consent;

use loosetype_contracts::{Capability, Error, ErrorCode, Grant, Permissions, Private, Result};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};

/// Windows asks a desktop program for nothing but the microphone, and that one it never asks
/// about: the user turns it on or off in Settings.
#[derive(Clone, Copy, Default)]
pub struct WindowsPermissions;

impl Permissions for WindowsPermissions {
    fn check(&self, capability: Capability, _app: Option<&Private<String>>) -> Grant {
        match capability {
            Capability::Microphone => consent::microphone(consent::read),
            Capability::GlobalShortcut
            | Capability::ModifierShortcut
            | Capability::SendPaste
            | Capability::ReadContext => Grant::Granted,
        }
    }

    fn request(&self, _capability: Capability) -> Result<()> {
        Ok(())
    }

    fn open_settings(&self, capability: Capability) -> Result<()> {
        let page = settings_page(capability).ok_or(ErrorCode::NotFound)?;
        // SAFETY: every string is constant.
        let opened = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                page,
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        // Values up to 32 are error numbers.
        if opened.0 as usize > 32 {
            Ok(())
        } else {
            Err(Error::with_detail(
                ErrorCode::Internal,
                windows::core::Error::from_thread(),
            ))
        }
    }
}

fn settings_page(capability: Capability) -> Option<PCWSTR> {
    (capability == Capability::Microphone).then(|| w!("ms-settings:privacy-microphone"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_microphone_can_be_refused() {
        for capability in Capability::ALL {
            if capability != Capability::Microphone {
                assert_eq!(
                    WindowsPermissions.check(capability, None),
                    Grant::Granted,
                    "{capability:?}"
                );
                assert_eq!(
                    WindowsPermissions
                        .open_settings(capability)
                        .map_err(|e| e.code),
                    Err(ErrorCode::NotFound)
                );
            }
        }
    }

    #[test]
    fn the_real_registry_can_be_read() {
        assert_ne!(
            WindowsPermissions.check(Capability::Microphone, None),
            Grant::Unknown
        );
    }
}
