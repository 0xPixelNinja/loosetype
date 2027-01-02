//! Notes when the key goes up and when the text in the field in front grows.

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_RCONTROL};
use windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, SMTO_ABORTIFHUNG,
    SendMessageTimeoutW, WM_GETTEXTLENGTH,
};

#[derive(Clone)]
pub struct Log {
    began: Instant,
    lines: Arc<Mutex<Vec<String>>>,
}

impl Log {
    pub fn start() -> Self {
        let log = Self {
            began: Instant::now(),
            lines: Arc::default(),
        };
        let watched = log.clone();
        thread::spawn(move || watched.watch());
        log
    }

    pub fn note(&self, text: &str) {
        let line = format!("{} {text}", self.began.elapsed().as_millis());
        if let Ok(mut lines) = self.lines.lock() {
            lines.push(line);
        }
    }

    pub fn take(&self) -> Vec<String> {
        self.lines
            .lock()
            .map(|mut lines| std::mem::take(&mut *lines))
            .unwrap_or_default()
    }

    fn watch(&self) {
        let (mut down, mut field) = (false, (0, 0));
        loop {
            thread::sleep(Duration::from_millis(5));
            // SAFETY: takes a number and returns a number.
            let now = unsafe { GetAsyncKeyState(VK_RCONTROL.0.into()) } < 0;
            if now != down {
                down = now;
                self.note(if now { "key down" } else { "key up" });
            }
            let (window, length) = text_length();
            if (window, length) != field {
                if window == field.0 {
                    self.note(&format!("text length {length}"));
                }
                field = (window, length);
            }
        }
    }
}

/// The field with the focus and how much is in it, for the classic Windows text boxes.
fn text_length() -> (isize, usize) {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    let mut length = 0;
    // SAFETY: the structure says how long it is, and a window that is gone gives an error.
    unsafe {
        if GetGUIThreadInfo(0, &mut info).is_err() {
            return (0, 0);
        }
        SendMessageTimeoutW(
            info.hwndFocus,
            WM_GETTEXTLENGTH,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            50,
            Some(&mut length),
        );
    }
    (info.hwndFocus.0 as isize, length)
}

/// The class of the window in front.
pub fn in_front() -> String {
    let mut class = [0_u16; 64];
    // SAFETY: the buffer is passed with its length.
    let length = unsafe {
        let window: HWND = GetForegroundWindow();
        GetClassNameW(window, &mut class)
    };
    String::from_utf16_lossy(&class[..length.max(0) as usize])
}
