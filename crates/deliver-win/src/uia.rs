//! UI Automation on its own thread, because a call into a hung app does not return in time.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::ptr;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use loosetype_contracts::Private;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::System::Ole::SafeArrayDestroy;
use windows::Win32::UI::Accessibility::*;
use windows::core::Interface;

use crate::field::{Control, editable};
use crate::proof::Tail;

/// How long one call may wait for the other app.
const CALL_TIMEOUT_MS: u32 = 500;
/// A thread that has been busy this long is left behind and another one started.
const STUCK: Duration = Duration::from_millis(500);
/// More of a document than this is not read back.
const MOST_CHARACTERS: i32 = 200_000;

const TEXT: [UIA_CONTROLTYPE_ID; 2] = [UIA_EditControlTypeId, UIA_DocumentControlTypeId];
const INERT: [UIA_CONTROLTYPE_ID; 9] = [
    UIA_ButtonControlTypeId,
    UIA_CheckBoxControlTypeId,
    UIA_RadioButtonControlTypeId,
    UIA_ListControlTypeId,
    UIA_ListItemControlTypeId,
    UIA_TreeItemControlTypeId,
    UIA_MenuItemControlTypeId,
    UIA_TabItemControlTypeId,
    UIA_SliderControlTypeId,
];

#[derive(Clone, Copy, Default)]
pub struct Focused {
    /// A hash of the element's runtime id, which no other element on the desktop has.
    pub id: Option<u64>,
    pub password: Option<bool>,
    pub editable: Option<bool>,
}

/// What a focused field shows of its text.
pub enum Shown {
    BeforeCaret(Private<Tail>),
    /// A field with a value but no text ranges.
    Value(Private<String>),
}

type Job = Box<dyn FnOnce(&IUIAutomation2) + Send>;

struct Worker {
    jobs: Sender<Job>,
    busy_since: Arc<Mutex<Option<Instant>>>,
}

pub struct Automation(Mutex<Worker>);

impl Default for Automation {
    fn default() -> Self {
        let worker = Worker::start();
        // The first call is slow, and apps such as browsers only then start to describe fields.
        let _ = worker.jobs.send(Box::new(|automation| {
            focused_field(automation);
        }));
        Self(Mutex::new(worker))
    }
}

impl Automation {
    pub fn focused(&self, budget: Duration) -> Focused {
        self.run(budget, focused_field).unwrap_or_default()
    }

    /// At most `characters` before the caret of the focused field, never of a password field.
    pub fn before_caret(&self, characters: i32, budget: Duration) -> Option<Shown> {
        self.run(budget, move |automation| {
            before_caret(automation, characters)
        })
        .flatten()
    }

    /// What the focused element shows right now. A terminal's whole history can be very long.
    pub fn visible_text(&self, budget: Duration) -> Option<Private<String>> {
        self.run(budget, screen_text).flatten()
    }

    fn run<T: Send + 'static>(
        &self,
        budget: Duration,
        ask: impl FnOnce(&IUIAutomation2) -> T + Send + 'static,
    ) -> Option<T> {
        let (answer, answered) = channel();
        {
            let mut worker = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if worker.stuck() {
                *worker = Worker::start();
            }
            let job: Job = Box::new(move |automation| {
                let _ = answer.send(ask(automation));
            });
            worker.jobs.send(job).ok()?;
        }
        answered.recv_timeout(budget).ok()
    }
}

impl Worker {
    fn start() -> Self {
        let (jobs, waiting) = channel::<Job>();
        let busy_since = Arc::new(Mutex::new(None));
        let busy = busy_since.clone();
        thread::spawn(move || {
            // SAFETY: this new thread has not used COM yet.
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            // SAFETY: COM is ready on this thread, and the object stays on it.
            let Ok(automation) = (unsafe {
                CoCreateInstance::<_, IUIAutomation2>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
            }) else {
                tracing::warn!("accessibility is not available");
                return;
            };
            // SAFETY: plain setters on a live object. The defaults are up to 20 s.
            unsafe {
                let _ = automation.SetConnectionTimeout(CALL_TIMEOUT_MS);
                let _ = automation.SetTransactionTimeout(CALL_TIMEOUT_MS);
            }
            for job in waiting {
                *busy.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
                job(&automation);
                *busy.lock().unwrap_or_else(PoisonError::into_inner) = None;
            }
        });
        Self { jobs, busy_since }
    }

    fn stuck(&self) -> bool {
        self.busy_since
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some_and(|since| since.elapsed() >= STUCK)
    }
}

fn focused_field(automation: &IUIAutomation2) -> Focused {
    // SAFETY: calls on live COM objects of this thread.
    unsafe {
        let Ok(element) = automation.GetFocusedElement() else {
            return Focused::default();
        };
        let password = element.CurrentIsPassword().ok().map(|b| b.as_bool());
        let control = match element.CurrentControlType() {
            Ok(id) if TEXT.contains(&id) => Control::Text,
            Ok(id) if INERT.contains(&id) => Control::Inert,
            _ => Control::Other,
        };
        let writable = element
            .GetCurrentPattern(UIA_ValuePatternId)
            .and_then(|p| p.cast::<IUIAutomationValuePattern>())
            .and_then(|p| p.CurrentIsReadOnly())
            .ok()
            .map(|read_only| !read_only.as_bool());
        let has_text = element
            .GetCurrentPattern(UIA_TextPatternId)
            .and_then(|p| p.cast::<IUIAutomationTextPattern>())
            .is_ok();
        Focused {
            id: identity(automation, &element),
            password,
            editable: editable(control, writable, has_text),
        }
    }
}

fn identity(automation: &IUIAutomation2, element: &IUIAutomationElement) -> Option<u64> {
    // SAFETY: calls on live COM objects of this thread. Both arrays are ours to free, and the
    // numbers are read before that.
    unsafe {
        let array = element
            .GetRuntimeId()
            .ok()
            .filter(|array| !array.is_null())?;
        let mut numbers = ptr::null_mut();
        let count = automation.IntSafeArrayToNativeArray(array, &mut numbers);
        let _ = SafeArrayDestroy(array);
        let count = usize::try_from(count.ok()?).ok()?;
        if numbers.is_null() {
            return None;
        }
        let mut hasher = DefaultHasher::new();
        std::slice::from_raw_parts(numbers, count).hash(&mut hasher);
        CoTaskMemFree(Some(numbers.cast()));
        (count > 0).then(|| hasher.finish())
    }
}

fn before_caret(automation: &IUIAutomation2, characters: i32) -> Option<Shown> {
    // SAFETY: calls on live COM objects of this thread.
    unsafe {
        let element = automation.GetFocusedElement().ok()?;
        if element.CurrentIsPassword().ok()?.as_bool() {
            return None;
        }
        let tail = element
            .GetCurrentPattern(UIA_TextPatternId)
            .and_then(|p| p.cast::<IUIAutomationTextPattern>())
            .and_then(|p| p.GetSelection())
            .and_then(|selection| selection.GetElement(0))
            .and_then(|selected| tail_of(&selected, characters));
        if let Ok(tail) = tail {
            return Some(Shown::BeforeCaret(Private::new(tail)));
        }
        let value = element
            .GetCurrentPattern(UIA_ValuePatternId)
            .and_then(|p| p.cast::<IUIAutomationValuePattern>())
            .and_then(|p| p.CurrentValue())
            .ok()?;
        let value = value.iter().take(MOST_CHARACTERS as usize);
        let value: Vec<u16> = value.copied().collect();
        Some(Shown::Value(Private::new(String::from_utf16_lossy(&value))))
    }
}

/// The text that ends where the selection starts.
fn tail_of(selected: &IUIAutomationTextRange, characters: i32) -> windows::core::Result<Tail> {
    // SAFETY: calls on live COM objects of this thread.
    unsafe {
        let range = selected.Clone()?;
        range.MoveEndpointByRange(
            TextPatternRangeEndpoint_End,
            selected,
            TextPatternRangeEndpoint_Start,
        )?;
        let moved = range.MoveEndpointByUnit(
            TextPatternRangeEndpoint_Start,
            TextUnit_Character,
            -characters,
        )?;
        let text = String::from_utf16_lossy(&range.GetText(-1)?);
        Ok(Tail {
            // Half of a character may be left at the front.
            text: text.trim_start_matches('\u{fffd}').to_owned(),
            from_start: moved.unsigned_abs() < characters.unsigned_abs(),
        })
    }
}

fn screen_text(automation: &IUIAutomation2) -> Option<Private<String>> {
    // SAFETY: calls on live COM objects of this thread.
    unsafe {
        let ranges = automation
            .GetFocusedElement()
            .and_then(|element| element.GetCurrentPattern(UIA_TextPatternId))
            .and_then(|p| p.cast::<IUIAutomationTextPattern>())
            .and_then(|p| p.GetVisibleRanges())
            .ok()?;
        let mut text = String::new();
        for index in 0..ranges.Length().ok()? {
            let part = ranges
                .GetElement(index)
                .and_then(|range| range.GetText(MOST_CHARACTERS))
                .ok()?;
            text.push_str(&String::from_utf16_lossy(&part));
        }
        Some(Private::new(text))
    }
}
