//! The app itself as a login item, which System Settings lists and can switch off.

use loosetype_contracts::{Error, ErrorCode, Result, StartAtLogin};
use objc2_foundation::NSError;
use objc2_service_management::{SMAppService, SMAppServiceStatus};

#[derive(Default)]
pub struct SystemStartup;

impl SystemStartup {
    pub fn new() -> Self {
        Self
    }
}

impl StartAtLogin for SystemStartup {
    fn set(&self, on: bool) -> Result<()> {
        // SAFETY: the service for the app itself takes no input.
        let service = unsafe { SMAppService::mainAppService() };
        // SAFETY: reading the status of a live service.
        let status = || unsafe { service.status() };
        let now = status();
        if on {
            // Switched off in System Settings: only the user can change that.
            if now == SMAppServiceStatus::Enabled || now == SMAppServiceStatus::RequiresApproval {
                return Ok(());
            }
            // SAFETY: registering has no preconditions.
            match unsafe { service.registerAndReturnError() } {
                Err(error) if status() != SMAppServiceStatus::RequiresApproval => {
                    Err(failed(&error))
                }
                _ => Ok(()),
            }
        } else {
            if now == SMAppServiceStatus::NotRegistered || now == SMAppServiceStatus::NotFound {
                return Ok(());
            }
            // SAFETY: unregistering has no preconditions.
            unsafe { service.unregisterAndReturnError() }.map_err(|error| failed(&error))
        }
    }

    fn is_set(&self) -> Result<bool> {
        // SAFETY: as in `set`.
        let status = unsafe { SMAppService::mainAppService().status() };
        Ok(status == SMAppServiceStatus::Enabled)
    }
}

fn failed(error: &NSError) -> Error {
    Error::with_detail(ErrorCode::Internal, error.code())
}
