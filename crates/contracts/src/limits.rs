//! Shared limits. Times are in milliseconds unless the name says otherwise.

pub const SAMPLE_RATE: u32 = 16_000;
pub const MAX_DICTATION_MS: u32 = 600_000;
/// Recording goes on this long after the key is up, so the last word is not cut.
pub const TAIL_MS: u32 = 250;
/// The microphone stays open this long after a dictation, so the next one starts at once.
pub const KEEP_WARM_MS: u32 = 30_000;
/// Time from key-up in which the recorder must have stopped.
pub const MAX_RELEASE_DELAY_MS: u32 = 300;

pub const CONTEXT_DEADLINE_MS: u32 = 150;
pub const CONTEXT_CHARS_EACH_SIDE: usize = 500;

/// The old clipboard comes back after this much quiet, or after the maximum.
pub const CLIPBOARD_QUIET_MS: u32 = 200;
pub const CLIPBOARD_MAX_MS: u32 = 8_000;

pub const ENGINE_START_DEADLINE_MS: u32 = 10_000;
pub const ENGINE_LOAD_DEADLINE_MS: u32 = 30_000;
pub const ENGINE_IDLE_UNLOAD_MS: u32 = 300_000;
pub const ENGINE_RETRIES: u32 = 1;

pub const DOWNLOAD_STALL_MS: u32 = 60_000;

pub const DEFAULT_RETENTION_DAYS: u16 = 14;
pub const MAX_RETENTION_DAYS: u16 = 365;
pub const MAX_AUDIO_BYTES_ON_DISK: u64 = 1_000_000_000;
/// A deleted dictation can be brought back for this long, then it is erased.
pub const UNDO_DELETE_MS: u32 = 10_000;

/// How long the host waits for a transcript before it restarts the engine.
pub fn transcribe_deadline_ms(audio_ms: u32) -> u32 {
    audio_ms.saturating_mul(2).saturating_add(10_000)
}
