//! Keeps the real stdout for frames. Anything else printed there, by native code too, goes to
//! stderr.

use std::fs::File;
use std::io;

#[cfg(unix)]
pub fn claim() -> io::Result<File> {
    use std::os::fd::AsFd;

    unsafe extern "C" {
        fn dup2(source: i32, target: i32) -> i32;
    }

    let frames = io::stdout().as_fd().try_clone_to_owned()?;
    // SAFETY: both numbers are the standard descriptors, and nothing here owns them.
    if unsafe { dup2(2, 1) } == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(File::from(frames))
}

#[cfg(windows)]
pub fn claim() -> io::Result<File> {
    use std::os::windows::io::{AsHandle, AsRawHandle, RawHandle};

    const STD_OUTPUT_HANDLE: u32 = -11_i32 as u32;

    unsafe extern "C" {
        fn _dup2(source: i32, target: i32) -> i32;
    }
    unsafe extern "system" {
        fn SetStdHandle(which: u32, handle: RawHandle) -> i32;
    }

    let frames = io::stdout().as_handle().try_clone_to_owned()?;
    // Native code reaches stdout through the C runtime or through the system, so move both.
    // SAFETY: both numbers are the standard descriptors, and nothing here owns them.
    if unsafe { _dup2(2, 1) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: stderr stays open for as long as the process runs.
    if unsafe { SetStdHandle(STD_OUTPUT_HANDLE, io::stderr().as_raw_handle()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(File::from(frames))
}
