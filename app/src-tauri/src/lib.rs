//! Joins the parts into one app. Wiring only: behaviour belongs in the crates.

#[cfg(test)]
mod app;
mod bar_window;
mod commands;
mod recording;

use std::sync::Arc;
use std::thread;

use loosetype_contracts::{AppEvent, AppService};
use loosetype_testkit::{FakeApp, Scene};
use serde::{Deserialize, Serialize};
use tauri::Manager;
use tauri_specta::{Builder, ErrorHandlingMode, Event, collect_events};

pub(crate) struct Service(pub Arc<dyn AppService>);

/// The one event the windows listen to.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Event)]
#[serde(transparent)]
pub struct AppNotice(pub AppEvent);

/// Commands and events as the windows see them. Also the source of `app/ui/generated`.
pub fn interface() -> Builder<tauri::Wry> {
    Builder::new()
        .commands(commands::all())
        .events(collect_events![AppNotice])
        .error_handling(ErrorHandlingMode::Result)
        .dangerously_cast_bigints_to_number()
        .disable_serde_phases()
}

pub fn run() -> tauri::Result<()> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();
    let interface = interface();
    tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("recording", recording::serve)
        .invoke_handler(interface.invoke_handler())
        .setup(move |app| {
            interface.mount_events(app)?;
            let scene = std::env::var("LOOSETYPE_SCENE").ok();
            let scene = scene
                .and_then(|name| Scene::parse(&name))
                .unwrap_or_default();
            let service: Arc<dyn AppService> = Arc::new(FakeApp::new(scene));
            let events = service.subscribe();
            app.manage(Service(service));
            let handle = app.handle().clone();
            thread::spawn(move || {
                for event in events {
                    if let Err(error) = AppNotice(event).emit(&handle) {
                        tracing::warn!(%error, "event not delivered");
                    }
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
}
