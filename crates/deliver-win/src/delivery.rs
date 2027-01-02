//! Putting text into the window it was spoken into.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use loosetype_contracts::{
    AppKind, CopyReason, DeliverMode, Delivery, ErrorCode, Known, Private, Target, TextDelivery,
    limits, paste::prepare,
};
use windows::Win32::UI::WindowsAndMessaging::IsWindow;

use crate::apps::{is_chromium, paste_chord};
use crate::clipboard::{Audience, Clipboard, Old};
use crate::keys;
use crate::probe::{Front, WindowsProbe, class_name};
use crate::proof::{Tail, occurrences, occurrences_on_screen};
use crate::receipt::{App, others_read, settled};
use crate::text::{clipboard_units, strokes};
use crate::uia::Shown;

/// How long the user may keep a modifier down before we give up on sending keys.
const MODIFIER_WAIT: Duration = Duration::from_secs(5);
/// There is time here to wait longer for the field than a snapshot does.
const FIELD_WAIT: Duration = Duration::from_millis(400);
/// The look at the field before sending delays the text, so a slow app goes without that proof.
const BEFORE_WAIT: Duration = Duration::from_millis(150);
/// Characters read before the caret on top of the length of the text.
const SPARE: usize = 16;
/// Read further back when what stands before the caret only repeats the text.
const FURTHER: usize = 10_000;
/// Early readers of the clipboard show themselves in this time.
const SETTLE: Duration = Duration::from_millis(50);
/// A remote desktop copies the clipboard late.
const REMOTE_SYNC: Duration = Duration::from_millis(1_000);
/// A window that closed can no longer read the clipboard.
const CLOSED_GRACE: Duration = Duration::from_millis(500);
const TYPE_PAUSE: Duration = Duration::from_millis(5);
const READ_BACK_WAIT: Duration = Duration::from_millis(1_000);
const LOOK_AGAIN: Duration = Duration::from_millis(50);
/// Once no receipt can come any more, only the field is left to look at.
const AFTER_OTHER_READER: Duration = Duration::from_millis(1_500);

#[derive(Default)]
pub struct WindowsDelivery {
    probe: WindowsProbe,
    one_at_a_time: Mutex<()>,
}

/// Waits for the user's modifiers to come up, no later than `MODIFIER_WAIT` after `began`.
fn modifiers_released(clipboard: &Clipboard, began: Instant) -> bool {
    while keys::modifiers_down() {
        if began.elapsed() >= MODIFIER_WAIT {
            return false;
        }
        clipboard.pump(Duration::from_millis(10));
    }
    true
}

/// What the field showed before anything was sent.
enum Before {
    Tail(Private<Tail>),
    /// How often the text stood in the field's value.
    Value(usize),
    /// How often it stood on the terminal screen.
    Screen(usize),
}

/// One delivery: the clipboard, the text ready for the app and who may see it.
struct Job<'a> {
    clipboard: Clipboard,
    text: Private<String>,
    to: &'a Target,
    audience: Audience,
    began: Instant,
}

impl Job<'_> {
    fn copy(&self, reason: CopyReason) -> Delivery {
        self.leave_on_clipboard(Delivery::CopiedOnly { reason })
    }

    /// For results that promise the text is on the clipboard.
    fn leave_on_clipboard(&self, result: Delivery) -> Delivery {
        let units = clipboard_units(self.text.expose());
        if self.clipboard.put(&units, self.audience) {
            result
        } else {
            Delivery::Failed {
                code: ErrorCode::ClipboardUnavailable,
            }
        }
    }
}

impl WindowsDelivery {
    /// `None` when the field cannot be read well or soon enough to prove anything.
    fn before(&self, job: &Job<'_>) -> Option<Before> {
        let text = job.text.expose();
        let automation = &self.probe.automation;
        let began = Instant::now();
        if job.to.kind == AppKind::Terminal {
            let screen = automation.visible_text(BEFORE_WAIT)?;
            let count = occurrences_on_screen(screen.expose(), text);
            return Some(Before::Screen(count));
        }
        let spare = text.encode_utf16().count() + SPARE;
        for characters in [spare, spare + FURTHER] {
            let wait = BEFORE_WAIT.saturating_sub(began.elapsed());
            match automation.before_caret(characters as i32, wait)? {
                Shown::Value(value) => {
                    return Some(Before::Value(occurrences(value.expose(), text)));
                }
                Shown::BeforeCaret(tail) if tail.expose().can_tell(text) => {
                    return Some(Before::Tail(tail));
                }
                Shown::BeforeCaret(_) => {}
            }
        }
        None
    }

    /// Whether the field now shows the text where it did not before.
    fn arrived(&self, job: &Job<'_>, before: &Before) -> bool {
        let text = job.text.expose();
        let automation = &self.probe.automation;
        match before {
            Before::Screen(count) => automation
                .visible_text(FIELD_WAIT)
                .is_some_and(|now| occurrences_on_screen(now.expose(), text) > *count),
            Before::Value(count) => matches!(
                automation.before_caret(0, FIELD_WAIT),
                Some(Shown::Value(now)) if occurrences(now.expose(), text) > *count
            ),
            Before::Tail(tail) => {
                let tail = tail.expose();
                // Room for the line ends that a field writes as two characters.
                let characters = tail.text.encode_utf16().count() + 2 * text.len() + SPARE;
                matches!(
                    automation.before_caret(characters as i32, FIELD_WAIT),
                    Some(Shown::BeforeCaret(now)) if tail.is_followed(&now.expose().text, text)
                )
            }
        }
    }

    /// Waits for proof that the app took the pasted text. The field is the best witness; a read
    /// of the clipboard counts only when it was the app's own.
    fn proof(
        &self,
        job: &Job<'_>,
        front: Front,
        app: App,
        sent: Instant,
        before: Option<&Before>,
    ) -> Delivery {
        let quiet = Duration::from_millis(limits::CLIPBOARD_QUIET_MS.into());
        let mut longest = Duration::from_millis(limits::CLIPBOARD_MAX_MS.into());
        let mut looked = sent;
        loop {
            job.clipboard.pump(Duration::from_millis(10));
            let reads = job.clipboard.reads();
            // Only once the text is handed over: until then the app may be waiting for us, and we
            // must not be waiting for it.
            if let Some(before) = before
                && !reads.is_empty()
                && looked.elapsed() >= LOOK_AGAIN
            {
                if self.arrived(job, before) {
                    return Delivery::Verified;
                }
                looked = Instant::now();
            }
            if others_read(sent, &reads, app) {
                longest = AFTER_OTHER_READER;
            }
            if let Some(read) = settled(sent, Instant::now(), &reads, app, quiet, longest) {
                return if read {
                    Delivery::Read
                } else {
                    Delivery::SentUnconfirmed
                };
            }
            // SAFETY: only asks whether the handle still names a window.
            let open = unsafe { IsWindow(Some(front.window)) }.as_bool();
            if !open && sent.elapsed() >= CLOSED_GRACE && !reads.iter().any(|(at, _)| *at >= sent) {
                return Delivery::SentUnconfirmed;
            }
        }
    }

    fn paste(&self, job: &Job<'_>, class: &str) -> Delivery {
        let unavailable = Delivery::Failed {
            code: ErrorCode::ClipboardUnavailable,
        };
        let remote = job.audience == Audience::RemoteDesktop;
        // The old content is not put back behind a remote desktop, which may fetch ours late.
        let saved = if remote {
            None
        } else {
            match job.clipboard.save() {
                Some(Old::All(saved)) => Some(saved),
                Some(Old::TooMuch) => return self.type_out(job),
                None => return unavailable,
            }
        };
        let before = if remote { None } else { self.before(job) };
        let into_chromium_field = !remote
            && is_chromium(class)
            && self.probe.automation.focused(BEFORE_WAIT).editable == Some(true);
        let units = clipboard_units(job.text.expose());
        let publish = || {
            if remote {
                job.clipboard.put(&units, job.audience)
            } else {
                job.clipboard.promise(units.clone(), job.audience)
            }
        };
        if !publish() {
            return unavailable;
        }
        job.clipboard
            .pump(if remote { REMOTE_SYNC } else { SETTLE });
        // Another program may have taken the clipboard; our paste would then paste its content.
        if !job.clipboard.is_ours() && !(publish() && job.clipboard.is_ours()) {
            return unavailable;
        }
        // The user may have taken up a modifier since the first look.
        if !modifiers_released(&job.clipboard, job.began) {
            return job.copy(CopyReason::NoAccess);
        }
        let Some(front) = Front::now().filter(|front| Some(front.id()) == job.to.window) else {
            return job.copy(CopyReason::WindowChanged);
        };
        // A request that is already waiting was made before the keys, and must count as such.
        job.clipboard.pump(Duration::ZERO);
        let sent = Instant::now();
        tracing::debug!(after = ?job.began.elapsed(), "sending the paste keys");
        let program = job.to.app_id.as_ref().map_or("", |id| id.expose());
        if !keys::paste(paste_chord(program, class)) {
            return job.copy(CopyReason::NoAccess);
        }
        if remote {
            return job.leave_on_clipboard(Delivery::SentUnconfirmed);
        }
        let app = App {
            process: front.process,
            reads_unnamed: into_chromium_field,
        };
        let result = self.proof(job, front, app, sent, before.as_ref());
        let readers: Vec<_> = job
            .clipboard
            .reads()
            .iter()
            .map(|(at, by)| (*at >= sent, *by))
            .collect();
        tracing::debug!(app = front.process, ?readers, ?result, "pasted");
        if result == Delivery::SentUnconfirmed {
            // What another program has copied since is newer than our text and stays.
            return if job.clipboard.is_ours() {
                job.leave_on_clipboard(result)
            } else {
                result
            };
        }
        if let Some(saved) = saved
            && !job.clipboard.restore(&saved)
        {
            tracing::warn!("the old clipboard was not put back");
        }
        result
    }

    fn type_out(&self, job: &Job<'_>) -> Delivery {
        let before = self.before(job);
        tracing::debug!(after = ?job.began.elapsed(), "typing");
        for (index, group) in strokes(job.text.expose()).iter().enumerate() {
            let reason = if !Front::is_still(job.to) {
                Some(CopyReason::WindowChanged)
            } else if keys::modifiers_down() || !keys::type_strokes(group) {
                // A held modifier would turn letters into shortcuts.
                Some(CopyReason::NoAccess)
            } else {
                None
            };
            match reason {
                Some(reason) if index == 0 => return job.copy(reason),
                Some(_) => return job.leave_on_clipboard(Delivery::SentUnconfirmed),
                None => job.clipboard.pump(TYPE_PAUSE),
            }
        }
        if let Some(before) = before {
            let began = Instant::now();
            while began.elapsed() < READ_BACK_WAIT && Front::is_still(job.to) {
                if self.arrived(job, &before) {
                    return Delivery::Verified;
                }
                job.clipboard.pump(Duration::from_millis(50));
            }
        }
        job.leave_on_clipboard(Delivery::SentUnconfirmed)
    }
}

impl TextDelivery for WindowsDelivery {
    fn deliver(&self, text: &Private<String>, to: &Target, mode: DeliverMode) -> Delivery {
        let _turn = self
            .one_at_a_time
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(clipboard) = Clipboard::new() else {
            return Delivery::Failed {
                code: ErrorCode::ClipboardUnavailable,
            };
        };
        let began = Instant::now();
        let modifiers_held =
            !matches!(mode, DeliverMode::CopyOnly { .. }) && !modifiers_released(&clipboard, began);
        // Looked at after the wait: this is the last moment before anything is sent.
        let (front, now) = self.probe.look(FIELD_WAIT);
        let terminal = now.kind == AppKind::Terminal || to.kind == AppKind::Terminal;
        let text = Private::new(prepare(text.expose(), terminal));
        if text.expose().is_empty() {
            return Delivery::Failed {
                code: ErrorCode::InvalidInput,
            };
        }
        let job = Job {
            clipboard,
            text,
            to,
            audience: if now.kind == AppKind::RemoteDesktop {
                Audience::RemoteDesktop
            } else {
                Audience::ThisComputer
            },
            began,
        };
        if let DeliverMode::CopyOnly { reason } = mode {
            return job.copy(reason);
        }
        if now.window.is_none() || now.window != to.window {
            return job.copy(CopyReason::WindowChanged);
        }
        if now.password == Known::Yes {
            return job.copy(CopyReason::PasswordField);
        }
        if now.elevated {
            return job.copy(CopyReason::AdministratorWindow);
        }
        if modifiers_held {
            return job.copy(CopyReason::NoAccess);
        }
        match (mode, front) {
            (DeliverMode::Type, _) => self.type_out(&job),
            (_, Some(front)) => self.paste(&job, &class_name(front.window)),
            (_, None) => job.copy(CopyReason::WindowChanged),
        }
    }

    fn press_enter(&self, to: &Target) -> bool {
        let _turn = self
            .one_at_a_time
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (_, now) = self.probe.look(FIELD_WAIT);
        now.window.is_some()
            && now.window == to.window
            && now.field.is_some()
            && now.field == to.field
            && now.password != Known::Yes
            && !now.elevated
            && Front::is_still(to)
            && !keys::modifiers_down()
            && keys::enter()
    }
}

#[cfg(test)]
mod tests;
