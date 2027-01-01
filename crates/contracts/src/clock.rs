use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub trait Clock: Send + Sync {
    /// UTC milliseconds since 1970. It can jump when the user changes the clock.
    fn now_ms(&self) -> i64;
    /// Milliseconds that only go forward. Use it for every duration and for `HotkeyEvent`.
    fn mono_ms(&self) -> u64;
}

pub struct SystemClock(Instant);

impl Default for SystemClock {
    fn default() -> Self {
        Self(Instant::now())
    }
}

impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64)
    }

    fn mono_ms(&self) -> u64 {
        self.0.elapsed().as_millis() as u64
    }
}
