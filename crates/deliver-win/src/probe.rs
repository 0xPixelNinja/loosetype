//! Which window and field have focus.

use std::collections::HashMap;
use std::sync::{Mutex, Once, PoisonError};
use std::thread;
use std::time::Duration;

use loosetype_contracts::{AppKind, Known, Private, SameTarget, Target, TargetProbe};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GWL_STYLE, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowLongW,
    GetWindowThreadProcessId,
};

use crate::apps::{self, Kind};
use crate::field::{has_password_style, keeps_line_breaks};
use crate::process;
use crate::uia::Automation;

/// Leaves room within the 50 ms that `snapshot` may take.
const SNAPSHOT_WAIT: Duration = Duration::from_millis(35);

/// The window in front right now.
#[derive(Clone, Copy)]
pub struct Front {
    pub window: HWND,
    pub process: u32,
    thread: u32,
}

impl Front {
    pub fn now() -> Option<Self> {
        // SAFETY: no arguments; a null window is handled.
        let window = unsafe { GetForegroundWindow() };
        if window.is_invalid() {
            return None;
        }
        let mut process = 0;
        // SAFETY: `process` is a valid place for the result.
        let thread = unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
        (thread != 0).then_some(Self {
            window,
            process,
            thread,
        })
    }

    /// Window handles are reused, so the program is part of the identity.
    pub fn id(self) -> u64 {
        u64::from(self.process) << 32 | u64::from(self.window.0 as usize as u32)
    }

    pub fn is_still(target: &Target) -> bool {
        Self::now().is_some_and(|front| Some(front.id()) == target.window)
    }
}

pub fn class_name(window: HWND) -> String {
    let mut name = [0_u16; 128];
    // SAFETY: the call writes at most the length of the slice.
    let length = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..length.max(0) as usize])
}

/// The class and style of the focused window. Windows answers itself and never waits for the
/// other app.
fn focused_window(thread: u32) -> Option<(String, i32)> {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` has its size set.
    if unsafe { GetGUIThreadInfo(thread, &mut info) }.is_err() || info.hwndFocus.is_invalid() {
        return None;
    }
    // SAFETY: reads a stored value of a window; a closed window gives zero.
    let style = unsafe { GetWindowLongW(info.hwndFocus, GWL_STYLE) };
    Some((class_name(info.hwndFocus), style))
}

/// How often to look for a new window to ask early.
const WAKE_PAUSE: Duration = Duration::from_millis(250);

/// Asks each such program once, as soon as it is in front and before the user reaches a password
/// field in it. One thread for the whole run.
fn wake_late_programs() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        thread::spawn(|| {
            let automation = Automation::default();
            let mut asked = Vec::new();
            loop {
                thread::sleep(WAKE_PAUSE);
                if let Some(front) = Front::now()
                    && !asked.contains(&front.process)
                    && apps::follows_focus_only_when_asked(&class_name(front.window))
                {
                    automation.focused(Duration::from_secs(1));
                    asked.push(front.process);
                }
            }
        });
    });
}

pub struct WindowsProbe {
    pub(crate) automation: Automation,
    /// By path. The session asks four times a second.
    names: Mutex<HashMap<String, String>>,
}

impl Default for WindowsProbe {
    fn default() -> Self {
        wake_late_programs();
        Self {
            automation: Automation::default(),
            names: Mutex::default(),
        }
    }
}

impl WindowsProbe {
    /// The program's description, or else its file name.
    fn name(&self, path: &str) -> String {
        let mut names = self.names.lock().unwrap_or_else(PoisonError::into_inner);
        names
            .entry(path.to_owned())
            .or_insert_with(|| {
                process::description(path).unwrap_or_else(|| apps::stem(path).to_owned())
            })
            .clone()
    }

    /// The window in front and what is known about it, waiting at most `wait` for its field.
    pub(crate) fn look(&self, wait: Duration) -> (Option<Front>, Target) {
        let Some(front) = Front::now() else {
            return (None, Target::default());
        };
        let program = process::inspect(front.process);
        let class = class_name(front.window);
        let path = program.path.as_deref().unwrap_or_default();
        let field = self.automation.focused(wait);
        let focused = focused_window(front.thread);
        let focused = focused.as_ref();
        let password = if focused.is_some_and(|(class, style)| has_password_style(class, *style)) {
            Known::Yes
        } else {
            known(field.password)
        };
        let file = path.rsplit('\\').next().filter(|name| !name.is_empty());
        let target = Target {
            app_id: file.map(|name| Private::new(name.to_owned())),
            app_name: file.map(|_| Private::new(self.name(path))),
            window: Some(front.id()),
            field: field.id,
            kind: match apps::kind(path, &class) {
                Kind::Normal => AppKind::Normal,
                Kind::Terminal => AppKind::Terminal,
                Kind::RemoteDesktop => AppKind::RemoteDesktop,
                Kind::PasswordManager => AppKind::PasswordManager,
            },
            elevated: program.elevated,
            password,
            editable: known(field.editable),
            multiline: known(focused.and_then(|(class, style)| keeps_line_breaks(class, *style))),
        };
        (Some(front), target)
    }
}

fn known(answer: Option<bool>) -> Known {
    match answer {
        Some(true) => Known::Yes,
        Some(false) => Known::No,
        None => Known::Unknown,
    }
}

impl TargetProbe for WindowsProbe {
    fn snapshot(&self) -> Target {
        self.look(SNAPSHOT_WAIT).1
    }

    fn is_same(&self, target: &Target) -> SameTarget {
        match (Front::now(), target.window) {
            (Some(front), Some(then)) if front.id() == then => SameTarget::Same,
            (Some(_), Some(_)) => SameTarget::Changed,
            _ => SameTarget::Unknown,
        }
    }
}
