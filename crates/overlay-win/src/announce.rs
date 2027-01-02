//! Messages for screen readers.
//!
//! Windows drops a notification that is raised on the window's own host provider, so this one
//! stands in front of it. It is a COM object written by hand: it does nothing but name the
//! window, and one that lives as long as the program needs no reference count.

use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};

use loosetype_contracts::Result;
use windows::Win32::Foundation::{E_NOINTERFACE, HWND, S_OK};
use windows::Win32::UI::Accessibility::{
    IRawElementProviderSimple, NotificationKind_Other, NotificationProcessing_MostRecent,
    ProviderOptions, ProviderOptions_ServerSideProvider, UiaHostProviderFromHwnd,
    UiaRaiseNotificationEvent,
};
use windows::core::{BSTR, GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface};

/// The window the provider stands for.
static BAR: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

pub(crate) fn raise(bar: HWND, message: &str) -> Result<()> {
    BAR.store(bar.0, Ordering::SeqCst);
    // SAFETY: `PROVIDER` has the layout of this interface and is never freed.
    unsafe {
        let provider =
            IRawElementProviderSimple::from_raw(ptr::from_ref(&PROVIDER).cast_mut().cast());
        UiaRaiseNotificationEvent(
            &provider,
            NotificationKind_Other,
            NotificationProcessing_MostRecent,
            &BSTR::from(message),
            &BSTR::from("loosetype.bar"),
        )
        .map_err(crate::internal)
    }
}

/// The method table of `IRawElementProviderSimple`, in the order Windows defines.
#[repr(C)]
struct Methods {
    unknown: IUnknown_Vtbl,
    options: unsafe extern "system" fn(*mut c_void, *mut ProviderOptions) -> HRESULT,
    pattern: unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> HRESULT,
    property: unsafe extern "system" fn(*mut c_void, i32, *mut u16) -> HRESULT,
    host: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
struct Provider(&'static Methods);

static PROVIDER: Provider = Provider(&Methods {
    unknown: IUnknown_Vtbl {
        QueryInterface: query,
        AddRef: keep,
        Release: keep,
    },
    options,
    pattern,
    property,
    host,
});

unsafe extern "system" fn query(
    this: *mut c_void,
    wanted: *const GUID,
    found: *mut *mut c_void,
) -> HRESULT {
    // SAFETY: COM passes a valid identifier and a place for the answer.
    unsafe {
        if *wanted == IUnknown::IID || *wanted == IRawElementProviderSimple::IID {
            *found = this;
            S_OK
        } else {
            *found = ptr::null_mut();
            E_NOINTERFACE
        }
    }
}

unsafe extern "system" fn keep(_this: *mut c_void) -> u32 {
    1
}

unsafe extern "system" fn options(_this: *mut c_void, answer: *mut ProviderOptions) -> HRESULT {
    // SAFETY: COM passes a place for the answer.
    unsafe { *answer = ProviderOptions_ServerSideProvider };
    S_OK
}

unsafe extern "system" fn pattern(
    _this: *mut c_void,
    _id: i32,
    answer: *mut *mut c_void,
) -> HRESULT {
    // SAFETY: as above.
    unsafe { *answer = ptr::null_mut() };
    S_OK
}

/// The answer is a `VARIANT`. It starts with its type, and type zero means no value.
unsafe extern "system" fn property(_this: *mut c_void, _id: i32, answer: *mut u16) -> HRESULT {
    // SAFETY: as above.
    unsafe { *answer = 0 };
    S_OK
}

unsafe extern "system" fn host(_this: *mut c_void, answer: *mut *mut c_void) -> HRESULT {
    let bar = HWND(BAR.load(Ordering::SeqCst));
    // SAFETY: as above. A closed window gives an error, which is passed on.
    unsafe {
        match UiaHostProviderFromHwnd(bar) {
            Ok(provider) => {
                *answer = provider.into_raw();
                S_OK
            }
            Err(error) => {
                *answer = ptr::null_mut();
                error.code()
            }
        }
    }
}
