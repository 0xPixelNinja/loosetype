//! Putting text into the window it was spoken into.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use loosetype_contracts::{
    AppKind, CopyReason, DeliverMode, Delivery, ErrorCode, Private, SameTarget, Target,
    TargetProbe, TextDelivery, limits, paste::prepare,
};
use objc2::MainThreadMarker;
use objc2::rc::autoreleasepool;
use objc2_app_kit::NSPasteboard;
use objc2_core_graphics::CGPreflightPostEventAccess;

use crate::clipboard::{self, Old, Reads};
use crate::closing::Closing;
use crate::main_thread::{self, OnMain};
use crate::policy::Unsaved;
use crate::probe::{MacProbe, app_in_front};
use crate::text::{is_shown, strokes};
use crate::{keys, policy, receipt};

/// How long the user may keep a modifier down before we give up on sending keys.
const MODIFIER_WAIT: Duration = Duration::from_secs(5);
/// Early readers of the clipboard show themselves in this time.
const SETTLE: Duration = Duration::from_millis(50);
/// A remote desktop copies the clipboard late.
const REMOTE_SYNC: Duration = Duration::from_millis(1_000);
const TYPE_PAUSE: Duration = Duration::from_millis(5);
/// How long a field may take to show what was typed.
const SHOWN_WAIT: Duration = Duration::from_secs(1);
/// UTF-16 units that an app may add while one types.
const SPARE: usize = 16;
const LOOK_AGAIN: Duration = Duration::from_millis(10);

pub struct MacDelivery {
    on_main: OnMain,
    closing: Closing,
    /// Clearing and writing the clipboard are separate steps that must not mix.
    one_at_a_time: Mutex<()>,
}

/// The app and window in front, looked at now.
fn look(to: &Target) -> (Target, SameTarget) {
    (MacProbe.snapshot(), MacProbe.is_same(to))
}

fn change_count() -> isize {
    NSPasteboard::generalPasteboard().changeCount()
}

fn unavailable() -> Delivery {
    Delivery::Failed {
        code: ErrorCode::ClipboardUnavailable,
    }
}

/// One delivery: the text ready for the app and where it was spoken.
struct Job<'a> {
    text: Private<String>,
    to: &'a Target,
    began: Instant,
    closing: &'a Closing,
}

impl Job<'_> {
    fn copy(&self, reason: CopyReason) -> Delivery {
        self.leave_on_clipboard(Delivery::CopiedOnly { reason })
    }

    /// For results that promise the text is on the clipboard.
    fn leave_on_clipboard(&self, result: Delivery) -> Delivery {
        if clipboard::copy(&NSPasteboard::generalPasteboard(), self.text.expose()) {
            result
        } else {
            unavailable()
        }
    }

    /// Why keys may not be sent at this moment.
    fn stop(&self) -> Option<CopyReason> {
        if self.closing.begun() {
            return Some(CopyReason::Requested);
        }
        let (now, same) = look(self.to);
        policy::refusal(
            DeliverMode::Paste,
            same,
            now.password,
            keys::modifiers_down(),
            CGPreflightPostEventAccess(),
        )
    }
}

impl MacDelivery {
    /// `on_main` runs work on the main thread, which offering the text and reading the keyboard
    /// layout require. `deliver` only waits for it and never keeps it busy.
    pub fn new(on_main: impl Fn(Box<dyn FnOnce() + Send>) + Send + Sync + 'static) -> Self {
        Self {
            on_main: Box::new(on_main),
            closing: Closing::default(),
            one_at_a_time: Mutex::default(),
        }
    }

    /// To be called on the main thread before it waits for the last delivery. That delivery then
    /// sends nothing more and leaves the clipboard with real content: the old one if the paste was
    /// taken, otherwise the text.
    pub fn quit(&self) {
        self.closing.begin();
    }

    /// Waits for the user's modifiers to come up, no later than `MODIFIER_WAIT` after `began`.
    fn modifiers_released(&self, began: Instant) -> bool {
        while keys::modifiers_down() {
            if began.elapsed() >= MODIFIER_WAIT || self.closing.begun() {
                return false;
            }
            self.closing.pause(LOOK_AGAIN);
        }
        true
    }

    /// The change count of the offered content, and where its read will show.
    fn offer(&self, text: &Private<String>) -> Option<(isize, Reads)> {
        let reads = Reads::default();
        let (text, read) = (Private::new(text.expose().clone()), Arc::clone(&reads));
        let change = main_thread::run(&self.on_main, &self.closing, move || {
            let pasteboard = NSPasteboard::generalPasteboard();
            clipboard::offer(&pasteboard, text, read).then(|| pasteboard.changeCount())
        })??;
        Some((change, reads))
    }

    fn paste(&self, job: &Job<'_>, remote: bool) -> Delivery {
        // The old content is not put back behind a remote desktop, which may fetch ours late.
        let saved = if remote {
            None
        } else {
            match clipboard::save(&NSPasteboard::generalPasteboard()) {
                Old::All(saved) => Some(saved),
                old => {
                    let start = app_in_front().and_then(|app| app.caret());
                    let forbidden = matches!(old, Old::Unreadable);
                    match (policy::unsaved(forbidden, start.is_some()), start) {
                        (Unsaved::Type, Some(start)) => return self.type_and_check(job, start),
                        (Unsaved::Paste, _) => None,
                        _ => return unavailable(),
                    }
                }
            }
        };
        // A remote desktop is given the text itself, which it can pass on at any time.
        let publish = || {
            if remote {
                clipboard::copy(&NSPasteboard::generalPasteboard(), job.text.expose())
                    .then(|| (change_count(), Reads::default()))
            } else {
                self.offer(&job.text)
            }
        };
        let wait = if remote { REMOTE_SYNC } else { SETTLE };
        let not_published = || {
            if self.closing.begun() {
                job.copy(CopyReason::Requested)
            } else {
                unavailable()
            }
        };
        let Some(mut offered) = publish() else {
            return not_published();
        };
        self.closing.pause(wait);
        // Another program may have taken the clipboard; our paste would then paste its content.
        if change_count() != offered.0 {
            let Some(again) = publish() else {
                return not_published();
            };
            offered = again;
        }
        let (change, reads) = offered;
        // The user may have taken up a modifier since the first look.
        self.modifiers_released(job.began);
        let key = main_thread::run(&self.on_main, &self.closing, keys::paste_key);
        if let Some(reason) = job.stop() {
            return job.copy(reason);
        }
        let Some(key) = key else {
            return job.copy(CopyReason::NoAccess);
        };
        if change_count() != change {
            return unavailable();
        }
        let sent = Instant::now();
        tracing::debug!(after = ?job.began.elapsed(), "sending the paste keys");
        if !keys::paste(key) {
            return job.copy(CopyReason::NoAccess);
        }
        if remote {
            return job.leave_on_clipboard(Delivery::SentUnconfirmed);
        }
        let quiet = Duration::from_millis(limits::CLIPBOARD_QUIET_MS.into());
        let longest = Duration::from_millis(limits::CLIPBOARD_MAX_MS.into());
        let read = loop {
            self.closing.pause(LOOK_AGAIN);
            let closing = self.closing.begun();
            let first = *reads.lock().unwrap_or_else(PoisonError::into_inner);
            let now = Instant::now();
            if let Some(read) = receipt::settled(sent, now, first, quiet, longest, closing) {
                break read;
            }
        };
        let result = if read {
            Delivery::Read
        } else {
            Delivery::SentUnconfirmed
        };
        tracing::debug!(?result, "pasted");
        // What another program has copied since is newer than our text and stays.
        if change_count() != change {
            return result;
        }
        match saved {
            Some(saved) if read => {
                if !clipboard::restore(&NSPasteboard::generalPasteboard(), &saved) {
                    tracing::warn!("the old clipboard was not put back");
                }
                result
            }
            // No offer outlives the delivery.
            _ => job.leave_on_clipboard(result),
        }
    }

    /// Why the typing ended early, if so, and how many strokes had been sent.
    fn type_keys(&self, job: &Job<'_>) -> Option<(usize, CopyReason)> {
        tracing::debug!(after = ?job.began.elapsed(), "typing");
        for (sent, stroke) in strokes(job.text.expose()).iter().enumerate() {
            let reason = job
                .stop()
                .or_else(|| (!keys::type_stroke(stroke)).then_some(CopyReason::NoAccess));
            if let Some(reason) = reason {
                return Some((sent, reason));
            }
            self.closing.pause(TYPE_PAUSE);
        }
        None
    }

    fn type_out(&self, job: &Job<'_>) -> Delivery {
        match self.type_keys(job) {
            Some((0, reason)) => job.copy(reason),
            _ => job.leave_on_clipboard(Delivery::SentUnconfirmed),
        }
    }

    /// Types and never touches the clipboard. Unless the field then shows the text from `start` on,
    /// the result sends the user to history.
    fn type_and_check(&self, job: &Job<'_>, start: usize) -> Delivery {
        if self.type_keys(job).is_some() {
            return unavailable();
        }
        let text = job.text.expose();
        let most = text.encode_utf16().count() + SPARE;
        let typed = Instant::now();
        while typed.elapsed() < SHOWN_WAIT && MacProbe.is_same(job.to) == SameTarget::Same {
            let shown = app_in_front().and_then(|app| app.text_since(start, most));
            if shown.is_some_and(|shown| is_shown(&shown, text)) {
                return Delivery::Verified;
            }
            if self.closing.begun() {
                break;
            }
            self.closing.pause(LOOK_AGAIN);
        }
        unavailable()
    }
}

impl TextDelivery for MacDelivery {
    fn deliver(&self, text: &Private<String>, to: &Target, mode: DeliverMode) -> Delivery {
        let _turn = self
            .one_at_a_time
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        autoreleasepool(|_| {
            let began = Instant::now();
            let mode = match mode {
                DeliverMode::Paste | DeliverMode::Type if self.closing.begun() => {
                    DeliverMode::CopyOnly {
                        reason: CopyReason::Requested,
                    }
                }
                // On the main thread the offered text could never be asked for.
                DeliverMode::Paste | DeliverMode::Type if MainThreadMarker::new().is_some() => {
                    DeliverMode::CopyOnly {
                        reason: CopyReason::NoAccess,
                    }
                }
                mode => mode,
            };
            let modifiers_held =
                !matches!(mode, DeliverMode::CopyOnly { .. }) && !self.modifiers_released(began);
            // Looked at after the wait.
            let (now, same) = look(to);
            let terminal = now.kind == AppKind::Terminal || to.kind == AppKind::Terminal;
            let text = Private::new(prepare(text.expose(), terminal));
            if text.expose().is_empty() {
                return Delivery::Failed {
                    code: ErrorCode::InvalidInput,
                };
            }
            let job = Job {
                text,
                to,
                began,
                closing: &self.closing,
            };
            let may_send = CGPreflightPostEventAccess();
            if let Some(reason) =
                policy::refusal(mode, same, now.password, modifiers_held, may_send)
            {
                return job.copy(reason);
            }
            let result = if mode == DeliverMode::Type {
                self.type_out(&job)
            } else {
                self.paste(&job, now.kind == AppKind::RemoteDesktop)
            };
            // Nothing else holds the text once the clipboard has been replaced.
            (self.on_main)(Box::new(clipboard::withdraw));
            result
        })
    }

    fn press_enter(&self, to: &Target) -> bool {
        let _turn = self
            .one_at_a_time
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        autoreleasepool(|_| {
            let (now, same) = look(to);
            !self.closing.begun()
                && now.field.is_some()
                && now.field == to.field
                && policy::refusal(
                    DeliverMode::Paste,
                    same,
                    now.password,
                    keys::modifiers_down(),
                    CGPreflightPostEventAccess(),
                )
                .is_none()
                && keys::enter()
        })
    }
}
