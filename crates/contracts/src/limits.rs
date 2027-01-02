//! Shared limits. Times are in milliseconds unless the name says otherwise.

pub const SAMPLE_RATE: u32 = 16_000;
pub const MAX_DICTATION_MS: u32 = 600_000;
/// Recording goes on this long after the key is up, so the last word is not cut.
pub const TAIL_MS: u32 = 250;
/// How long the microphone stays open after a dictation. Zero, because we tell people it is only on
/// while they dictate.
pub const KEEP_WARM_MS: u32 = 0;
/// How often a running recording is added to its spool.
pub const SPOOL_EVERY_MS: u32 = 1_000;
/// A cancelled recording at least this long can be brought back. A shorter one is dropped.
pub const CANCEL_KEEP_MS: u32 = 1_000;
/// Another key this soon after a lone modifier means a normal shortcut, not a dictation.
pub const OTHER_KEY_CANCEL_MS: u32 = 1_000;
/// Two presses that begin this close together are a double tap. An easy one takes 200 to 300 ms. A
/// press held longer is no tap and ends at its release, so only a tap has to wait out the rest.
pub const DOUBLE_TAP_MS: u32 = 400;
/// Finished recordings that are not delivered yet, the one being processed included.
pub const MAX_WAITING: usize = 3;

/// How long one call pauses the shortcuts while a new one is recorded.
pub const SHORTCUT_PAUSE_MS: u32 = 3_000;

pub const NO_SOUND_HINT_MS: u32 = 6_000;
/// The warning comes this long before `MAX_DICTATION_MS`.
pub const TIME_WARNING_MS: u32 = 60_000;
/// How long the bar shows a result that asks nothing of the user.
pub const BAR_DONE_MS: u32 = 3_500;
/// How long it shows a message that asks the user to do something.
pub const BAR_ACTION_MS: u32 = 8_000;
/// Time from key-up in which the recorder must have stopped, except after a tap.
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

/// A dictation waits no longer than this to learn its language.
pub const DETECT_DEADLINE_MS: u32 = 500;
/// After this many misses in a row the detector is left alone until the app starts again.
pub const DETECT_MISSES: u32 = 3;
/// The detector hears no more of a recording than this.
pub const DETECT_AUDIO_MS: u32 = 30_000;
/// Below this share the language counts as not sure.
pub const SURE_PERMILLE: u16 = 950;

pub const DOWNLOAD_STALL_MS: u32 = 60_000;
/// The pauses before a download that was cut off is tried again. The last one repeats, and any
/// progress starts them over.
pub const DOWNLOAD_RETRY_MS: [u32; 6] = [5_000, 15_000, 30_000, 60_000, 120_000, 300_000];

pub const DEFAULT_RETENTION_DAYS: u16 = 14;
pub const MAX_RETENTION_DAYS: u16 = 365;
pub const MAX_AUDIO_BYTES_ON_DISK: u64 = 1_000_000_000;
/// A deleted dictation can be brought back for this long, then it is erased.
pub const UNDO_DELETE_MS: u32 = 10_000;

/// How long the host waits for a transcript before it restarts the engine.
pub fn transcribe_deadline_ms(audio_ms: u32) -> u32 {
    audio_ms.saturating_mul(2).saturating_add(10_000)
}
