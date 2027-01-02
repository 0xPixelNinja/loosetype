//! Ends the process while the engine thread may still be inside native code. A normal exit takes
//! the library apart under that thread, and the process crashes.

#[cfg(unix)]
pub fn now(code: u8) -> ! {
    unsafe extern "C" {
        fn _exit(status: i32) -> !;
    }
    // SAFETY: nothing is buffered, every frame is flushed when it is written.
    unsafe { _exit(i32::from(code)) }
}

/// Windows stops the other threads first, and does not run the program's own exit handlers.
#[cfg(windows)]
pub fn now(code: u8) -> ! {
    std::process::exit(i32::from(code))
}
