//! The clipboard: saving, promising text, noticing reads and putting the old content back.

use std::cell::RefCell;
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    DeleteEnhMetaFile, GetEnhMetaFileBits, HENHMETAFILE, SetEnhMetaFileBits,
};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use crate::receipt::Read;

/// Another program may hold the clipboard for a moment.
const OPEN_TRIES: u32 = 100;
const OPEN_PAUSE: Duration = Duration::from_millis(10);

const CLASS: PCWSTR = w!("LoosetypeClipboard");

/// Saving stops here. Some programs make every format only when asked, which takes long.
const SAVE_TIME: Duration = Duration::from_secs(1);
const SAVE_BYTES: usize = 256 * 1024 * 1024;

/// Formats as Windows numbers them, with their raw bytes.
pub type Saved = Vec<(u32, Vec<u8>)>;

pub enum Old {
    All(Saved),
    /// Too large or too slow to copy. It has to be left where it is.
    TooMuch,
}

#[derive(Default)]
struct Promise {
    text: Vec<u16>,
    reads: Vec<Read>,
}

thread_local! {
    // Windows asks the window's own thread for the text.
    static PROMISE: RefCell<Promise> = RefCell::default();
}

/// Who may see our text besides the app it is meant for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Audience {
    /// Not clipboard history, not cloud sync, not clipboard monitors.
    ThisComputer,
    /// A remote desktop must notice the text to pass it on, so monitors are not told to skip it.
    RemoteDesktop,
}

/// A hidden window that owns what we put on the clipboard. It lives for one delivery, and no
/// promise outlives it.
pub struct Clipboard {
    window: HWND,
}

impl Clipboard {
    pub fn new() -> Option<Self> {
        // SAFETY: the class and window are made from static names and our own procedure.
        let window = unsafe {
            let module = GetModuleHandleW(None).ok()?;
            // Fails when the class is already there, which is fine.
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: module.into(),
                lpszClassName: CLASS,
                ..Default::default()
            });
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                CLASS,
                PCWSTR::null(),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(module.into()),
                None,
            )
        }
        .ok()?;
        Some(Self { window })
    }

    /// Answers Windows for `time`. Reads of a promise are only noticed in here.
    pub fn pump(&self, time: Duration) {
        let began = Instant::now();
        loop {
            let mut message = MSG::default();
            // SAFETY: `message` is a valid place, and only our own window's messages are taken.
            unsafe {
                while PeekMessageW(&mut message, Some(self.window), 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
            }
            if began.elapsed() >= time {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn open(&self) -> Option<Open> {
        for _ in 0..OPEN_TRIES {
            // SAFETY: our window is alive; `Open` closes the clipboard again.
            if unsafe { OpenClipboard(Some(self.window)) }.is_ok() {
                return Some(Open);
            }
            self.pump(OPEN_PAUSE);
        }
        None
    }

    /// False after another program has replaced the content.
    pub fn is_ours(&self) -> bool {
        // SAFETY: no arguments; an error means that nobody owns it.
        unsafe { GetClipboardOwner() }.is_ok_and(|owner| owner == self.window)
    }

    /// Every format that is plain memory or a metafile. Handles such as bitmaps are rebuilt by
    /// Windows from the formats that are saved.
    pub fn save(&self) -> Option<Old> {
        let _open = self.open()?;
        let mut saved = Vec::new();
        let mut format = 0;
        let mut size = 0;
        let began = Instant::now();
        loop {
            // SAFETY: the clipboard is open.
            format = unsafe { EnumClipboardFormats(format) };
            if format == 0 {
                return Some(Old::All(saved));
            }
            if let Some(bytes) = read(format) {
                size += bytes.len();
                saved.push((format, bytes));
            }
            if size > SAVE_BYTES || began.elapsed() >= SAVE_TIME {
                return Some(Old::TooMuch);
            }
        }
    }

    /// Puts `saved` back, unless another program has changed the clipboard in the meantime.
    pub fn restore(&self, saved: &Saved) -> bool {
        let Some(_open) = self.open() else {
            return false;
        };
        // SAFETY: the clipboard is open.
        if !self.is_ours() || unsafe { EmptyClipboard() }.is_err() {
            return false;
        }
        let all = saved
            .iter()
            .fold(true, |all, (format, bytes)| write(*format, bytes) && all);
        // History, cloud sync and monitors have seen this content once already.
        if !saved.is_empty() {
            mark_private(Audience::ThisComputer);
        }
        all
    }

    /// Offers the text without handing it over, so that the first read can be noticed.
    pub fn promise(&self, units: Vec<u16>, audience: Audience) -> bool {
        PROMISE.set(Promise {
            text: units,
            reads: Vec::new(),
        });
        self.replace(audience, || {
            // SAFETY: a null handle is the promise. The call returns no handle for it, which the
            // binding reports as an error.
            let _ = unsafe { SetClipboardData(u32::from(CF_UNICODETEXT.0), None) };
            // SAFETY: asks about a format, no memory involved.
            unsafe { IsClipboardFormatAvailable(u32::from(CF_UNICODETEXT.0)) }.is_ok()
        })
    }

    /// Puts the text itself on the clipboard.
    pub fn put(&self, units: &[u16], audience: Audience) -> bool {
        self.replace(audience, || {
            write(u32::from(CF_UNICODETEXT.0), &bytes_of(units))
        })
    }

    pub fn reads(&self) -> Vec<Read> {
        PROMISE.with_borrow(|promise| promise.reads.clone())
    }

    fn replace(&self, audience: Audience, fill: impl FnOnce() -> bool) -> bool {
        let Some(_open) = self.open() else {
            return false;
        };
        // SAFETY: the clipboard is open.
        if unsafe { EmptyClipboard() }.is_err() {
            return false;
        }
        mark_private(audience);
        fill()
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        PROMISE.set(Promise::default());
        // SAFETY: created on this thread by `new`.
        let _ = unsafe { DestroyWindow(self.window) };
    }
}

struct Open;

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: only made after a successful open.
        let _ = unsafe { CloseClipboard() };
    }
}

fn mark_private(audience: Audience) {
    let mark = |name: PCWSTR| {
        // SAFETY: a static, zero-terminated name.
        let format = unsafe { RegisterClipboardFormatW(name) };
        write(format, &0_u32.to_le_bytes());
    };
    mark(w!("CanIncludeInClipboardHistory"));
    mark(w!("CanUploadToCloudClipboard"));
    if audience == Audience::ThisComputer {
        mark(w!("ExcludeClipboardContentFromMonitorProcessing"));
    }
}

fn bytes_of(units: &[u16]) -> Vec<u8> {
    units.iter().flat_map(|unit| unit.to_le_bytes()).collect()
}

/// Needs the clipboard to be open.
fn read(format: u32) -> Option<Vec<u8>> {
    let format16 = u16::try_from(format).ok().map(CLIPBOARD_FORMAT);
    let not_memory = [
        CF_BITMAP,
        CF_METAFILEPICT,
        CF_PALETTE,
        CF_OWNERDISPLAY,
        CF_DSPBITMAP,
        CF_DSPMETAFILEPICT,
        CF_DSPENHMETAFILE,
    ];
    // The ranges for private and GDI object handles.
    if format16.is_some_and(|f| not_memory.contains(&f)) || (0x200..=0x3ff).contains(&format) {
        return None;
    }
    // SAFETY: the clipboard is open. The handle stays owned by the clipboard.
    let handle = unsafe { GetClipboardData(format) }.ok()?;
    if format16 == Some(CF_ENHMETAFILE) {
        let file = HENHMETAFILE(handle.0);
        // SAFETY: a metafile handle; the first call gives the size of the second.
        unsafe {
            let mut bytes = vec![0; GetEnhMetaFileBits(file, None) as usize];
            let length = GetEnhMetaFileBits(file, Some(&mut bytes));
            return (length != 0).then_some(bytes);
        }
    }
    let memory = HGLOBAL(handle.0);
    // SAFETY: the other formats are global memory; the size bounds the copy.
    unsafe {
        let from = GlobalLock(memory).cast::<u8>();
        if from.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(from, GlobalSize(memory)).to_vec();
        let _ = GlobalUnlock(memory);
        Some(bytes)
    }
}

/// Needs the clipboard to be open, or a pending request for the format.
fn write(format: u32, bytes: &[u8]) -> bool {
    if format == u32::from(CF_ENHMETAFILE.0) {
        // SAFETY: the bytes came from such a file; the clipboard owns it after success.
        unsafe {
            let file = SetEnhMetaFileBits(bytes);
            if SetClipboardData(format, Some(HANDLE(file.0))).is_ok() {
                return true;
            }
            let _ = DeleteEnhMetaFile(Some(file));
        }
        return false;
    }
    // SAFETY: the memory has room for the bytes. The clipboard owns it after success, and it is
    // freed here otherwise.
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else {
            return false;
        };
        let to = GlobalLock(memory).cast::<u8>();
        if !to.is_null() {
            to.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            let _ = GlobalUnlock(memory);
            if SetClipboardData(format, Some(HANDLE(memory.0))).is_ok() {
                return true;
            }
        }
        let _ = GlobalFree(Some(memory));
    }
    false
}

/// The process that has the clipboard open. A program that opens it without a window stays unnamed.
fn reader() -> Option<u32> {
    // SAFETY: no arguments; an error means there is no window.
    let window = unsafe { GetOpenClipboardWindow() }.ok()?;
    let mut process = 0;
    // SAFETY: `process` is a valid place for the result.
    let thread = unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    (thread != 0).then_some(process)
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_RENDERFORMAT && wparam.0 == usize::from(CF_UNICODETEXT.0) {
        PROMISE.with_borrow_mut(|promise| {
            write(u32::from(CF_UNICODETEXT.0), &bytes_of(&promise.text));
            promise.reads.push((Instant::now(), reader()));
        });
        return LRESULT(0);
    }
    // SAFETY: passes on exactly what Windows gave us.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
