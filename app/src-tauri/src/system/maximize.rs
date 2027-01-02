//! Windows offers its window layouts only over a maximise button it knows of. Ours is drawn by the
//! page, in a window of the browser, so a clear child window lies over it and answers for it.

use std::cell::Cell;
use std::sync::Once;

use tauri::AppHandle;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, FindWindowExW, GWLP_USERDATA, GetParent, GetWindowLongPtrW,
    GetWindowRect, HTMAXBUTTON, HTTRANSPARENT, HWND_TOP, IsZoomed, PostMessageW, RegisterClassW,
    SC_MAXIMIZE, SC_RESTORE, SM_CYSIZEFRAME, SWP_NOACTIVATE, SetWindowLongPtrW, SetWindowPos,
    WINDOW_EX_STYLE, WM_ERASEBKGND, WM_NCDESTROY, WM_NCHITTEST, WM_NCLBUTTONDBLCLK,
    WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WM_NCRBUTTONDOWN,
    WM_NCRBUTTONUP, WM_SYSCOMMAND, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS, WS_VISIBLE,
};
use windows::core::{PCWSTR, w};

use crate::frame::{Patch, Pointer, tell};

const CLASS: PCWSTR = w!("LoosetypeMaximize");

struct Cover {
    app: AppHandle,
    pointer: Cell<Pointer>,
}

impl Cover {
    fn point(&self, now: Pointer) {
        if self.pointer.replace(now) != now {
            tell(&self.app, |view| view.maximize = now);
        }
    }
}

/// On the thread of the window.
pub fn cover_maximize(parent: isize, patch: Patch, app: AppHandle) {
    let parent = HWND(parent as *mut _);
    // SAFETY: on the window's own thread. A closed window gives an error.
    let placed = unsafe {
        FindWindowExW(Some(parent), None, CLASS, None)
            .or_else(|_| make(parent, app))
            .and_then(|cover| {
                SetWindowPos(
                    cover,
                    Some(HWND_TOP),
                    patch.x,
                    patch.y,
                    patch.width,
                    patch.height,
                    SWP_NOACTIVATE,
                )
            })
    };
    if let Err(error) = placed {
        tracing::warn!(%error, "no window layouts over the maximise button");
    }
}

/// # Safety
/// `parent` must belong to this thread.
unsafe fn make(parent: HWND, app: AppHandle) -> windows::core::Result<HWND> {
    static CLASS_MADE: Once = Once::new();
    // SAFETY: the class lives as long as the program, and the window frees its `Cover`.
    unsafe {
        let program = GetModuleHandleW(None)?.into();
        CLASS_MADE.call_once(|| {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(answer),
                hInstance: program,
                lpszClassName: CLASS,
                ..Default::default()
            });
        });
        let cover = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            CLASS,
            None,
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
            0,
            0,
            0,
            0,
            Some(parent),
            None,
            Some(program),
            None,
        )?;
        let data = Box::new(Cover {
            app,
            pointer: Cell::default(),
        });
        SetWindowLongPtrW(cover, GWLP_USERDATA, Box::into_raw(data) as isize);
        Ok(cover)
    }
}

unsafe extern "system" fn answer(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: the pointer is empty or the `Cover` from `make`, freed only with the last message.
    unsafe {
        let data = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut Cover;
        let Some(cover) = data.as_ref() else {
            return DefWindowProcW(window, message, wparam, lparam);
        };
        match message {
            WM_NCHITTEST if on_edge(window, lparam) => return LRESULT(HTTRANSPARENT as isize),
            WM_NCHITTEST => return LRESULT(HTMAXBUTTON as isize),
            // Nothing is drawn here, so what the page drew stays visible.
            WM_ERASEBKGND => return LRESULT(1),
            WM_NCMOUSEMOVE => {
                if cover.pointer.get() == Pointer::Away {
                    cover.point(Pointer::Over);
                    let mut leave = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE | TME_NONCLIENT,
                        hwndTrack: window,
                        dwHoverTime: 0,
                    };
                    if let Err(error) = TrackMouseEvent(&mut leave) {
                        tracing::debug!(%error, "the pointer is not followed");
                    }
                }
            }
            WM_NCMOUSELEAVE | WM_MOUSELEAVE => cover.point(Pointer::Away),
            // Windows would draw a button of its own here.
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => {
                cover.point(Pointer::Pressed);
                return LRESULT(0);
            }
            WM_NCLBUTTONUP => {
                if cover.pointer.get() == Pointer::Pressed {
                    cover.point(Pointer::Over);
                    toggle(window);
                }
                return LRESULT(0);
            }
            WM_NCRBUTTONDOWN | WM_NCRBUTTONUP => return LRESULT(0),
            WM_NCDESTROY => {
                cover.point(Pointer::Away);
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                drop(Box::from_raw(data));
            }
            _ => {}
        }
        DefWindowProcW(window, message, wparam, lparam)
    }
}

/// The topmost pixels resize the window, unless it is maximised.
unsafe fn on_edge(window: HWND, lparam: LPARAM) -> bool {
    // SAFETY: only asks. A closed window gives an error.
    unsafe {
        let Ok(parent) = GetParent(window) else {
            return false;
        };
        let mut rect = RECT::default();
        let y = i32::from((lparam.0 >> 16) as i16);
        let edge = GetSystemMetricsForDpi(SM_CYSIZEFRAME, GetDpiForWindow(parent));
        !IsZoomed(parent).as_bool()
            && GetWindowRect(window, &mut rect).is_ok()
            && y < rect.top + edge
    }
}

unsafe fn toggle(window: HWND) {
    // SAFETY: only sends a message. A closed window gives an error.
    let sent = unsafe {
        GetParent(window).and_then(|parent| {
            let command = if IsZoomed(parent).as_bool() {
                SC_RESTORE
            } else {
                SC_MAXIMIZE
            };
            PostMessageW(
                Some(parent),
                WM_SYSCOMMAND,
                WPARAM(command as usize),
                LPARAM(0),
            )
        })
    };
    if let Err(error) = sent {
        tracing::warn!(%error, "the window was not maximised");
    }
}
