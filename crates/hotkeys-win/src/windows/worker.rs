//! One thread owns the bindings, the registered shortcuts and the hook, and checks the key
//! state and the desktop between events.

use std::sync::Arc;
use std::time::Duration;

use loosetype_contracts::{
    BindOutcome, Binding, BindingId, Clock, ErrorCode, HotkeyEvent, LostReason, Modifier, Receiver,
    Result, Sender,
};

use super::hook::{Hook, Watched};
use super::system::{self, Claim, PowerWatch};
use crate::keys::{self, Code};
use crate::tracker::{Bound, Change, KeyEvent, Tracker};

/// Short enough to report a missed release well within `MAX_RELEASE_DELAY_MS`.
const BUSY_TICK: Duration = Duration::from_millis(25);
/// With nothing held, only a removed hook or a lost desktop is left to notice.
const IDLE_TICK: Duration = Duration::from_millis(200);

pub(super) enum Message {
    Key(KeyEvent),
    /// A key that is not bound went down while a lone modifier was held.
    OtherKey {
        at_ms: u64,
    },
    Suspend,
    Resume,
    Listen(Sender<HotkeyEvent>),
    Bind(Vec<Binding>, Sender<Result<Vec<BindOutcome>>>),
    PollDown(BindingId, Sender<Option<bool>>),
    Quit,
}

struct Worker {
    messages: Sender<Message>,
    clock: Arc<dyn Clock>,
    watched: Arc<Watched>,
    tracker: Tracker,
    claims: Vec<Claim>,
    hook: Option<Hook>,
    events: Option<Sender<HotkeyEvent>>,
}

pub(super) fn run(
    messages: Sender<Message>,
    inbox: Receiver<Message>,
    clock: Arc<dyn Clock>,
    ready: Sender<Result<()>>,
) {
    system::raise_priority();
    let watched = Arc::new(Watched::default());
    let hook = match Hook::install(messages.clone(), watched.clone(), clock.clone()) {
        Ok(hook) => hook,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    let _power = PowerWatch::new(messages.clone());
    if _power.is_none() {
        tracing::warn!("sleep cannot be watched");
    }
    let mut worker = Worker {
        messages,
        clock,
        watched,
        tracker: Tracker::default(),
        claims: Vec::new(),
        hook: Some(hook),
        events: None,
    };
    let _ = ready.send(Ok(()));

    loop {
        let tick = if worker.tracker.unsettled() {
            BUSY_TICK
        } else {
            IDLE_TICK
        };
        let first = inbox.recv_timeout(tick).ok();
        // Read before the queue is emptied: the event for a change is always queued before the
        // state shows it.
        let state: Vec<_> = worker
            .tracker
            .watched()
            .map(|vk| (vk, system::key_down(vk)))
            .collect();
        let queued: Vec<_> = first.into_iter().chain(inbox.try_iter()).collect();
        // Checked after the state, which reads as "up" once the desktop is gone.
        let open = system::input_desktop_open();
        let change = worker.tracker.desktop(open);
        worker.apply(change);
        for message in queued {
            if !worker.handle(message) {
                return;
            }
        }
        system::discard_messages();
        if worker.tracker.poll(&state, worker.clock.mono_ms()) {
            tracing::warn!("the keyboard hook stopped answering");
            let lost = worker.tracker.lose(LostReason::HookRemoved);
            worker.send(lost);
            worker.reinstall();
        } else if worker.hook.is_none() {
            worker.reinstall();
        }
        worker.watched.set_cancel(worker.tracker.swallow());
    }
}

impl Worker {
    fn handle(&mut self, message: Message) -> bool {
        match message {
            Message::Key(key) => {
                for event in self.tracker.key(key) {
                    let mask = match event {
                        HotkeyEvent::Pressed { id, .. } => self.tracker.needs_mask(id),
                        HotkeyEvent::Released { id, .. } => {
                            self.tracker.needs_mask_after(id, key.vk)
                        }
                        _ => false,
                    };
                    if mask {
                        system::mask_menu();
                    }
                    self.send(event);
                }
            }
            Message::OtherKey { at_ms } => {
                if let Some(event) = self.tracker.other_key(at_ms) {
                    self.send(event);
                }
            }
            Message::Suspend => {
                let change = self.tracker.suspend();
                self.apply(change);
            }
            Message::Resume => {
                let change = self.tracker.resume();
                self.apply(change);
            }
            Message::Listen(events) => self.events = Some(events),
            Message::Bind(bindings, reply) => {
                let _ = reply.send(self.bind(&bindings));
            }
            Message::PollDown(id, reply) => {
                let _ = reply.send(self.tracker.is_down(id, system::key_down));
            }
            Message::Quit => return false,
        }
        true
    }

    fn send(&self, event: HotkeyEvent) {
        if let Some(events) = &self.events {
            let _ = events.send(event);
        }
    }

    fn apply(&mut self, change: Change) {
        match change {
            Change::Nothing => {}
            Change::Lost(event) => self.send(event),
            Change::Back => self.reinstall(),
        }
    }

    fn reinstall(&mut self) {
        self.hook = None;
        self.watched.forget_swallowed();
        match Hook::install(
            self.messages.clone(),
            self.watched.clone(),
            self.clock.clone(),
        ) {
            Ok(hook) => self.hook = Some(hook),
            Err(_) => tracing::warn!("the keyboard hook could not be installed"),
        }
        self.tracker.resync(system::key_down);
    }

    fn bind(&mut self, bindings: &[Binding]) -> Result<Vec<BindOutcome>> {
        if self.tracker.busy(system::key_down) {
            return Err(ErrorCode::Busy.into());
        }
        self.claims.clear();
        let mut bound: Vec<Bound> = Vec::new();
        let outcomes = bindings
            .iter()
            .map(|binding| BindOutcome {
                id: binding.id,
                error: self.add(binding, &mut bound).err(),
            })
            .collect();
        // Watched before the state is read, so that no press falls between the two.
        self.watched.bound.set(bound.iter().flat_map(Bound::keys));
        self.tracker.set(bound, system::key_down);
        self.watched
            .modifiers_only
            .set(self.tracker.modifiers_only());
        self.watched.buttons.set(self.tracker.buttons());
        if let Some(hook) = &self.hook {
            hook.sync_mouse();
        }
        Ok(outcomes)
    }

    fn add(
        &mut self,
        binding: &Binding,
        bound: &mut Vec<Bound>,
    ) -> std::result::Result<(), ErrorCode> {
        let shortcut = &binding.shortcut;
        let vk = match keys::lookup(&shortcut.key) {
            Some(Code::Key(vk)) => vk,
            Some(Code::Scan(scan)) => system::key_at(scan),
            None => 0,
        };
        if vk == 0 && !shortcut.is_modifier_pair() {
            return Err(ErrorCode::ShortcutUnsupported);
        }
        if bound
            .iter()
            .any(|b| b.vk == vk && b.modifiers == shortcut.modifiers)
        {
            return Err(ErrorCode::ShortcutTaken);
        }
        let listen_only = keys::listen_only(shortcut);
        if !listen_only {
            if takes_a_character(&shortcut.modifiers, vk) {
                return Err(ErrorCode::ShortcutUnsupported);
            }
            let id = self.claims.len() as i32 + 1;
            self.claims.push(Claim::new(id, &shortcut.modifiers, vk)?);
        }
        bound.push(Bound {
            id: binding.id,
            vk,
            modifiers: shortcut.modifiers.clone(),
            listen_only,
            modifiers_only: shortcut.is_modifiers_only(),
        });
        Ok(())
    }
}

/// Windows reads `Ctrl`+`Alt` as `AltGr`, so such a shortcut can take a character away.
fn takes_a_character(modifiers: &[Modifier], vk: u16) -> bool {
    let has = |m| modifiers.contains(&m);
    has(Modifier::Ctrl)
        && has(Modifier::Alt)
        && !has(Modifier::Meta)
        && system::altgr_types(vk, has(Modifier::Shift))
}
