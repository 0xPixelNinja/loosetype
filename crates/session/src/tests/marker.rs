//! User text never comes out in a log, on every path that logs.

use loosetype_contracts::*;
use loosetype_testkit::*;

use super::rig::*;

#[test]
fn nothing_the_user_said_or_had_on_screen_is_logged() {
    let logs = LogCapture::start();
    let mut rig = Rig::saying(MARKER);
    rig.desktop.focus(Target {
        app_id: Some(MARKER.into()),
        app_name: Some(MARKER.into()),
        ..FakeDesktop::window(1)
    });
    rig.desktop.set_context(ContextResult::Text {
        before: MARKER.into(),
        selected: MARKER.into(),
        after: MARKER.into(),
    });
    let draft = DictionaryDraft {
        term: MARKER.into(),
        sounds_like: None,
        language: None,
    };
    rig.store.add_word(&draft, 0).unwrap();

    rig.dictate();
    rig.notes.lock().unwrap().encode_fails = Some(ErrorCode::DiskFull);
    rig.dictate();
    rig.engine.fail_next(ErrorCode::EngineCrashed);
    rig.dictate();
    rig.audio.fail_next(ErrorCode::MicrophoneBusy);
    rig.press();
    rig.release();
    rig.press();
    rig.audio.gap(20);
    rig.audio.end(EndReason::DeviceLost);
    rig.settle();
    rig.retry("missing".into());
    rig.press();
    rig.audio.play(&samples::silence(100));
    rig.advance(u64::from(limits::NO_SOUND_HINT_MS));
    rig.store.fail_next(ErrorCode::DiskFull);
    rig.audio.play(&samples::speech_like(2_000));
    rig.advance(u64::from(limits::SPOOL_EVERY_MS) * 2);
    rig.cancel();
    let events = format!("{:?}", rig.events());

    assert!(!logs.bytes().is_empty());
    assert_unmarked(&logs.bytes());
    assert_unmarked(events.as_bytes());
}
