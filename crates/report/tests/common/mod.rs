//! A server that keeps the bytes it receives, and reports to feed the reporter.
#![allow(dead_code, clippy::unwrap_used)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use loosetype_contracts::*;
use loosetype_report::CrashReporter;

pub const WAIT: Duration = Duration::from_secs(5);
/// Long enough for a report that should not be sent to show up.
pub const QUIET: Duration = Duration::from_millis(300);

pub struct Server {
    pub address: String,
    pub requests: Receiver<Vec<u8>>,
}

/// Answers each request with the next status, then with the last one for ever.
pub fn server(statuses: &'static [u16]) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://public@{}/42", listener.local_addr().unwrap());
    let (sender, requests) = mpsc::channel();
    thread::spawn(move || {
        for (index, stream) in listener.incoming().enumerate() {
            let mut stream = stream.unwrap();
            let request = read_request(&mut stream);
            let status = statuses[index.min(statuses.len() - 1)];
            let answer =
                format!("HTTP/1.1 {status} X\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
            stream.write_all(answer.as_bytes()).unwrap();
            if sender.send(request).is_err() {
                return;
            }
        }
    });
    Server { address, requests }
}

/// Takes connections and never answers.
pub fn silent_server() -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://public@{}/42", listener.local_addr().unwrap());
    let (sender, requests) = mpsc::channel();
    thread::spawn(move || {
        let mut open = Vec::new();
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let _ = sender.send(read_request(&mut stream));
            open.push(stream);
        }
    });
    Server { address, requests }
}

fn read_request(stream: &mut TcpStream) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut chunk = [0; 1024];
    loop {
        let read = stream.read(&mut chunk).unwrap();
        bytes.extend(&chunk[..read]);
        if read == 0 {
            return bytes;
        }
        if let Some((head, body)) = split(&bytes) {
            let length: usize = header(&head, "content-length").parse().unwrap();
            if body.len() >= length {
                return bytes;
            }
        }
    }
}

/// The lines before the body, and the body.
pub fn split(request: &[u8]) -> Option<(Vec<String>, Vec<u8>)> {
    let end = request.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8(request[..end].to_vec()).unwrap();
    let lines = head.lines().map(str::to_owned).collect();
    Some((lines, request[end + 4..].to_vec()))
}

pub fn header(head: &[String], name: &str) -> String {
    head.iter()
        .filter_map(|line| line.split_once(':'))
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim().to_owned())
        .unwrap()
}

pub fn frame(file: &str, line: u32) -> CodeFrame {
    CodeFrame {
        function: Some(CodeName::parse("session::finish").unwrap()),
        file: CodeName::parse(file).unwrap(),
        line,
    }
}

pub fn report(line: u32) -> CrashReport {
    CrashReport {
        kind: FaultKind::EngineExit,
        code: Some(ErrorCode::EngineCrashed),
        frames: vec![frame("crates/engine-host/src/lib.rs", line)],
        app_version: CodeName::parse("1.2.3").unwrap(),
        platform: Platform::Windows,
        system_version: CodeName::parse("10.0.26200").unwrap(),
        architecture: CodeName::parse("x86_64").unwrap(),
        interface_language: LanguageTag::parse("pt-BR").unwrap(),
        engine: Some("sherpa".into()),
        pack: Some("en-small".into()),
        exit_code: Some(139),
    }
}

pub fn reporter(folder: &Path, address: &str) -> CrashReporter {
    CrashReporter::new(folder, Some(address), Arc::new(SystemClock::default())).unwrap()
}

/// Waits until the reporter lists this many reports as sent.
pub fn sent(reporter: &CrashReporter, count: usize) -> Vec<SentReport> {
    let start = Instant::now();
    loop {
        let sent = reporter.sent().unwrap();
        if sent.len() >= count || start.elapsed() > WAIT {
            assert_eq!(sent.len(), count);
            return sent;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

pub fn waiting(folder: &Path) -> usize {
    std::fs::read_dir(folder.join("waiting")).unwrap().count()
}
