use loosetype_contracts::{CodeFrame, CrashReport};
use sentry::protocol::{Event, Exception, Frame, OsContext, Stacktrace};
use sentry::{Client, ClientOptions, Envelope};
use serde_json::Value;

/// Folders of this repository. A file anywhere else can name the user or their computer.
const OUR_FOLDERS: [&str; 3] = ["app/", "crates/", "workers/"];
const MAX_FRAMES: usize = 50;

/// Drops every frame outside our code. Applied before anything reaches the disk.
pub(crate) fn sanitized(mut report: CrashReport) -> CrashReport {
    report.frames.retain(is_ours);
    report.frames.truncate(MAX_FRAMES);
    for frame in &mut report.frames {
        // A screen can name an anonymous function after the address of its file.
        frame.function = frame.function.take().filter(|f| !f.as_str().contains('/'));
    }
    report
}

fn is_ours(frame: &CodeFrame) -> bool {
    let file = frame.file.as_str();
    OUR_FOLDERS.iter().any(|folder| file.starts_with(folder))
        && !file.contains("..")
        && !file.contains(':')
}

/// The bytes to send: a new event that holds the report's fields and what the library needs.
pub(crate) fn envelope(report: &CrashReport) -> Option<Vec<u8>> {
    // Built directly, not with `sentry::init`: that reads the environment and adds integrations.
    let client = Client::with_options(
        ClientOptions::new()
            .default_integrations(false)
            .send_default_pii(false)
            .max_breadcrumbs(0),
    );
    // No scope, so nothing the app put on a hub comes along.
    let event = client.prepare_event(event(report)?, None)?;
    let mut bytes = Vec::new();
    Envelope::from(event).to_writer(&mut bytes).ok()?;
    Some(bytes)
}

fn event(report: &CrashReport) -> Option<Event<'static>> {
    let frames: Vec<Frame> = report
        .frames
        .iter()
        .map(|frame| Frame {
            function: frame.function.as_ref().map(|f| f.as_str().to_owned()),
            filename: Some(frame.file.as_str().to_owned()),
            lineno: Some(frame.line.into()),
            ..Frame::default()
        })
        .collect();
    let exception = Exception {
        ty: text(serde_json::to_value(report.kind))?,
        value: report.code.map(|code| code.as_str().to_owned()),
        stacktrace: (!frames.is_empty()).then(|| Stacktrace {
            frames,
            ..Stacktrace::default()
        }),
        ..Exception::default()
    };
    let os = OsContext {
        name: text(serde_json::to_value(report.platform)),
        version: Some(report.system_version.as_str().to_owned()),
        ..OsContext::default()
    };

    let mut event = Event {
        release: Some(format!("loosetype@{}", report.app_version.as_str()).into()),
        exception: vec![exception].into(),
        ..Event::default()
    };
    event.contexts.insert("os".to_owned(), os.into());
    let tags = [
        (
            "architecture",
            Some(report.architecture.as_str().to_owned()),
        ),
        (
            "interface_language",
            text(serde_json::to_value(&report.interface_language)),
        ),
        (
            "engine",
            report
                .engine
                .as_ref()
                .and_then(|id| text(serde_json::to_value(id))),
        ),
        (
            "pack",
            report
                .pack
                .as_ref()
                .and_then(|id| text(serde_json::to_value(id))),
        ),
        ("exit_code", report.exit_code.map(|code| code.to_string())),
    ];
    for (key, value) in tags {
        if let Some(value) = value {
            event.tags.insert(key.to_owned(), value);
        }
    }
    Some(event)
}

/// The wire name of a value that serializes to a string.
fn text(value: serde_json::Result<Value>) -> Option<String> {
    match value {
        Ok(Value::String(text)) => Some(text),
        _ => None,
    }
}
