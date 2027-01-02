use std::thread;

use loosetype_contracts::DictationId;
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

use crate::Service;

/// Serves `recording://localhost/<id>` to the main window's audio player.
pub fn serve<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app = context.app_handle().clone();
    let allowed = context.webview_label() == "main";
    let id = DictationId(request.uri().path().trim_start_matches('/').to_owned());
    thread::spawn(move || {
        let audio = allowed
            .then(|| app.state::<Service>().app.recording(id).ok())
            .flatten();
        let response = match audio {
            Some(audio) => Response::builder()
                .header(header::CONTENT_TYPE, audio.codec.mime())
                .header(header::CACHE_CONTROL, "no-store")
                .body(audio.bytes.into_inner()),
            None => Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(Vec::new()),
        };
        responder.respond(response.unwrap_or_default());
    });
}
