#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;

use common::*;
use loosetype_contracts::*;
use loosetype_report::CrashReporter;
use serde_json::{Value, json};

fn lines(request: &[u8]) -> (Vec<String>, Vec<Value>) {
    let (head, body) = split(request).unwrap();
    let body = String::from_utf8(body).unwrap();
    let lines = body
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    (head, lines)
}

/// Everything that leaves the computer. A library that starts adding a field fails here.
#[test]
fn the_request_holds_only_the_allowed_fields() {
    let folder = tempfile::tempdir().unwrap();
    let server = server(&[200]);
    let reporter = reporter(folder.path(), &server.address);
    reporter.set_consent(Consent::Yes).unwrap();
    reporter.record(report(7)).unwrap();
    let (head, mut lines) = lines(&server.requests.recv_timeout(WAIT).unwrap());

    assert_eq!(head[0], "POST /api/42/envelope/ HTTP/1.1");
    let mut names: Vec<_> = head[1..]
        .iter()
        .map(|line| line.split_once(':').unwrap().0.to_lowercase())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "accept",
            "content-length",
            "content-type",
            "host",
            "x-sentry-auth"
        ]
    );
    let auth = header(&head, "x-sentry-auth");
    let keys: Vec<_> = auth
        .trim_start_matches("Sentry ")
        .split(", ")
        .map(|pair| pair.split_once('=').unwrap().0)
        .collect();
    assert_eq!(keys, ["sentry_key", "sentry_version", "sentry_timestamp"]);

    assert_eq!(lines.len(), 3);
    let event = lines[2].as_object_mut().unwrap();
    let id = event.remove("event_id").unwrap();
    assert!(event.remove("timestamp").unwrap().is_number());
    let version = event["sdk"]["version"].clone();
    assert!(version.is_string());
    assert_eq!(lines[0].as_object().unwrap().len(), 1);
    assert_eq!(
        lines[0]["event_id"].as_str().unwrap().replace('-', ""),
        id.as_str().unwrap().replace('-', "")
    );
    assert_eq!(lines[1].as_object().unwrap().len(), 2);
    assert_eq!(lines[1]["type"], "event");
    assert!(lines[1]["length"].is_number());
    assert_eq!(
        lines[2],
        json!({
            "platform": "native",
            "release": "loosetype@1.2.3",
            "sdk": {
                "name": "sentry.rust",
                "version": version,
                "packages": [{ "name": "cargo:sentry", "version": version }],
            },
            "contexts": { "os": { "type": "os", "name": "windows", "version": "10.0.26200" } },
            "exception": { "values": [{
                "type": "engine_exit",
                "value": "engine_crashed",
                "stacktrace": { "frames": [{
                    "function": "session::finish",
                    "filename": "crates/engine-host/src/lib.rs",
                    "lineno": 7,
                }] },
            }] },
            "tags": {
                "architecture": "x86_64",
                "interface_language": "pt-BR",
                "engine": "sherpa",
                "pack": "en-small",
                "exit_code": "139",
            },
        })
    );
    assert_eq!(sent(&reporter, 1)[0].report, report(7));
    assert_eq!(waiting(folder.path()), 0);
}

#[test]
fn nothing_is_requested_before_consent_and_yes_sends_what_waited() {
    let folder = tempfile::tempdir().unwrap();
    let server = server(&[200]);
    let first = reporter(folder.path(), &server.address);
    first.record(report(1)).unwrap();
    first.set_consent(Consent::NotAsked).unwrap();
    first.record(report(2)).unwrap();
    assert!(server.requests.recv_timeout(QUIET).is_err());
    assert_eq!(waiting(folder.path()), 2);
    assert!(first.sent().unwrap().is_empty());
    drop(first);

    // The next start of the app.
    let second = reporter(folder.path(), &server.address);
    assert!(server.requests.recv_timeout(QUIET).is_err());
    second.set_consent(Consent::Yes).unwrap();
    let lines: Vec<_> = sent(&second, 2)
        .iter()
        .map(|s| s.report.frames[0].line)
        .collect();
    assert_eq!(lines, [1, 2]);
    assert!(sent(&second, 2)[0].sent_at > 0);
}

#[test]
fn no_deletes_waiting_reports_and_keeps_none() {
    let folder = tempfile::tempdir().unwrap();
    let server = server(&[200]);
    let reporter = reporter(folder.path(), &server.address);
    reporter.record(report(1)).unwrap();
    reporter.set_consent(Consent::No).unwrap();
    assert_eq!(waiting(folder.path()), 0);
    reporter.record(report(2)).unwrap();
    assert_eq!(waiting(folder.path()), 0);
    reporter.set_consent(Consent::Yes).unwrap();
    assert!(server.requests.recv_timeout(QUIET).is_err());
}

#[test]
fn the_oldest_waiting_report_is_dropped_at_the_limit() {
    let folder = tempfile::tempdir().unwrap();
    let server = server(&[200]);
    let reporter = reporter(folder.path(), &server.address);
    for line in 0..25 {
        reporter.record(report(line)).unwrap();
    }
    assert_eq!(waiting(folder.path()), 20);
    reporter.set_consent(Consent::Yes).unwrap();
    assert_eq!(sent(&reporter, 20)[0].report.frames[0].line, 5);
}

#[test]
fn a_report_the_server_did_not_take_is_sent_again() {
    let folder = tempfile::tempdir().unwrap();
    let server = server(&[503, 200]);
    let reporter = reporter(folder.path(), &server.address);
    reporter.record(report(1)).unwrap();
    reporter.set_consent(Consent::Yes).unwrap();
    server.requests.recv_timeout(WAIT).unwrap();
    assert!(server.requests.recv_timeout(QUIET).is_err());
    assert!(reporter.sent().unwrap().is_empty());
    assert_eq!(waiting(folder.path()), 1);
    reporter.set_consent(Consent::Yes).unwrap();
    sent(&reporter, 1);
}

#[test]
fn a_refused_report_does_not_block_the_next_one() {
    let folder = tempfile::tempdir().unwrap();
    let server = server(&[400, 200]);
    let reporter = reporter(folder.path(), &server.address);
    reporter.record(report(1)).unwrap();
    reporter.record(report(2)).unwrap();
    reporter.set_consent(Consent::Yes).unwrap();
    assert_eq!(sent(&reporter, 1)[0].report.frames[0].line, 2);
    assert_eq!(waiting(folder.path()), 0);
}

#[test]
fn a_redirect_is_not_followed() {
    let folder = tempfile::tempdir().unwrap();
    let server = server(&[307]);
    let reporter = reporter(folder.path(), &server.address);
    reporter.record(report(1)).unwrap();
    reporter.set_consent(Consent::Yes).unwrap();
    server.requests.recv_timeout(WAIT).unwrap();
    assert!(server.requests.recv_timeout(QUIET).is_err());
    assert!(reporter.sent().unwrap().is_empty());
}

#[test]
fn frames_outside_our_code_never_reach_the_disk() {
    let folder = tempfile::tempdir().unwrap();
    let reporter = reporter(folder.path(), "http://public@127.0.0.1:9/42");
    let mut report = report(1);
    let mut addressed = frame("app/ui/bar/Bar.tsx", 3);
    addressed.function = Some(CodeName::parse("http://localhost/x").unwrap());
    report.frames = [
        "/home/ada/x.rs",
        "C:/Users/ada/x.rs",
        "crates/../../ada/x.rs",
        "tauri://localhost/assets/index.js",
    ]
    .into_iter()
    .map(|file| frame(file, 2))
    .chain([addressed])
    .collect();
    reporter.record(report).unwrap();
    let file = std::fs::read_dir(folder.path().join("waiting"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    let stored: CrashReport = serde_json::from_slice(&std::fs::read(file.path()).unwrap()).unwrap();
    assert_eq!(stored.frames.len(), 1);
    assert_eq!(stored.frames[0].file.as_str(), "app/ui/bar/Bar.tsx");
    assert_eq!(stored.frames[0].function, None);
}

#[test]
fn without_an_address_nothing_is_sent() {
    let folder = tempfile::tempdir().unwrap();
    let reporter =
        CrashReporter::new(folder.path(), None, Arc::new(SystemClock::default())).unwrap();
    reporter.set_consent(Consent::Yes).unwrap();
    reporter.record(report(1)).unwrap();
    assert!(reporter.sent().unwrap().is_empty());
    assert_eq!(waiting(folder.path()), 1);
}

#[test]
fn a_wrong_address_or_folder_is_an_error() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("file");
    std::fs::write(&file, "").unwrap();
    let clock = Arc::new(SystemClock::default());
    let address = CrashReporter::new(folder.path(), Some("not an address"), clock.clone());
    assert_eq!(address.err().unwrap().code, ErrorCode::InvalidInput);
    let folder = CrashReporter::new(&file, None, clock);
    assert_eq!(folder.err().unwrap().code, ErrorCode::StorageFailed);
}
