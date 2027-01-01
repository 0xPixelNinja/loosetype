//! Real controls in windows of this process. The desktop runs add other apps.

use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use loosetype_contracts::Private;
use loosetype_testkit::{LogCapture, MARKER, assert_unmarked};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use super::*;
use crate::uia::Uia;

// RichEdit offers its text through UI Automation; the plain edit control does not.
windows::core::link!("kernel32.dll" "system" fn LoadLibraryW(name: PCWSTR) -> *const core::ffi::c_void);

/// A window procedure only runs while its thread takes messages, so a hang is a sleep.
fn edit_control(style: i32, text: &str, caret: usize, hang: bool) -> HWND {
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let (ready, made): (Sender<usize>, _) = channel();
    thread::spawn(move || {
        // SAFETY: the window and its messages stay on this thread; `text` outlives the call.
        unsafe {
            assert!(!LoadLibraryW(w!("Msftedit.dll")).is_null());
            let window = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("RICHEDIT50W"),
                PCWSTR(text.as_ptr()),
                WS_POPUP | WINDOW_STYLE(style as u32),
                0,
                0,
                400,
                100,
                None,
                None,
                None,
                None,
            )
            .expect("an edit control");
            const EM_SETSEL: u32 = 0x00B1;
            SendMessageW(
                window,
                EM_SETSEL,
                Some(WPARAM(caret)),
                Some(LPARAM(caret as isize)),
            );
            ready.send(window.0 as usize).expect("the test waits");
            if hang {
                thread::sleep(Duration::from_secs(60));
            }
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                DispatchMessageW(&message);
            }
        }
    });
    HWND(made.recv().expect("a window") as *mut _)
}

/// The first calls into a new window can be slower than one call is allowed to be.
fn read_window(style: i32, text: &str, caret: usize) -> ContextResult {
    let window = edit_control(style, text, caret, false).0 as usize;
    thread::spawn(move || {
        let uia = Uia::new().expect("UI Automation");
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            let result = uia.read_window(HWND(window as *mut _), until);
            if result != ContextResult::TimedOut || Instant::now() >= until {
                return result;
            }
        }
    })
    .join()
    .expect("the reading thread")
}

fn target(kind: AppKind) -> Target {
    Target {
        app_id: Some(Private::from("app.exe")),
        window: Some(1),
        kind,
        ..Target::default()
    }
}

#[test]
fn text_is_split_at_the_caret_and_never_logged() {
    let logs = LogCapture::start();
    let text = format!("{MARKER}|{MARKER}");
    let result = read_window(ES_MULTILINE, &text, MARKER.len() + 1);
    let expected = ContextResult::Text {
        before: Private::new(format!("{MARKER}|")),
        selected: Private::default(),
        after: Private::from(MARKER),
    };
    assert_eq!(result, expected);
    tracing::info!(?result);
    assert_unmarked(&logs.bytes());
}

#[test]
fn a_long_field_gives_only_what_is_near_the_caret() {
    let text = format!("{}{}", "a".repeat(2000), "b".repeat(2000));
    let ContextResult::Text { before, after, .. } = read_window(ES_MULTILINE, &text, 2000) else {
        panic!("no text");
    };
    assert_eq!(
        *before.expose(),
        "a".repeat(limits::CONTEXT_CHARS_EACH_SIDE)
    );
    assert_eq!(*after.expose(), "b".repeat(limits::CONTEXT_CHARS_EACH_SIDE));
}

#[test]
fn a_password_field_is_refused() {
    let reason = SkipReason::PasswordField;
    assert_eq!(
        read_window(ES_PASSWORD, MARKER, 3),
        ContextResult::Skipped { reason }
    );
}

#[test]
fn a_read_only_field_offers_no_text() {
    assert_eq!(
        read_window(ES_READONLY, MARKER, 3),
        ContextResult::Unavailable
    );
}

#[test]
fn a_hung_window_ends_at_the_deadline() {
    let window = edit_control(0, MARKER, 0, true).0 as usize;
    let pool = Pool::new(1, move || {
        let uia = Uia::new().expect("UI Automation");
        Box::new(move |until| uia.read_window(HWND(window as *mut _), until))
    });
    let wait = Duration::from_millis(limits::CONTEXT_DEADLINE_MS.into());
    let begun = Instant::now();
    let answer = pool.run(Instant::now() + wait, wait);
    assert!(matches!(
        answer,
        Err(Miss::Late) | Ok(ContextResult::TimedOut)
    ));
    assert!(begun.elapsed() < wait * 2);
}

#[test]
fn what_the_window_already_says_is_enough_to_skip_it() {
    let reader = WindowsContextReader::new();
    let password = Target {
        password: Known::Yes,
        ..target(AppKind::Normal)
    };
    let elevated = Target {
        elevated: true,
        ..target(AppKind::Normal)
    };
    for (window, reason) in [
        (password, SkipReason::PasswordField),
        (target(AppKind::Terminal), SkipReason::Terminal),
        (
            target(AppKind::PasswordManager),
            SkipReason::PasswordManager,
        ),
        (elevated, SkipReason::NoAccess),
    ] {
        let begun = Instant::now();
        assert_eq!(reader.read(&window, 150), ContextResult::Skipped { reason });
        assert!(begun.elapsed() < Duration::from_millis(5));
    }
    assert_eq!(
        reader.read(&Target::default(), 150),
        ContextResult::Unavailable
    );
}
