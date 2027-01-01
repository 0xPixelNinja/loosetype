use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// How the server misbehaves on the next request. Each fault is used once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerFault {
    /// Closes the connection after this many bytes of the body.
    CutAfter(usize),
    /// Changes one byte in the middle.
    Corrupt,
    /// Answers 200 with the whole file when a part was asked for.
    IgnoreRange,
    /// Sends this many bytes, then nothing, with the connection open.
    StallAfter(usize),
    Status(u16),
}

/// A download server on this computer, for the pack tests. Supports `Range: bytes=N-`.
pub struct PackServer {
    address: SocketAddr,
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    files: Mutex<HashMap<String, Vec<u8>>>,
    faults: Mutex<Vec<ServerFault>>,
    ranges: Mutex<Vec<Option<usize>>>,
    closed: AtomicBool,
}

impl PackServer {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let shared = Arc::new(Shared::default());
        let state = Arc::clone(&shared);
        thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                if state.closed.load(Ordering::SeqCst) {
                    return;
                }
                let state = Arc::clone(&state);
                thread::spawn(move || {
                    let _ = state.answer(stream);
                });
            }
        });
        Self { address, shared }
    }

    /// `path` starts with a slash. Returns the full address. It is plain `http`, which a manifest
    /// refuses, so tests hand it to the downloader directly.
    pub fn serve(&self, path: &str, bytes: Vec<u8>) -> String {
        self.shared
            .files
            .lock()
            .unwrap()
            .insert(path.to_owned(), bytes);
        format!("http://{}{path}", self.address)
    }

    /// Faults are used in the order they were added, one for each request.
    pub fn then(&self, fault: ServerFault) {
        self.shared.faults.lock().unwrap().push(fault);
    }

    /// The start of the range in each request so far, to check that a download resumed.
    pub fn ranges(&self) -> Vec<Option<usize>> {
        self.shared.ranges.lock().unwrap().clone()
    }
}

impl Drop for PackServer {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.address);
    }
}

impl Shared {
    fn answer(&self, mut stream: TcpStream) -> std::io::Result<()> {
        let mut lines = BufReader::new(stream.try_clone()?).lines();
        let request = lines.next().transpose()?.unwrap_or_default();
        let path = request.split(' ').nth(1).unwrap_or_default();
        let mut range = None;
        for line in lines {
            let line = line?.to_ascii_lowercase();
            if line.is_empty() {
                break;
            }
            if let Some(start) = line.strip_prefix("range: bytes=") {
                range = start.trim_end_matches('-').parse::<usize>().ok();
            }
        }
        self.ranges.lock().unwrap().push(range);
        let fault = {
            let mut faults = self.faults.lock().unwrap();
            (!faults.is_empty()).then(|| faults.remove(0))
        };

        let file = self.files.lock().unwrap().get(path).cloned();
        let Some(mut file) = file else {
            return head(&mut stream, 404, 0, "");
        };
        match fault {
            Some(ServerFault::Status(code)) => return head(&mut stream, code, 0, ""),
            Some(ServerFault::IgnoreRange) => range = None,
            Some(ServerFault::Corrupt) if !file.is_empty() => {
                let middle = file.len() / 2;
                file[middle] ^= 0xff;
            }
            _ => {}
        }
        let total = file.len();
        let start = range.unwrap_or(0);
        if start > 0 && start >= total {
            let extra = format!("Content-Range: bytes */{total}\r\n");
            return head(&mut stream, 416, 0, &extra);
        }
        let body = &file[start..];
        if range.is_some() {
            let extra = format!("Content-Range: bytes {start}-{}/{total}\r\n", total - 1);
            head(&mut stream, 206, body.len(), &extra)?;
        } else {
            head(&mut stream, 200, body.len(), "")?;
        }
        match fault {
            Some(ServerFault::CutAfter(n)) => stream.write_all(&body[..n.min(body.len())]),
            Some(ServerFault::StallAfter(n)) => {
                stream.write_all(&body[..n.min(body.len())])?;
                stream.flush()?;
                while !self.closed.load(Ordering::SeqCst) {
                    thread::sleep(Duration::from_millis(20));
                }
                Ok(())
            }
            _ => stream.write_all(body),
        }
    }
}

fn head(stream: &mut TcpStream, status: u16, length: usize, extra: &str) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status} Status\r\nContent-Length: {length}\r\nAccept-Ranges: bytes\r\n\
         {extra}Connection: close\r\n\r\n"
    )
}
