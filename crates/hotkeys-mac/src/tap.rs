//! The event tap, on a thread of its own.
//!
//! macOS holds every event of an active tap's kinds until the tap has answered, and goes on
//! doing so for a while after the user took the permission away. So only the two kinds of a
//! side mouse button are ever in an active tap, the keyboard is watched by a tap that only
//! listens, and the permission is looked at several times a second.

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use loosetype_contracts::{ErrorCode, LostReason, bounded};
use objc2_core_foundation::{
    CFMachPort, CFRetained, CFRunLoop, CFRunLoopSource, kCFRunLoopCommonModes,
    kCFRunLoopDefaultMode,
};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventMask, CGEventSource, CGEventSourceStateID, CGEventTapCallBack,
    CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy, CGEventType,
    CGMouseButton, CGPreflightListenEventAccess, CGPreflightPostEventAccess,
};

use crate::watch::{Input, Signal, Tracker, Watch};

const STATE: CGEventSourceStateID = CGEventSourceStateID::CombinedSessionState;

const LOOK_EVERY: Duration = Duration::from_millis(250);

pub(crate) type Report = Arc<dyn Fn(Signal) + Send + Sync>;

/// Stops its thread when dropped.
pub(crate) struct Tap {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Tap {
    /// `report` runs on the tap's thread and must not wait for anything.
    pub fn start(watch: Watch, report: Report) -> Result<Self, ErrorCode> {
        let stop = Arc::new(AtomicBool::new(false));
        let (started, answer) = bounded(1);
        let stopped = stop.clone();
        let thread = thread::Builder::new()
            .name("shortcut-tap".into())
            .spawn(move || {
                run(watch, report, &stopped, |ok| {
                    let _ = started.send(ok);
                })
            })
            .map_err(|_| ErrorCode::Internal)?;
        let tap = Self {
            stop,
            thread: Some(thread),
        };
        match answer.recv() {
            Ok(true) => Ok(tap),
            Ok(false) => Err(ErrorCode::PermissionDenied),
            Err(_) => Err(ErrorCode::Internal),
        }
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Context {
    watch: Watch,
    tracker: RefCell<Tracker>,
    port: RefCell<Option<CFRetained<CFMachPort>>>,
    report: Report,
    own_pid: i64,
}

impl Context {
    fn send(&self, signal: Option<Signal>) {
        if let Some(signal) = signal {
            (self.report)(signal);
        }
    }
}

/// Takes the tap out of the event stream when dropped.
struct Installed {
    port: CFRetained<CFMachPort>,
    source: CFRetained<CFRunLoopSource>,
}

impl Drop for Installed {
    fn drop(&mut self) {
        CGEvent::tap_enable(&self.port, false);
        if let Some(run_loop) = CFRunLoop::current() {
            // SAFETY: a constant of the framework.
            run_loop.remove_source(Some(&self.source), unsafe { kCFRunLoopCommonModes });
        }
        self.port.invalidate();
    }
}

fn run(watch: Watch, report: Report, stop: &AtomicBool, started: impl FnOnce(bool)) {
    // Declared first, so that it outlives the tap that points at it.
    let context = Context {
        tracker: RefCell::new(Tracker::new(watch.clone())),
        watch,
        port: RefCell::new(None),
        report,
        own_pid: i64::from(std::process::id()),
    };
    let mut installed = install(&context);
    let ok = installed.is_some();
    started(ok);
    if !ok {
        return;
    }
    while !stop.load(Ordering::Acquire) {
        if installed.is_some() {
            // SAFETY: a constant of the framework.
            let mode = unsafe { kCFRunLoopDefaultMode };
            CFRunLoop::run_in_mode(mode, LOOK_EVERY.as_secs_f64(), false);
        } else {
            thread::sleep(LOOK_EVERY);
        }
        if !is_allowed(&context.watch) {
            if installed.take().is_some() {
                context.port.take();
                tracing::warn!("permission taken away, the shortcut stops");
                let lost = context
                    .tracker
                    .borrow_mut()
                    .lose(LostReason::PermissionRemoved);
                context.send(lost);
            }
        } else if installed.is_none() {
            installed = install(&context);
        }
        let down = is_down(&context.watch);
        let missed = context.tracker.borrow_mut().look(down);
        context.send(missed);
    }
}

/// `None` without the permission.
fn install(context: &Context) -> Option<Installed> {
    if !is_allowed(&context.watch) {
        return None;
    }
    let (options, mask) = if context.watch.keeps_events() {
        let mask = bit(CGEventType::OtherMouseDown) | bit(CGEventType::OtherMouseUp);
        (CGEventTapOptions::Default, mask)
    } else {
        let mask = bit(CGEventType::FlagsChanged) | bit(CGEventType::KeyDown);
        (CGEventTapOptions::ListenOnly, mask)
    };
    let user_info = ptr::from_ref(context).cast_mut().cast();
    let port = create(options, mask, Some(callback), user_info)?;
    let source = CFMachPort::new_run_loop_source(None, Some(&port), 0)?;
    // SAFETY: a constant of the framework.
    CFRunLoop::current()?.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
    *context.port.borrow_mut() = Some(port.clone());
    Some(Installed { port, source })
}

fn create(
    options: CGEventTapOptions,
    mask: CGEventMask,
    callback: CGEventTapCallBack,
    user_info: *mut c_void,
) -> Option<CFRetained<CFMachPort>> {
    // SAFETY: both callbacks have the signature of one, and `user_info` is null or a `Context`
    // that outlives the tap.
    unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            options,
            mask,
            callback,
            user_info,
        )
    }
}

fn bit(kind: CGEventType) -> CGEventMask {
    1 << kind.0
}

/// The system's own checks can answer from memory after the permission is gone. Making an
/// active tap, here one for no real event, asks anew.
fn is_allowed(watch: &Watch) -> bool {
    if !watch.keeps_events() {
        return CGPreflightListenEventAccess();
    }
    CGPreflightPostEventAccess()
        && create(
            CGEventTapOptions::Default,
            bit(CGEventType::Null),
            Some(pass),
            ptr::null_mut(),
        )
        .inspect(|port| port.invalidate())
        .is_some()
}

fn is_down(watch: &Watch) -> bool {
    match watch {
        Watch::Modifier(key) => CGEventSource::key_state(STATE, key.code),
        Watch::Button { number, .. } => {
            CGEventSource::button_state(STATE, CGMouseButton(u32::from(*number)))
        }
    }
}

unsafe extern "C-unwind" fn pass(
    _proxy: CGEventTapProxy,
    _kind: CGEventType,
    event: NonNull<CGEvent>,
    _user_info: *mut c_void,
) -> *mut CGEvent {
    event.as_ptr()
}

unsafe extern "C-unwind" fn callback(
    _proxy: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    user_info: *mut c_void,
) -> *mut CGEvent {
    let passed = event.as_ptr();
    // SAFETY: the `Context` given to `create`, used on its own thread only.
    let context = unsafe { &*user_info.cast_const().cast::<Context>() };
    if kind == CGEventType::TapDisabledByTimeout || kind == CGEventType::TapDisabledByUserInput {
        let lost = context.tracker.borrow_mut().handle(Input::Disabled);
        context.send(lost.signal);
        if is_allowed(&context.watch)
            && let Some(port) = context.port.borrow().as_ref()
        {
            CGEvent::tap_enable(port, true);
        }
        return passed;
    }
    // SAFETY: the system's event, alive during this call.
    let event = unsafe { event.as_ref() };
    let field = |field| CGEvent::integer_value_field(Some(event), field);
    // Our own paste keys are not the user's.
    if field(CGEventField::EventSourceUnixProcessID) == context.own_pid {
        return passed;
    }
    let flags = CGEvent::flags(Some(event)).0;
    let input = match kind {
        CGEventType::FlagsChanged => Input::Modifier {
            code: field(CGEventField::KeyboardEventKeycode) as u16,
            flags,
        },
        CGEventType::KeyDown => Input::Key,
        CGEventType::OtherMouseDown | CGEventType::OtherMouseUp => Input::Button {
            number: field(CGEventField::MouseEventButtonNumber),
            down: kind == CGEventType::OtherMouseDown,
            flags,
        },
        _ => return passed,
    };
    let answer = context.tracker.borrow_mut().handle(input);
    context.send(answer.signal);
    if answer.keep { ptr::null_mut() } else { passed }
}
