//! These use the real clipboard of the machine they run on.

use std::sync::mpsc::channel;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;

use loosetype_testkit::{LogCapture, MARKER, assert_unmarked};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

use super::*;
use crate::clipboard::{Old, Saved};

fn turn() -> MutexGuard<'static, ()> {
    static CLIPBOARD: Mutex<()> = Mutex::new(());
    CLIPBOARD.lock().unwrap_or_else(PoisonError::into_inner)
}

fn clipboard() -> Clipboard {
    Clipboard::new().expect("a window for the clipboard")
}

fn saved(clipboard: &Clipboard) -> Saved {
    match clipboard.save().expect("save") {
        Old::All(saved) => saved,
        Old::TooMuch => panic!("too much to save"),
    }
}

fn units(text: &str) -> Vec<u16> {
    clipboard_units(text)
}

fn text_on(saved: &Saved) -> String {
    let (_, bytes) = saved
        .iter()
        .find(|(format, _)| *format == 13)
        .expect("text on the clipboard");
    let units: Vec<_> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .collect();
    String::from_utf16_lossy(&units)
        .trim_end_matches('\0')
        .to_owned()
}

/// Another program replaces the clipboard.
fn take_over() {
    // SAFETY: opened and closed here, without a window.
    unsafe {
        OpenClipboard(None).expect("open");
        EmptyClipboard().expect("empty");
        CloseClipboard().expect("close");
    }
}

fn nowhere() -> Target {
    Target {
        window: Some(1),
        ..Target::default()
    }
}

/// A picture of 8 MB and a format of its own.
fn large_content() -> Saved {
    // SAFETY: a static, zero-terminated name.
    let own = unsafe { RegisterClipboardFormatW(w!("LoosetypeTestFormat")) };
    let mut header = vec![0_u8; 40];
    header[..4].copy_from_slice(&40_u32.to_le_bytes());
    header[4..8].copy_from_slice(&1920_i32.to_le_bytes());
    header[8..12].copy_from_slice(&1080_i32.to_le_bytes());
    header[12..14].copy_from_slice(&1_u16.to_le_bytes());
    header[14..16].copy_from_slice(&32_u16.to_le_bytes());
    header.extend((0..1920 * 1080 * 4_u32).map(|i| (i % 251) as u8));
    vec![(8, header), (own, vec![0, 1, 2, 0, 255])]
}

#[test]
fn a_large_clipboard_comes_back_byte_for_byte() {
    let _turn = turn();
    let clipboard = clipboard();
    assert!(clipboard.put(&units("start"), Audience::ThisComputer));
    assert!(clipboard.restore(&large_content()));
    let old = saved(&clipboard);
    for (format, bytes) in large_content() {
        assert!(old.contains(&(format, bytes)), "format {format} is missing");
    }
    assert!(clipboard.promise(units("ours"), Audience::ThisComputer));
    assert!(clipboard.restore(&old));
    assert!(saved(&clipboard) == old);
}

#[test]
fn restored_content_is_kept_out_of_history_and_cloud() {
    let _turn = turn();
    let clipboard = clipboard();
    assert!(clipboard.put(&units("start"), Audience::ThisComputer));
    assert!(clipboard.restore(&large_content()));
    let restored = saved(&clipboard);
    for name in [
        w!("CanIncludeInClipboardHistory"),
        w!("CanUploadToCloudClipboard"),
        w!("ExcludeClipboardContentFromMonitorProcessing"),
    ] {
        // SAFETY: a static, zero-terminated name.
        let mark = unsafe { RegisterClipboardFormatW(name) };
        assert!(restored.contains(&(mark, vec![0; 4])));
    }
}

#[test]
fn a_clipboard_too_large_to_save_is_left_there() {
    let _turn = turn();
    let clipboard = clipboard();
    // SAFETY: static, zero-terminated names.
    let (first, second) = unsafe {
        (
            RegisterClipboardFormatW(w!("LoosetypeTestLarge1")),
            RegisterClipboardFormatW(w!("LoosetypeTestLarge2")),
        )
    };
    let content = vec![
        (first, vec![1; 140 * 1024 * 1024]),
        (second, vec![2; 140 * 1024 * 1024]),
    ];
    assert!(clipboard.put(&units("start"), Audience::ThisComputer));
    assert!(clipboard.restore(&content));
    assert!(matches!(clipboard.save(), Some(Old::TooMuch)));
    assert!(clipboard.is_ours());
}

#[test]
fn saving_slow_formats_stops_after_a_while() {
    let _turn = turn();
    let slow = SlowProgram::start();
    let clipboard = clipboard();
    let began = Instant::now();
    let old = clipboard.save();
    assert!(matches!(old, Some(Old::TooMuch)));
    assert!(began.elapsed() < Duration::from_millis(1_800));
    slow.stop();
}

#[test]
fn a_change_by_another_program_is_left_alone() {
    let _turn = turn();
    let clipboard = clipboard();
    assert!(clipboard.put(&units("ours"), Audience::ThisComputer));
    let old = saved(&clipboard);
    take_over();
    assert!(!clipboard.is_ours());
    assert!(!clipboard.restore(&old));
    assert_eq!(saved(&clipboard), Vec::new());
}

#[test]
fn a_promise_is_read_and_noticed() {
    let _turn = turn();
    let clipboard = clipboard();
    assert!(clipboard.promise(units("promised"), Audience::ThisComputer));
    assert!(clipboard.reads().is_empty());
    assert_eq!(text_on(&saved(&clipboard)), "promised");
    let readers: Vec<_> = clipboard.reads().iter().map(|(_, by)| *by).collect();
    assert_eq!(readers, [Some(std::process::id())]);
}

#[test]
fn a_reader_without_a_window_stays_unnamed() {
    let _turn = turn();
    let clipboard = clipboard();
    assert!(clipboard.promise(units("promised"), Audience::ThisComputer));
    // SAFETY: opened and closed here; the data stays owned by the clipboard.
    unsafe {
        OpenClipboard(None).expect("open");
        GetClipboardData(13).expect("text");
        CloseClipboard().expect("close");
    }
    let readers: Vec<_> = clipboard.reads().iter().map(|(_, by)| *by).collect();
    assert_eq!(readers, [None]);
}

#[test]
fn history_and_cloud_are_told_to_skip_the_text() {
    let _turn = turn();
    let clipboard = clipboard();
    let formats = |audience| {
        assert!(clipboard.put(&units("private"), audience));
        saved(&clipboard).len()
    };
    let local = formats(Audience::ThisComputer);
    assert_eq!(formats(Audience::RemoteDesktop) + 1, local);
}

#[test]
fn a_clipboard_held_by_another_program_is_reported() {
    let _turn = turn();
    let (held, is_held) = channel();
    let (release, released) = channel::<()>();
    let holder = thread::spawn(move || {
        let other = clipboard();
        // SAFETY: closed again below on the same thread.
        unsafe { OpenClipboard(None) }.expect("open");
        held.send(()).expect("send");
        let _ = released.recv();
        // SAFETY: opened above.
        unsafe { CloseClipboard() }.expect("close");
        drop(other);
    });
    is_held.recv().expect("held");
    let delivery = WindowsDelivery::default();
    let mode = DeliverMode::CopyOnly {
        reason: CopyReason::Requested,
    };
    let result = delivery.deliver(&Private::from("text"), &nowhere(), mode);
    release.send(()).expect("release");
    holder.join().expect("holder");
    assert_eq!(
        result,
        Delivery::Failed {
            code: ErrorCode::ClipboardUnavailable
        }
    );
}

#[test]
fn a_window_that_is_gone_gets_a_copy_and_nothing_is_logged() {
    let _turn = turn();
    let logs = LogCapture::start();
    let delivery = WindowsDelivery::default();
    let spoken = format!("{MARKER}\r\n\r\n");
    for mode in [DeliverMode::Paste, DeliverMode::Type] {
        let result = delivery.deliver(&Private::new(spoken.clone()), &nowhere(), mode);
        assert_eq!(
            result,
            Delivery::CopiedOnly {
                reason: CopyReason::WindowChanged
            }
        );
        assert_eq!(text_on(&saved(&clipboard())), MARKER);
    }
    assert_unmarked(&logs.bytes());
}

#[test]
fn only_line_breaks_are_nothing_to_deliver() {
    let _turn = turn();
    let result =
        WindowsDelivery::default().deliver(&Private::from("\n\n"), &nowhere(), DeliverMode::Paste);
    assert_eq!(
        result,
        Delivery::Failed {
            code: ErrorCode::InvalidInput
        }
    );
}

const SLOW_FORMATS: u32 = 10;

/// A program that makes each of its formats only when asked, and takes its time.
struct SlowProgram {
    thread: u32,
    running: thread::JoinHandle<()>,
}

unsafe extern "system" fn make_slowly(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: the memory is handed to the clipboard, which asked for this format.
    unsafe {
        if message == WM_RENDERFORMAT {
            thread::sleep(Duration::from_millis(300));
            if let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, 4) {
                let _ = SetClipboardData(wparam.0 as u32, Some(HANDLE(memory.0)));
            }
            return LRESULT(0);
        }
        DefWindowProcW(window, message, wparam, lparam)
    }
}

impl SlowProgram {
    fn start() -> Self {
        let (ready, is_ready) = channel();
        let running = thread::spawn(move || {
            let class = w!("LoosetypeSlowTest");
            // SAFETY: a window of our own class; the clipboard is closed again before the loop.
            unsafe {
                RegisterClassW(&WNDCLASSW {
                    lpfnWndProc: Some(make_slowly),
                    lpszClassName: class,
                    ..Default::default()
                });
                let window = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    class,
                    None,
                    WINDOW_STYLE(0),
                    0,
                    0,
                    0,
                    0,
                    Some(HWND_MESSAGE),
                    None,
                    None,
                    None,
                )
                .expect("window");
                OpenClipboard(Some(window)).expect("open");
                EmptyClipboard().expect("empty");
                for number in 0..SLOW_FORMATS {
                    let _ = SetClipboardData(0x0c000 + number, None);
                }
                CloseClipboard().expect("close");
                ready.send(GetCurrentThreadId()).expect("send");
                let mut message = MSG::default();
                while GetMessageW(&mut message, None, 0, 0).as_bool() {
                    DispatchMessageW(&message);
                }
                let _ = OpenClipboard(Some(window));
                let _ = EmptyClipboard();
                let _ = CloseClipboard();
                let _ = DestroyWindow(window);
            }
        });
        Self {
            thread: is_ready.recv().expect("ready"),
            running,
        }
    }

    fn stop(self) {
        // SAFETY: the thread is waiting in its message loop.
        unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) }.expect("quit");
        self.running.join().expect("join");
    }
}
