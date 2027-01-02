//! Random events in random order, with jobs that run late or not yet. Whatever happens, the
//! session ends up at rest with the microphone closed and no recording lost.

use loosetype_contracts::*;
use loosetype_testkit::*;

use super::rig::*;
use crate::capture::{ARMING_DEADLINE_MS, FINISHING_DEADLINE_MS};
use crate::message::{Command, Msg};

const SEQUENCES: u64 = 3_000;
const STEPS: u32 = 80;

/// Xorshift. The seed of a failing run is in its message.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

/// The weights favour what carries a dictation forward, so that the late phases are reached.
fn act(rig: &mut Rig, dice: &mut Dice) {
    let now = rig.clock.mono_ms();
    match dice.roll(100) {
        0..=8 => rig.keys.press(BindingId::Dictate, now),
        9..=15 => rig.keys.release(BindingId::Dictate, now),
        16 => rig.keys.release_unseen(BindingId::Dictate),
        17 => rig.keys.lose(LostReason::Sleep),
        18 => rig.keys.press(BindingId::Cancel, now),
        19..=31 => rig.audio.play(&samples::speech_like(40)),
        32 => rig.audio.end(EndReason::DeviceLost),
        33..=36 => {
            let press_to_stop = dice.roll(2) == 0;
            let _ = rig.core.command(Command::Start { press_to_stop });
        }
        37..=40 => {
            let command = match dice.roll(3) {
                0 => Command::KeepListening,
                1 => Command::Stop,
                _ => Command::Cancel,
            };
            rig.core.command(command).unwrap();
        }
        41..=42 => {
            if let Some(dictation) = rig.history().first() {
                let id = dictation.id.clone();
                let language = (dice.roll(2) == 0).then(|| LanguageTag::parse("uk").unwrap());
                let _ = rig.core.command(Command::Retry { id, language });
            }
        }
        43 => {
            if let BarState::Cancelled { id } = rig.core.bar.clone() {
                let _ = rig.core.command(Command::UndoCancel(id));
            } else if let Some(hint) = hint_on(&rig.core.bar) {
                let mut settings = rig.core.settings.clone();
                settings.press_mode = match hint {
                    Hint::HoldToTalk | Hint::NowHold => PressMode::Toggle,
                    Hint::StillListening | Hint::NowPress => PressMode::Hold,
                };
                rig.core.handle(Msg::Settings(settings));
            }
        }
        82 => rig.keys.press_other(now),
        83 => {
            let mut settings = rig.core.settings.clone();
            let language = ["en", "uk", "de"][dice.roll(3) as usize];
            settings.dictation_languages = vec![LanguageTag::parse(language).unwrap()];
            rig.core.handle(Msg::Settings(settings));
        }
        84 => rig.audio.fail_opening(ErrorCode::MicrophoneDenied),
        85 => {
            rig.spool_may_stay = true;
            rig.store.fail_next(ErrorCode::DiskFull);
        }
        44..=46 => rig.desktop.focus(FakeDesktop::window(1 + dice.roll(2))),
        47 => rig.desktop.focus(Target {
            password: Known::Yes,
            ..FakeDesktop::window(1)
        }),
        48 => rig.engine.fail_next(ErrorCode::EngineCrashed),
        49 => rig.audio.fail_next(ErrorCode::MicrophoneBusy),
        50 => {
            let mut settings = rig.core.settings.clone();
            settings.press_mode = if dice.roll(2) == 0 {
                PressMode::Hold
            } else {
                PressMode::Toggle
            };
            rig.core.handle(Msg::Settings(settings));
        }
        51..=55 => rig.clock.advance(dice.roll(400)),
        56 => rig.clock.advance(dice.roll(6_000)),
        57 => {
            rig.spool_may_stay = true;
            rig.notes.lock().unwrap().encode_fails = Some(ErrorCode::DiskFull);
        }
        // A job finishes.
        58..=79 | 86..=99 => {
            if let Some(job) = rig.jobs.next_job() {
                job();
            }
        }
        _ => rig.deliver_one(),
    }
    // What was said is heard at once, one message late, or later still.
    match dice.roll(4) {
        0 => {}
        1 => rig.deliver_one(),
        _ => rig.deliver_messages(),
    }
}

fn hint_on(bar: &BarState) -> Option<Hint> {
    match bar {
        BarState::Hint { hint }
        | BarState::Listening {
            hint: Some(ListeningHint::Help { hint }),
            ..
        } => Some(*hint),
        _ => None,
    }
}

/// Each hint fits the mode, and only its own one is seen while listening.
fn hint_fits(rig: &Rig) -> bool {
    let listening = rig.core.listening_state().is_some();
    let holds = rig.core.settings.press_mode == PressMode::Hold;
    match hint_on(&rig.core.bar) {
        None => true,
        Some(Hint::HoldToTalk) => holds && !listening,
        Some(Hint::StillListening) => !holds && listening,
        Some(Hint::NowPress) => !holds,
        Some(Hint::NowHold) => holds,
    }
}

fn rest(rig: &mut Rig) {
    rig.keys.release(BindingId::Dictate, rig.clock.mono_ms());
    rig.settle();
    rig.command(Command::Stop).unwrap();
    let shown = u64::from(limits::BAR_ACTION_MS);
    for ms in [ARMING_DEADLINE_MS, FINISHING_DEADLINE_MS, shown] {
        rig.advance(ms);
    }
}

#[test]
fn any_order_of_events_ends_at_rest() {
    let mut hinted = Vec::new();
    for seed in 1..=SEQUENCES {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut rig = Rig::new();
        for step in 0..STEPS {
            act(&mut rig, &mut dice);
            let played = rig.sounds.played();
            let count = |wanted| played.iter().filter(|cue| **cue == wanted).count();
            assert!(
                count(Cue::Stopped) <= count(Cue::Started),
                "seed {seed}, step {step}"
            );
            let recording = rig.core.recording().is_some();
            let phase = rig.phase();
            assert!(
                recording || !rig.audio.is_open(),
                "seed {seed}, step {step}, {phase:?}"
            );
            assert!(
                hint_fits(&rig),
                "seed {seed}, step {step}: {:?}",
                rig.core.bar
            );
            assert!(
                rig.core.waiting() <= limits::MAX_WAITING,
                "seed {seed}, step {step}"
            );
        }
        rest(&mut rig);
        let mut hints: Vec<Hint> = rig.bars().iter().filter_map(hint_on).collect();
        hints.dedup();
        hinted.append(&mut hints);
        assert!(
            rig.core.dictations.is_empty(),
            "seed {seed}: stuck {:?} processing {:?}",
            rig.core
                .dictations
                .iter()
                .map(|d| (d.run, d.phase, d.capture.is_some(), d.ready.is_some()))
                .collect::<Vec<_>>(),
            rig.core.processing
        );
        assert!(!rig.core.needs_ticks(), "seed {seed}: never at rest");
        assert!(!rig.audio.is_open(), "seed {seed}: microphone left open");
        assert_eq!(rig.core.bar, BarState::Idle, "seed {seed}");
        assert!(
            rig.store.unfinished().unwrap().is_empty(),
            "seed {seed}: a recording was left behind"
        );
        // Only a save that failed lets recognition run on audio that is not on disk.
        let unsaved = rig.notes.lock().unwrap().unsaved_audio;
        assert!(!unsaved || rig.spool_may_stay, "seed {seed}");
        if !rig.spool_may_stay {
            let left = rig.crash().unfinished().unwrap();
            assert!(left.is_empty(), "seed {seed}: a spool was left behind");
        }
    }
    for hint in [
        Hint::HoldToTalk,
        Hint::StillListening,
        Hint::NowPress,
        Hint::NowHold,
    ] {
        assert!(hinted.contains(&hint), "{hint:?} was never reached");
    }
}
