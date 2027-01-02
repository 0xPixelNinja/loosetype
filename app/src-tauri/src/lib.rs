//! Joins the parts into one app. Wiring only: behaviour belongs in the crates.

#[cfg(any(windows, target_os = "macos", test))]
mod app;
mod commands;
mod fake;
mod frame;
mod guide;
#[cfg(any(windows, target_os = "macos", test))]
mod place;
#[cfg(any(windows, target_os = "macos"))]
mod real;
mod recording;
#[cfg(any(windows, target_os = "macos", test))]
mod releases;
#[cfg(any(windows, target_os = "macos"))]
mod shell;
#[cfg(any(windows, target_os = "macos"))]
mod store;
#[cfg(any(windows, target_os = "macos"))]
mod system;

use std::sync::Arc;
use std::thread;

use loosetype_contracts::{AppEvent, AppService};
#[cfg(any(windows, target_os = "macos"))]
pub use real::Replace;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_specta::{Builder, ErrorHandlingMode, Event, collect_events};

use crate::frame::FrameNotice;
use crate::guide::GuideNotice;

pub(crate) struct Service {
    pub app: Arc<dyn AppService>,
    /// The fake has no window parts, so the bar is placed without them.
    pub is_fake: bool,
}

/// The one event the windows listen to.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Event)]
#[serde(transparent)]
pub struct AppNotice(pub AppEvent);

/// Commands and events as the windows see them. Also the source of `app/ui/generated`.
pub fn interface() -> Builder<tauri::Wry> {
    Builder::new()
        .commands(commands::all())
        .events(collect_events![AppNotice, FrameNotice, GuideNotice])
        .error_handling(ErrorHandlingMode::Result)
        .dangerously_cast_bigints_to_number()
        .disable_serde_phases()
}

pub fn run() -> tauri::Result<()> {
    run_with(
        #[cfg(any(windows, target_os = "macos"))]
        Replace::default(),
    )
}

/// The same app, for a program that tests it without a microphone.
pub fn run_with(#[cfg(any(windows, target_os = "macos"))] replace: Replace) -> tauri::Result<()> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();
    let interface = interface();
    let builder = tauri::Builder::default();
    #[cfg(any(windows, target_os = "macos"))]
    let builder = real::one_copy(builder).plugin(tauri_plugin_updater::Builder::new().build());
    // A start at login must not take the focus. Opening a window takes it on its own.
    #[cfg(target_os = "macos")]
    let builder = builder.activate_ignoring_other_apps(false);
    let app = builder
        // Otherwise the window library reads the keyboard itself while our window has the focus, and
        // Windows then tells the shortcut nothing.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        .register_asynchronous_uri_scheme_protocol("recording", recording::serve)
        .invoke_handler(interface.invoke_handler())
        .setup(move |app| {
            interface.mount_events(app)?;
            app.manage(frame::Told::default());
            if let Some(scene) = fake::scene() {
                fake::start(app.handle(), scene)?;
                return Ok(());
            }
            #[cfg(any(windows, target_os = "macos"))]
            real::start(app.handle(), replace)?;
            Ok(())
        })
        .build(tauri::generate_context!())?;
    app.run(|handle, event| {
        frame::follow(handle, &event);
        #[cfg(any(windows, target_os = "macos"))]
        real::handle_event(handle, &event);
    });
    Ok(())
}

pub(crate) fn forward_events(handle: &AppHandle, service: &dyn AppService) {
    let events = service.subscribe();
    let handle = handle.clone();
    thread::spawn(move || {
        for event in events {
            if let Err(error) = AppNotice(event).emit(&handle) {
                tracing::warn!(%error, "event not delivered");
            }
        }
    });
}
