use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use tracing::subscriber::DefaultGuard;
use tracing_subscriber::fmt::MakeWriter;

/// Put this wherever user text goes in a test. It must never come out in a log, an error, a
/// panic message or a report.
pub const MARKER: &str = "violet walrus reads the ledger";

pub fn assert_unmarked(output: &[u8]) {
    let text = String::from_utf8_lossy(output).to_lowercase();
    for word in MARKER.split(' ').filter(|w| w.len() > 4) {
        assert!(!text.contains(word), "user text leaked: {word}");
    }
}

/// Collects everything logged on this thread, at every level, while it lives.
pub struct LogCapture {
    buffer: Buffer,
    _guard: DefaultGuard,
}

impl LogCapture {
    pub fn start() -> Self {
        let buffer = Buffer::default();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(buffer.clone())
            .finish();
        Self {
            buffer,
            _guard: tracing::subscriber::set_default(subscriber),
        }
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.buffer.0.lock().unwrap().clone()
    }
}

#[derive(Clone, Default)]
struct Buffer(Arc<Mutex<Vec<u8>>>);

impl Write for Buffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Buffer {
    type Writer = Self;

    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}
