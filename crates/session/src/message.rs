use loosetype_contracts::*;

use crate::pipeline::Prepared;
use crate::save::Speech;

/// Everything that reaches the session's thread. `run` names the dictation it belongs to, so a
/// late answer for an old one is dropped.
pub(crate) enum Msg {
    Key(HotkeyEvent),
    Command(Command, Sender<Result<()>>),
    BarState(Sender<BarState>),
    /// Whether a dictation is recorded or processed.
    Busy(Sender<bool>),
    Settings(Settings),
    /// The user chose the dictation language by hand.
    LanguageChosen,
    /// The language a new dictation was surely in.
    Heard {
        run: u64,
        language: LanguageTag,
    },
    Microphone {
        run: u64,
        opened: Result<Receiver<AudioEvent>>,
    },
    Audio {
        run: u64,
        event: AudioEvent,
    },
    /// The stream ended without saying why.
    AudioClosed {
        run: u64,
    },
    MicrophoneName {
        run: u64,
        name: Private<String>,
    },
    /// The field in front at key-down.
    Field {
        run: u64,
        target: Target,
    },
    Context {
        run: u64,
        context: ContextResult,
    },
    NoLanguage {
        run: u64,
        language: LanguageTag,
    },
    /// A look at the field while listening. `samples` is how many there were when it was asked.
    Look {
        run: u64,
        target: Target,
        samples: usize,
    },
    Saved {
        run: u64,
        speech: Speech,
    },
    /// A cancel was taken back on disk, and the recording can have its turn.
    Restored {
        run: u64,
        speech: Speech,
    },
    /// A cancelled recording is on disk, deleted, and can be brought back.
    CancelKept {
        id: DictationId,
    },
    Progress {
        run: u64,
        step: Step,
    },
    /// The processing job is over, however it went.
    Done {
        run: u64,
    },
    /// The call that cancels the engine returned.
    EngineCancelled,
    HistoryChanged,
    Shutdown,
}

pub(crate) enum Command {
    Start {
        press_to_stop: bool,
    },
    KeepListening,
    Stop,
    Cancel,
    Retry {
        id: DictationId,
        language: Option<LanguageTag>,
    },
    UndoCancel(DictationId),
    /// History deletes this one, or all.
    Forget(Option<DictationId>),
}

pub(crate) enum Step {
    Transcribed,
    Cleaned(Box<Prepared>),
    Delivered {
        id: DictationId,
        delivery: Delivery,
        can_use_original: bool,
    },
    Failed {
        id: Option<DictationId>,
        code: ErrorCode,
    },
}
