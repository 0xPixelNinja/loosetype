//! Downloads one file to its `*.part`, going on from what is already there.

use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use loosetype_contracts::{Error, ErrorCode, PackFile, Result};
use reqwest::StatusCode;
use reqwest::blocking::{Client, Response};
use reqwest::header::{CONTENT_RANGE, RANGE};

use crate::{disk, shelf};

/// How often a cancel is looked for while nothing arrives.
const TICK: Duration = Duration::from_millis(50);

pub(crate) struct Fetch<'a> {
    pub client: &'a Client,
    pub stall_limit: Duration,
    pub cancel: &'a AtomicBool,
}

enum Message {
    Head(Head),
    Body(Vec<u8>),
    End,
    Failed(ErrorCode),
}

struct Head {
    status: StatusCode,
    content_range: Option<String>,
    content_length: Option<u64>,
}

impl Fetch<'_> {
    /// Tries each address until `part` holds the whole file with the right hash. `progress` gets
    /// the size of `part` as it grows.
    pub fn file(&self, file: &PackFile, part: &Path, progress: &mut dyn FnMut(u64)) -> Result<()> {
        let mut failure: Option<Error> = None;
        for url in &file.urls {
            match self.address(url, file, part, progress) {
                Ok(()) => return Ok(()),
                Err(e) => match e.code {
                    ErrorCode::Cancelled | ErrorCode::DiskFull | ErrorCode::StorageFailed => {
                        return Err(e);
                    }
                    // Only say offline when no address could be reached at all.
                    ErrorCode::Offline if failure.is_some() => {}
                    _ => failure = Some(e),
                },
            }
        }
        Err(failure.unwrap_or_else(|| ErrorCode::DownloadFailed.into()))
    }

    fn address(
        &self,
        url: &str,
        file: &PackFile,
        part: &Path,
        progress: &mut dyn FnMut(u64),
    ) -> Result<()> {
        let expected = file.download.bytes;
        let mut have = fs::metadata(part).map_or(0, |m| m.len());
        if have >= expected {
            if shelf::matches(part, &file.download).map_err(disk::error)? {
                return Ok(());
            }
            fs::remove_file(part).map_err(disk::error)?;
            have = 0;
        }

        let (sender, receiver) = sync_channel(4);
        let mut request = self.client.get(url);
        if have > 0 {
            request = request.header(RANGE, format!("bytes={have}-"));
        }
        // Reading on its own thread, so a silent server does not delay a cancel.
        thread::spawn(move || read(request.send(), &sender));

        let mut out = None;
        let mut heard = Instant::now();
        loop {
            if self.cancel.load(Ordering::SeqCst) {
                return Err(ErrorCode::Cancelled.into());
            }
            let message = match receiver.recv_timeout(TICK) {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) if heard.elapsed() < self.stall_limit => continue,
                Err(RecvTimeoutError::Timeout) => return Err(ErrorCode::DownloadStalled.into()),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(ErrorCode::DownloadFailed.into());
                }
            };
            heard = Instant::now();
            match message {
                Message::Head(head) => {
                    have = start_of(&head, have, expected, part)?;
                    let mut options = OpenOptions::new();
                    options.create(true);
                    if have == 0 {
                        options.write(true).truncate(true);
                    } else {
                        options.append(true);
                    }
                    out = Some(options.open(part).map_err(disk::error)?);
                    progress(have);
                }
                Message::Body(bytes) => {
                    have += bytes.len() as u64;
                    if have > expected {
                        return wrong(part);
                    }
                    let Some(out) = out.as_mut() else {
                        return Err(ErrorCode::DownloadFailed.into());
                    };
                    out.write_all(&bytes).map_err(disk::error)?;
                    progress(have);
                }
                Message::End => break,
                Message::Failed(code) => return Err(code.into()),
            }
        }
        if let Some(out) = out {
            out.sync_all().map_err(disk::error)?;
        }
        if have < expected {
            return Err(ErrorCode::DownloadFailed.into());
        }
        if !shelf::matches(part, &file.download).map_err(disk::error)? {
            return wrong(part);
        }
        Ok(())
    }
}

/// Where the body of this answer begins in the file.
fn start_of(head: &Head, have: u64, expected: u64, part: &Path) -> Result<u64> {
    match head.status {
        StatusCode::PARTIAL_CONTENT => {
            let range = head
                .content_range
                .as_deref()
                .and_then(|v| v.strip_prefix("bytes "))
                .and_then(|v| v.split_once('/'));
            let Some((span, total)) = range else {
                return Err(ErrorCode::DownloadFailed.into());
            };
            if total.parse() != Ok(expected) {
                return wrong(part).map(|()| 0);
            }
            if span.split('-').next().and_then(|s| s.parse().ok()) != Some(have) {
                return Err(ErrorCode::DownloadFailed.into());
            }
            Ok(have)
        }
        // The whole file, also when only the rest was asked for.
        StatusCode::OK => match head.content_length {
            Some(length) if length != expected => wrong(part).map(|()| 0),
            _ => Ok(0),
        },
        status => {
            if status == StatusCode::RANGE_NOT_SATISFIABLE {
                let _ = fs::remove_file(part);
            }
            Err(Error::with_detail(ErrorCode::DownloadFailed, status))
        }
    }
}

/// The server has something else than the list says. Nothing of it is kept.
fn wrong(part: &Path) -> Result<()> {
    let _ = fs::remove_file(part);
    Err(ErrorCode::HashMismatch.into())
}

/// Sends the answer piece by piece until the other side stops listening.
fn read(answer: reqwest::Result<Response>, to: &SyncSender<Message>) {
    let mut response = match answer {
        Ok(response) => response,
        Err(e) => {
            // A connection that timed out is also a timeout, so ask about the connection first.
            let code = if e.is_connect() {
                ErrorCode::Offline
            } else if e.is_timeout() {
                ErrorCode::DownloadStalled
            } else {
                ErrorCode::DownloadFailed
            };
            let _ = to.send(Message::Failed(code));
            return;
        }
    };
    let head = Head {
        status: response.status(),
        content_range: response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned),
        content_length: response.content_length(),
    };
    if to.send(Message::Head(head)).is_err() {
        return;
    }
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let message = match response.read(&mut buffer) {
            Ok(0) => Message::End,
            Ok(n) => Message::Body(buffer[..n].to_vec()),
            Err(_) => Message::Failed(ErrorCode::DownloadFailed),
        };
        let last = !matches!(message, Message::Body(_));
        if to.send(message).is_err() || last {
            return;
        }
    }
}
