use std::ffi::c_void;
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, POWERBROADCAST_SETTING, PowerSettingRegisterNotification,
};
use windows::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_CALLBACK;
use windows::core::GUID;

/// `GUID_LIDSWITCH_STATE_CHANGE`.
const LID_SWITCH: GUID = GUID::from_u128(0xba3e0f4d_b817_4094_a2d1_d56379e6a0f3);

static CLOSED: AtomicBool = AtomicBool::new(false);

/// Registers once for the life of the program. Windows reports the current state at
/// once and then every change. A computer without a lid reports nothing.
pub fn watch() {
    static REGISTERED: Once = Once::new();
    REGISTERED.call_once(|| {
        let parameters = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(changed),
            Context: std::ptr::null_mut(),
        }));
        let mut registration = std::ptr::null_mut();
        // SAFETY: the parameters are never freed, and the callback needs no context.
        let status = unsafe {
            PowerSettingRegisterNotification(
                &LID_SWITCH,
                DEVICE_NOTIFY_CALLBACK,
                HANDLE(std::ptr::from_mut(parameters).cast()),
                &mut registration,
            )
        };
        if status.is_err() {
            tracing::warn!(status = status.0, "cannot watch the lid");
        }
    });
}

pub fn closed() -> bool {
    CLOSED.load(Ordering::Relaxed)
}

unsafe extern "system" fn changed(_: *const c_void, _: u32, setting: *const c_void) -> u32 {
    // SAFETY: for a power setting notification Windows passes this structure.
    if let Some(setting) = unsafe { setting.cast::<POWERBROADCAST_SETTING>().as_ref() }
        && setting.PowerSetting == LID_SWITCH
    {
        // 0 is closed, 1 is open.
        CLOSED.store(setting.Data[0] == 0, Ordering::Relaxed);
    }
    0
}
