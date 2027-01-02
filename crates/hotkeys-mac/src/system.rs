//! The public source. Every registration happens on the main thread, which also gets the events.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{Error as SystemError, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use loosetype_contracts::{
    BindOutcome, Binding, BindingId, Clock, Error, ErrorCode, HotkeyEvent, HotkeySource, Modifier,
    Result, Sender, Shortcut, bounded,
};
use objc2_core_graphics::{CGEventFlags, CGEventSource, CGEventSourceStateID, CGMouseButton};

use crate::shortcuts::{Keyboard, Shortcuts};
use crate::tap::{Report, Tap};
use crate::watch::{Signal, Watch};

const STATE: CGEventSourceStateID = CGEventSourceStateID::CombinedSessionState;

/// Runs the work on the main thread, at once when called from it.
pub type OnMain = Box<dyn Fn(Box<dyn FnOnce() + Send>) + Send + Sync>;

struct System {
    manager: GlobalHotKeyManager,
    tap: Mutex<Option<Tap>>,
    report: Report,
}

#[derive(Default)]
struct Shared {
    shortcuts: Mutex<Option<Shortcuts<System>>>,
    events: Mutex<Option<Sender<HotkeyEvent>>>,
}

/// Make one for each process: the system's events go to the first.
pub struct MacHotkeys {
    on_main: Arc<OnMain>,
    shared: Arc<Shared>,
}

impl MacHotkeys {
    /// The main thread has to run the application's event loop, or no event arrives.
    pub fn new(clock: Arc<dyn Clock>, on_main: OnMain) -> Result<Self> {
        let hotkeys = Self {
            on_main: Arc::new(on_main),
            shared: Arc::default(),
        };
        let shared = hotkeys.shared.clone();
        let report = report(&hotkeys.shared, clock.clone(), hotkeys.on_main.clone());
        hotkeys.run(move || {
            let manager = GlobalHotKeyManager::new()
                .map_err(|e| Error::with_detail(ErrorCode::Internal, e))?;
            *lock(&shared.shortcuts) = Some(Shortcuts::new(System {
                manager,
                tap: Mutex::default(),
                report,
            }));
            let shared = Arc::downgrade(&shared);
            GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
                if let Some(shared) = shared.upgrade() {
                    let pressed = event.state == HotKeyState::Pressed;
                    shared.deliver(event.id, pressed, clock.mono_ms());
                }
            }));
            Ok::<_, Error>(())
        })??;
        Ok(hotkeys)
    }

    fn run<T: Send + 'static>(&self, work: impl FnOnce() -> T + Send + 'static) -> Result<T> {
        let (reply, answer) = bounded(1);
        (self.on_main)(Box::new(move || {
            let _ = reply.send(work());
        }));
        answer.recv().map_err(|_| ErrorCode::Internal.into())
    }
}

impl HotkeySource for MacHotkeys {
    fn listen(&mut self, events: Sender<HotkeyEvent>) -> Result<()> {
        *lock(&self.shared.events) = Some(events);
        Ok(())
    }

    fn bind(&mut self, bindings: &[Binding]) -> Result<Vec<BindOutcome>> {
        let shared = self.shared.clone();
        let bindings = bindings.to_vec();
        self.run(move || match lock(&shared.shortcuts).as_mut() {
            Some(shortcuts) => shortcuts.bind(&bindings),
            None => Err(ErrorCode::Internal.into()),
        })?
    }

    fn poll_down(&self, id: BindingId) -> Option<bool> {
        let down = lock(&self.shared.shortcuts).as_ref()?.poll_down(id);
        if id == BindingId::Dictate && down == Some(false) {
            let shared = self.shared.clone();
            (self.on_main)(Box::new(move || {
                if let Some(shortcuts) = lock(&shared.shortcuts).as_mut() {
                    shortcuts.drop_stale_cancel();
                }
            }));
        }
        down
    }

    fn set_recording(&mut self, recording: bool) {
        let shared = self.shared.clone();
        (self.on_main)(Box::new(move || {
            if let Some(shortcuts) = lock(&shared.shortcuts).as_mut() {
                shortcuts.set_recording(recording);
            }
        }));
    }
}

impl Drop for MacHotkeys {
    fn drop(&mut self) {
        let shared = self.shared.clone();
        (self.on_main)(Box::new(move || {
            if let Some(mut shortcuts) = lock(&shared.shortcuts).take() {
                shortcuts.clear();
            }
        }));
    }
}

impl Shared {
    fn deliver(&self, number: u32, pressed: bool, at_ms: u64) {
        let event = lock(&self.shortcuts)
            .as_mut()
            .and_then(|s| s.event(number, pressed, at_ms));
        self.send(event);
    }

    fn watched(&self, signal: Signal, at_ms: u64) {
        let event = lock(&self.shortcuts)
            .as_mut()
            .and_then(|s| s.watched(signal, at_ms));
        self.send(event);
    }

    fn send(&self, event: Option<HotkeyEvent>) {
        if let Some(event) = event
            && let Some(events) = lock(&self.events).as_ref()
        {
            let _ = events.send(event);
        }
    }
}

/// Takes what the tap sees to the main thread, where the registered shortcuts arrive too.
fn report(shared: &Arc<Shared>, clock: Arc<dyn Clock>, on_main: Arc<OnMain>) -> Report {
    let shared = Arc::downgrade(shared);
    Arc::new(move |signal| {
        let (shared, at_ms) = (shared.clone(), clock.mono_ms());
        on_main(Box::new(move || {
            if let Some(shared) = shared.upgrade() {
                shared.watched(signal, at_ms);
            }
        }));
    })
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Keyboard for System {
    fn register(&self, shortcut: &Shortcut) -> std::result::Result<u32, ErrorCode> {
        let hotkey = hotkey(shortcut).ok_or(ErrorCode::ShortcutUnsupported)?;
        match self.manager.register(hotkey) {
            Ok(()) => Ok(hotkey.id()),
            Err(SystemError::AlreadyRegistered(_)) => Err(ErrorCode::ShortcutTaken),
            Err(error) => {
                tracing::warn!(%error, "shortcut not registered");
                Err(ErrorCode::ShortcutUnsupported)
            }
        }
    }

    fn unregister(&self, shortcut: &Shortcut) {
        if let Some(hotkey) = hotkey(shortcut)
            && let Err(error) = self.manager.unregister(hotkey)
        {
            tracing::warn!(%error, "shortcut not unregistered");
        }
    }

    fn key_down(&self, code: u16) -> bool {
        CGEventSource::key_state(STATE, code)
    }

    fn modifier_down(&self, modifier: Modifier) -> bool {
        CGEventSource::flags_state(STATE).contains(match modifier {
            Modifier::Ctrl => CGEventFlags::MaskControl,
            Modifier::Alt => CGEventFlags::MaskAlternate,
            Modifier::Shift => CGEventFlags::MaskShift,
            Modifier::Meta => CGEventFlags::MaskCommand,
        })
    }

    fn button_down(&self, number: u8) -> bool {
        CGEventSource::button_state(STATE, CGMouseButton(u32::from(number)))
    }

    fn watch(&self, watch: Watch) -> std::result::Result<(), ErrorCode> {
        let tap = Tap::start(watch, self.report.clone())?;
        *lock(&self.tap) = Some(tap);
        Ok(())
    }

    fn unwatch(&self) {
        lock(&self.tap).take();
    }
}

fn hotkey(shortcut: &Shortcut) -> Option<HotKey> {
    let modifiers = shortcut.modifiers.iter().map(|modifier| match modifier {
        Modifier::Ctrl => Modifiers::CONTROL,
        Modifier::Alt => Modifiers::ALT,
        Modifier::Shift => Modifiers::SHIFT,
        Modifier::Meta => Modifiers::META,
    });
    let key: Code = shortcut.key.parse().ok()?;
    Some(HotKey::new(Some(modifiers.collect()), key))
}

#[cfg(test)]
mod tests {
    use loosetype_contracts::SystemClock;

    use super::*;

    #[test]
    fn every_key_name_is_known_to_the_system_library() {
        for (name, _) in crate::keys::KEYS {
            assert!(hotkey(&Shortcut::new([], name)).is_some(), "{name}");
        }
    }

    #[test]
    #[ignore = "needs a logged-in desktop where Option+Space is free"]
    fn the_default_shortcut_registers_and_is_freed() {
        let mut hotkeys =
            MacHotkeys::new(Arc::new(SystemClock::default()), Box::new(|work| work())).unwrap();
        let binding = Binding {
            id: BindingId::Dictate,
            shortcut: Shortcut::new([Modifier::Alt], "Space"),
        };
        assert_eq!(hotkeys.bind(&[binding]).unwrap()[0].error, None);
        assert!(hotkeys.bind(&[]).unwrap().is_empty());
    }
}
