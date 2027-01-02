//! The low-level hooks, on a thread that does nothing else: Windows silently removes a hook that
//! is slow to answer. The keyboard's is always there, the mouse's only while it is needed.

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::atomic::{AtomicU16, AtomicU64, Ordering};

use loosetype_contracts::{Clock, Error, ErrorCode, Result, Sender, bounded};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, LLMHF_INJECTED, MSG,
    MSLLHOOKSTRUCT, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL,
    WH_MOUSE_LL, WM_APP, WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
};

use super::system;
use super::worker::Message;
use crate::keys::{MODIFIER_KEYS, modifier_bit};
use crate::mouse::{self, Buttons};
use crate::tracker::KeyEvent;

/// Tells the thread to add or remove the mouse hook.
const SYNC_MOUSE: u32 = WM_APP;
const LEFT_CTRL: u16 = 0xA2;
/// The scan code of the left Ctrl that Windows makes up around AltGr.
const ALTGR_CTRL_SCAN: u32 = 0x21D;

/// A set of virtual key codes, one bit each.
#[derive(Default)]
pub(super) struct Keys([AtomicU64; 4]);

impl Keys {
    pub fn set(&self, keys: impl Iterator<Item = u16>) {
        let mut bits = [0_u64; 4];
        for vk in keys.filter(|vk| *vk < 256) {
            bits[usize::from(vk / 64)] |= 1 << (vk % 64);
        }
        for (slot, value) in self.0.iter().zip(bits) {
            slot.store(value, Ordering::Release);
        }
    }

    fn contains(&self, vk: u16) -> bool {
        vk < 256 && self.0[usize::from(vk / 64)].load(Ordering::Acquire) & (1 << (vk % 64)) != 0
    }

    fn any_down(&self) -> bool {
        self.0.iter().zip(0_u16..).any(|(slot, word)| {
            let bits = slot.load(Ordering::Acquire);
            (0..64).any(|bit| bits & (1 << bit) != 0 && system::key_down(word * 64 + bit))
        })
    }
}

/// What the hook looks for. Of any other key it passes on, at most, that one went down.
#[derive(Default)]
pub(super) struct Watched {
    pub bound: Keys,
    pub modifiers_only: Keys,
    pub buttons: Buttons,
    /// The key to keep from other programs from its next press on, or zero.
    cancel: AtomicU16,
    /// The key whose press was kept. Its repeats and its release are kept too.
    swallowed: AtomicU16,
}

impl Watched {
    pub fn set_cancel(&self, vk: Option<u16>) {
        self.cancel.store(vk.unwrap_or(0), Ordering::Release);
    }

    pub fn forget_swallowed(&self) {
        self.swallowed.store(0, Ordering::Release);
    }

    fn swallow(&self, vk: u16, down: bool) -> bool {
        if self.swallowed.load(Ordering::Acquire) == vk {
            if !down {
                self.forget_swallowed();
            }
            return true;
        }
        // A key that is already down went to the other programs, so its release must too.
        let first = down && self.cancel.load(Ordering::Acquire) == vk && !system::key_down(vk);
        if first {
            self.swallowed.store(vk, Ordering::Release);
        }
        first
    }
}

struct Context {
    messages: Sender<Message>,
    watched: Arc<Watched>,
    clock: Arc<dyn Clock>,
    altgr_ctrl: Cell<bool>,
}

thread_local! {
    static CONTEXT: RefCell<Option<Context>> = const { RefCell::new(None) };
}

impl Context {
    /// True when other programs must not get the event.
    fn pass_on(&self, key: &KBDLLHOOKSTRUCT, down: bool) -> bool {
        let vk = key.vkCode as u16;
        let made_up = vk == LEFT_CTRL && key.scanCode == ALTGR_CTRL_SCAN;
        if vk == LEFT_CTRL {
            self.altgr_ctrl.set(made_up && down);
        }
        let injected = made_up || key.flags.contains(LLKHF_INJECTED);
        if !self.watched.bound.contains(vk) {
            if down && !injected && self.watched.modifiers_only.any_down() {
                let _ = self.messages.send(Message::OtherKey {
                    at_ms: self.clock.mono_ms(),
                });
            }
            return false;
        }
        let swallowed = !injected && self.watched.swallow(vk, down);
        self.report(vk, down, injected, swallowed, self.modifiers());
        swallowed
    }

    /// The same for a mouse button.
    fn pass_button(&self, vk: u16, down: bool, injected: bool) -> bool {
        let modifiers = self.modifiers();
        let swallowed = !injected && self.watched.buttons.event(vk, down, modifiers);
        if self.watched.bound.contains(vk) {
            self.report(vk, down, injected, swallowed, modifiers);
        }
        swallowed
    }

    fn modifiers(&self) -> u8 {
        let modifiers = MODIFIER_KEYS
            .iter()
            .filter(|k| system::key_down(**k))
            .fold(0, |set, k| set | modifier_bit(*k));
        if self.altgr_ctrl.get() {
            modifiers & !modifier_bit(LEFT_CTRL)
        } else {
            modifiers
        }
    }

    fn report(&self, vk: u16, down: bool, injected: bool, swallowed: bool, modifiers: u8) {
        let _ = self.messages.send(Message::Key(KeyEvent {
            vk,
            down,
            injected,
            swallowed,
            modifiers,
            at_ms: self.clock.mono_ms(),
        }));
    }
}

unsafe extern "system" fn keyboard(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: for a keyboard hook with this code, `lparam` points to a `KBDLLHOOKSTRUCT`.
        let key = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let swallow = CONTEXT.with_borrow(|context| {
            context
                .as_ref()
                .is_some_and(|context| context.pass_on(key, down))
        });
        if swallow {
            return LRESULT(1);
        }
    }
    // SAFETY: the arguments are passed on as they came.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn pointer(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: for a mouse hook with this code, `lparam` points to a `MSLLHOOKSTRUCT`.
        let event = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        // Movement and the wheel end here.
        if let Some((vk, down)) = mouse::button(wparam.0 as u32, event.mouseData) {
            let injected = event.flags & LLMHF_INJECTED != 0;
            let swallow = CONTEXT.with_borrow(|context| {
                context.as_ref().is_some_and(|context| {
                    let swallow = context.pass_button(vk, down, injected);
                    if !context.watched.buttons.needs_hook() {
                        // A hook is not removed from inside its own call.
                        // SAFETY: posting to this thread has no memory requirements.
                        unsafe {
                            let _ = PostThreadMessageW(
                                GetCurrentThreadId(),
                                SYNC_MOUSE,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    }
                    swallow
                })
            });
            if swallow {
                return LRESULT(1);
            }
        }
    }
    // SAFETY: the arguments are passed on as they came.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Adds or removes the mouse hook, as the bindings and a kept press ask.
fn sync_mouse(hook: &mut Option<HHOOK>, watched: &Watched) {
    let needed = watched.buttons.needs_hook();
    if needed && hook.is_none() {
        // SAFETY: `pointer` lives as long as the program, and a low-level hook needs no module.
        match unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(pointer), None, 0) } {
            Ok(installed) => *hook = Some(installed),
            Err(_) => tracing::warn!("the mouse hook could not be installed"),
        }
    } else if !needed && let Some(installed) = hook.take() {
        // SAFETY: installed by this thread and removed exactly once.
        unsafe {
            let _ = UnhookWindowsHookEx(installed);
        }
    }
}

/// Dropping it tells the thread to remove the hook. It does not wait: a hook is replaced when
/// its thread has stopped answering.
pub(super) struct Hook {
    thread_id: u32,
}

impl Hook {
    pub fn install(
        messages: Sender<Message>,
        watched: Arc<Watched>,
        clock: Arc<dyn Clock>,
    ) -> Result<Self> {
        let (ready, installed) = bounded(1);
        std::thread::Builder::new()
            .name("hotkey-hook".into())
            .spawn(move || {
                let shared = watched.clone();
                CONTEXT.set(Some(Context {
                    messages,
                    watched,
                    clock,
                    altgr_ctrl: Cell::new(false),
                }));
                system::raise_priority();
                // SAFETY: `keyboard` lives as long as the program, and a low-level hook needs
                // no module.
                let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), None, 0) };
                let hook = match hook {
                    Ok(hook) => hook,
                    Err(e) => {
                        let _ = ready.send(Err(Error::with_detail(ErrorCode::Internal, e)));
                        return;
                    }
                };
                let mut mouse_hook = None;
                sync_mouse(&mut mouse_hook, &shared);
                // SAFETY: takes no arguments.
                let _ = ready.send(Ok(unsafe { GetCurrentThreadId() }));
                let mut message = MSG::default();
                // SAFETY: `message` is valid for writes.
                while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
                    if message.message == SYNC_MOUSE {
                        sync_mouse(&mut mouse_hook, &shared);
                    }
                }
                // SAFETY: each hook is removed exactly once.
                unsafe {
                    if let Some(mouse_hook) = mouse_hook {
                        let _ = UnhookWindowsHookEx(mouse_hook);
                    }
                    let _ = UnhookWindowsHookEx(hook);
                }
            })
            .map_err(|e| Error::with_detail(ErrorCode::Internal, e))?;
        let thread_id = installed.recv().map_err(|_| ErrorCode::Internal)??;
        Ok(Self { thread_id })
    }

    /// Call after the bound buttons have changed.
    pub fn sync_mouse(&self) {
        // SAFETY: posting to a thread has no memory requirements.
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, SYNC_MOUSE, WPARAM(0), LPARAM(0));
        }
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        // SAFETY: posting to a thread has no memory requirements.
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}
