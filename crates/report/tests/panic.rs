//! The hook belongs to the whole process, so these tests have a program of their own.
#![allow(clippy::unwrap_used)]

mod common;

use std::panic::{self, catch_unwind};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{env, fs};

use common::*;
use loosetype_contracts::*;
use loosetype_report::install_panic_hook;
use loosetype_testkit::{MARKER, assert_unmarked};

const CHILD: &str = "LOOSETYPE_REPORT_CHILD";

fn files(folder: &Path) -> Vec<u8> {
    fs::read_dir(folder)
        .unwrap()
        .flat_map(|entry| {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files(&path)
            } else {
                fs::read(path).unwrap()
            }
        })
        .collect()
}

#[test]
fn a_panic_leaks_no_message_and_starts_no_request() {
    let folder = tempfile::tempdir().unwrap();
    let server = server(&[200]);
    let reporter = Arc::new(reporter(folder.path(), &server.address));
    // Consent wakes the sender. Once this report is out it sleeps again, so that only the panic
    // could wake it.
    reporter.record(report(1)).unwrap();
    reporter.set_consent(Consent::Yes).unwrap();
    server.requests.recv_timeout(WAIT).unwrap();
    sent(&reporter, 1);

    let previous = panic::take_hook();
    install_panic_hook(reporter.clone(), report(0));
    let caught = catch_unwind(|| panic!("{MARKER}"));
    let requested = server.requests.recv_timeout(QUIET);
    let kept = waiting(folder.path());
    let stored = files(folder.path());
    // The folder goes away: the hook must cope without a second panic, which would abort.
    fs::remove_dir_all(folder.path()).unwrap();
    let unwritable = catch_unwind(|| panic!("{MARKER}"));
    panic::set_hook(previous);

    assert!(caught.is_err() && unwritable.is_err());
    assert!(requested.is_err());
    assert_eq!(kept, 1);
    assert_unmarked(&stored);

    fs::create_dir_all(folder.path().join("waiting")).unwrap();
    fs::create_dir_all(folder.path().join("sent")).unwrap();
    install_panic_hook(reporter.clone(), report(0));
    let _ = catch_unwind(|| panic!("{MARKER}"));
    let _ = panic::take_hook();
    reporter.set_consent(Consent::Yes).unwrap();
    let request = server.requests.recv_timeout(WAIT).unwrap();
    assert_unmarked(&request);
    let sent = sent(&reporter, 1).remove(0).report;
    assert_eq!(sent.kind, FaultKind::Panic);
    assert_eq!((sent.code, sent.exit_code), (None, None));
    assert_eq!(sent.frames.len(), 1);
    assert_eq!(sent.frames[0].file.as_str(), "crates/report/tests/panic.rs");
    assert_eq!(sent.frames[0].function, None);
}

/// Runs only in the process that the next test starts.
#[test]
fn child_that_quits_while_the_network_hangs() {
    let Ok(folder) = env::var(CHILD) else {
        return;
    };
    let server = silent_server();
    let reporter = reporter(Path::new(&folder), &server.address);
    reporter.set_consent(Consent::Yes).unwrap();
    reporter.record(report(1)).unwrap();
    server.requests.recv_timeout(WAIT).unwrap();
    reporter.record(report(2)).unwrap();
}

#[test]
fn the_app_quits_at_once_while_the_network_hangs() {
    let folder = tempfile::tempdir().unwrap();
    let start = Instant::now();
    let status = Command::new(env::current_exe().unwrap())
        .args(["--exact", "child_that_quits_while_the_network_hangs"])
        .env(CHILD, folder.path())
        .output()
        .unwrap()
        .status;
    assert!(status.success());
    assert!(start.elapsed() < Duration::from_secs(5));
    // Both go out at the next start.
    assert_eq!(waiting(folder.path()), 2);
}
