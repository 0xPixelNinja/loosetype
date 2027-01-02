//! The calls into Windows other than the hook.

use std::ffi::c_void;

use loosetype_contracts::{ErrorCode, Modifier, Sender};
use windows::Win32::Foundation::{ERROR_HOTKEY_ALREADY_REGISTERED, HANDLE};
use windows::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, HPOWERNOTIFY, PowerRegisterSuspendResumeNotification,
    PowerUnregisterSuspendResumeNotification,
};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_SWITCHDESKTOP, OpenInputDesktop,
};
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyboardLayout, HOT_KEY_MODIFIERS, INPUT, INPUT_0, INPUT_KEYBOARD,
    KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MAPVK_VSC_TO_VK, MOD_ALT,
    MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, MapVirtualKeyW, RegisterHotKey, SendInput,
    ToUnicodeEx, UnregisterHotKey, VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DEVICE_NOTIFY_CALLBACK, GetForegroundWindow, GetWindowThreadProcessId, MSG,
    PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND, PM_REMOVE, PeekMessageW,
};

use super::worker::Message;

pub(super) fn key_down(vk: u16) -> bool {
    // SAFETY: takes a number and returns a number.
    unsafe { GetAsyncKeyState(i32::from(vk)) < 0 }
}

/// Taps a key that means nothing, so that a modifier let go next does not count as tapped.
pub(super) fn mask_menu() {
    let key = |flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0xE8),
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let tap = [key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)];
    // SAFETY: the slice is valid for the call, with the size of one entry.
    unsafe { SendInput(&tap, size_of::<INPUT>() as i32) };
}

/// False while the administrator prompt, the lock screen or another session has the keyboard.
pub(super) fn input_desktop_open() -> bool {
    // SAFETY: the handle is closed right after it is opened.
    unsafe {
        OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_SWITCHDESKTOP)
            .map(|desktop| {
                let _ = CloseDesktop(desktop);
            })
            .is_ok()
    }
}

/// A release has to be seen in time even when every core is busy.
pub(super) fn raise_priority() {
    // SAFETY: the handle of the current thread is always valid.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
}

/// The key that the current layout puts at this place. Zero when there is none.
pub(super) fn key_at(scan: u16) -> u16 {
    // SAFETY: takes numbers and returns a number.
    unsafe { MapVirtualKeyW(u32::from(scan), MAPVK_VSC_TO_VK) as u16 }
}

/// Whether the layout in front types a visible character with `AltGr` and this key.
pub(super) fn altgr_types(vk: u16, shift: bool) -> bool {
    let mut state = [0_u8; 256];
    let held = [(VK_CONTROL, true), (VK_MENU, true), (VK_SHIFT, shift)];
    for (key, _) in held.iter().filter(|(_, down)| *down) {
        state[usize::from(key.0)] = 0x80;
    }
    let mut text = [0_u16; 8];
    // SAFETY: the arrays are valid for the call, and flag 4 leaves the keyboard state alone.
    let length = unsafe {
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None));
        let scan = MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC);
        ToUnicodeEx(u32::from(vk), scan, &state, &mut text, 4, Some(layout))
    };
    // A negative length is a dead key, which types the accent with the next key.
    length < 0 || text[..length.max(0) as usize].iter().any(|c| *c > 0x20)
}

/// A shortcut that Windows keeps away from other programs. It belongs to the thread that made
/// it, and dropping it gives it back.
pub(super) struct Claim(i32);

impl Claim {
    pub fn new(id: i32, modifiers: &[Modifier], vk: u16) -> Result<Self, ErrorCode> {
        let flags = modifiers
            .iter()
            .fold(MOD_NOREPEAT, |flags: HOT_KEY_MODIFIERS, m| {
                flags
                    | match m {
                        Modifier::Ctrl => MOD_CONTROL,
                        Modifier::Alt => MOD_ALT,
                        Modifier::Shift => MOD_SHIFT,
                        Modifier::Meta => MOD_WIN,
                    }
            });
        // SAFETY: no window, so the messages go to this thread.
        match unsafe { RegisterHotKey(None, id, flags, u32::from(vk)) } {
            Ok(()) => Ok(Self(id)),
            Err(e) if e.code() == ERROR_HOTKEY_ALREADY_REGISTERED.to_hresult() => {
                Err(ErrorCode::ShortcutTaken)
            }
            Err(_) => Err(ErrorCode::ShortcutUnsupported),
        }
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        // SAFETY: gives back a registration made on this thread.
        unsafe {
            let _ = UnregisterHotKey(None, self.0);
        }
    }
}

/// Empties the queue that the claimed shortcuts post to. The hook already reported the keys.
pub(super) fn discard_messages() {
    let mut message = MSG::default();
    // SAFETY: `message` is valid for writes.
    unsafe { while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {} }
}

unsafe extern "system" fn power(context: *const c_void, kind: u32, _: *const c_void) -> u32 {
    // SAFETY: `context` is the sender owned by `PowerWatch`, which unregisters before it frees it.
    let messages = unsafe { &*context.cast::<Sender<Message>>() };
    match kind {
        PBT_APMSUSPEND => drop(messages.send(Message::Suspend)),
        PBT_APMRESUMEAUTOMATIC => drop(messages.send(Message::Resume)),
        _ => {}
    }
    0
}

/// Sends `Suspend` and `Resume` while it lives.
pub(super) struct PowerWatch {
    registration: *mut c_void,
    messages: *mut Sender<Message>,
}

impl PowerWatch {
    pub fn new(messages: Sender<Message>) -> Option<Self> {
        let messages = Box::into_raw(Box::new(messages));
        let mut parameters = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(power),
            Context: messages.cast(),
        };
        let mut registration = std::ptr::null_mut();
        // SAFETY: Windows copies the parameters, and the context outlives the registration.
        let result = unsafe {
            PowerRegisterSuspendResumeNotification(
                DEVICE_NOTIFY_CALLBACK,
                HANDLE((&raw mut parameters).cast()),
                &mut registration,
            )
        };
        let watch = Self {
            registration,
            messages,
        };
        result.is_ok().then_some(watch)
    }
}

impl Drop for PowerWatch {
    fn drop(&mut self) {
        // SAFETY: the sender is freed only after Windows can no longer call with it.
        unsafe {
            if !self.registration.is_null() {
                let _ = PowerUnregisterSuspendResumeNotification(HPOWERNOTIFY(
                    self.registration as isize,
                ));
            }
            drop(Box::from_raw(self.messages));
        }
    }
}
