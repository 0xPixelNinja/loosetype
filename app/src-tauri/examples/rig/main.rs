//! The real app with a WAV file in place of the microphone, for testing on a computer without one.
//! Windows only, and never part of the app.
//!
//! Put the engine programs beside it and name a 16 kHz mono 16-bit WAV in `LOOSETYPE_WAV`. It takes
//! one JSON command a line on `127.0.0.1:47800`, such as `{"do":"state"}`, and answers with one
//! line. `{"do":"log"}` gives what happened so far, with the time of each event in milliseconds.

#[cfg(windows)]
mod control;
#[cfg(windows)]
mod microphone;
#[cfg(windows)]
mod watch;

#[cfg(windows)]
fn main() -> tauri::Result<()> {
    use microphone::WavMicrophone;

    let microphone = WavMicrophone::default();
    let wav = microphone.clone();
    loosetype_app_lib::run_with(loosetype_app_lib::Replace {
        microphone: Box::new(move || Box::new(microphone.clone())),
        started: Box::new(move |app| control::serve(app, wav)),
    })
}

#[cfg(not(windows))]
fn main() {}
