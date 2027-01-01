//! Other keys, the spool, hints, languages and what is kept.

use loosetype_contracts::*;
use loosetype_testkit::*;

use super::rig::*;

fn english() -> LanguageTag {
    LanguageTag::parse("en").unwrap()
}

fn tag(language: &str) -> LanguageTag {
    LanguageTag::parse(language).unwrap()
}

fn listening_for(rig: &mut Rig, ms: u32) {
    rig.press();
    rig.say(ms);
}

fn hint(rig: &Rig) -> Option<ListeningHint> {
    match &rig.core.bar {
        BarState::Listening { hint, .. } => hint.clone(),
        other => panic!("not listening: {other:?}"),
    }
}

#[test]
fn another_key_soon_after_a_lone_modifier_cancels_without_a_word() {
    for heard in [false, true] {
        let mut rig = Rig::new();
        rig.press();
        if heard {
            rig.say(2_000);
        }
        rig.keys.press_other(u64::from(limits::OTHER_KEY_CANCEL_MS));
        rig.settle();
        rig.release();
        assert!(!rig.audio.is_open());
        assert!(rig.history().is_empty());
        assert_eq!(rig.core.bar, BarState::Idle);
        assert!(
            !rig.bars()
                .iter()
                .any(|b| matches!(b, BarState::Cancelled { .. }))
        );
        assert_eq!(rig.crash().unfinished().unwrap(), []);
    }
}

#[test]
fn another_key_later_is_ignored() {
    let mut rig = Rig::new();
    listening_for(&mut rig, 500);
    rig.keys
        .press_other(u64::from(limits::OTHER_KEY_CANCEL_MS) + 1);
    rig.settle();
    assert_eq!(rig.phase(), Phase::Listening);
}

/// Talks for a while, half a second at a time, as the looks go by.
fn talk_for(rig: &mut Rig, halves: u32) {
    for _ in 0..halves {
        rig.audio.play(&samples::speech_like(500));
        rig.advance(500);
    }
}

#[test]
fn a_killed_app_finds_what_was_spooled() {
    let mut rig = Rig::new();
    rig.press();
    rig.say(20);
    talk_for(&mut rig, 6);
    let store = rig.crash();
    let left = store.unfinished().unwrap();
    assert_eq!(left.len(), 1);
    let seconds = store.audio(&left[0]).unwrap().duration_ms;
    assert!((2_000..=3_100).contains(&seconds), "{seconds}");
}

#[test]
fn nothing_is_spooled_while_arming_or_for_a_password_field() {
    let mut rig = Rig::new();
    rig.press();
    rig.advance(3_000);
    assert_eq!(rig.crash().unfinished().unwrap(), []);

    let mut rig = Rig::new();
    listening_for(&mut rig, 20);
    rig.desktop.focus(Target {
        password: Known::Yes,
        ..FakeDesktop::window(1)
    });
    talk_for(&mut rig, 4);
    assert_eq!(rig.crash().unfinished().unwrap(), []);
}

#[test]
fn a_saved_recording_leaves_no_spool() {
    let mut rig = Rig::new();
    listening_for(&mut rig, 20);
    talk_for(&mut rig, 4);
    rig.release();
    let id = rig.history()[0].id.clone();
    let store = rig.crash();
    assert_eq!(store.unfinished().unwrap(), []);
    assert_eq!(
        store.dictation(&id).unwrap().state,
        DictationState::Delivered
    );
}

#[test]
fn silence_names_the_open_microphone_until_something_is_heard() {
    let mut rig = Rig::new();
    rig.press();
    rig.audio.play(&samples::silence(100));
    rig.settle();
    rig.advance(u64::from(limits::NO_SOUND_HINT_MS) - TICK_MS);
    assert_eq!(hint(&rig), None);
    rig.advance(TICK_MS);
    let microphone = FakeAudio::device().name;
    assert_eq!(hint(&rig), Some(ListeningHint::NoSound { microphone }));
    rig.audio.play(&samples::speech_like(100));
    rig.settle();
    assert_eq!(hint(&rig), None);
}

#[test]
fn the_last_minute_is_announced() {
    let mut rig = Rig::new();
    listening_for(&mut rig, 500);
    let until = limits::MAX_DICTATION_MS - limits::TIME_WARNING_MS;
    rig.clock.advance(u64::from(until));
    rig.settle();
    assert_eq!(hint(&rig), Some(ListeningHint::TimeAlmostUp));
}

#[test]
fn a_microphone_that_fails_to_open_later_is_reported() {
    let mut rig = Rig::new();
    rig.audio.fail_opening(ErrorCode::MicrophoneMissing);
    rig.press();
    assert_eq!(rig.core.bar, BarState::NoMicrophone);
    assert!(!rig.phase().is_active());
    rig.advance(u64::from(limits::BAR_ACTION_MS) - TICK_MS);
    assert_eq!(rig.core.bar, BarState::NoMicrophone);
    rig.advance(TICK_MS);
    assert_eq!(rig.core.bar, BarState::Idle);
    assert!(!rig.core.needs_ticks());
}

#[test]
fn the_language_is_the_one_chosen_when_the_recording_ends() {
    let mut rig = Rig::new();
    listening_for(&mut rig, 500);
    rig.engine.unload();
    rig.change_settings(|s| s.dictation_languages = vec![tag("uk"), english()]);
    assert!(rig.engine.is_loaded(), "loaded while still talking");
    assert_eq!(
        rig.core.bar,
        BarState::Listening {
            language: tag("uk"),
            press_to_stop: false,
            hint: None
        }
    );
    rig.release();
    assert_eq!(rig.history()[0].language, Some(tag("uk")));
}

#[test]
fn a_change_after_the_end_does_not_reach_back() {
    let mut rig = Rig::new();
    listening_for(&mut rig, 500);
    rig.let_go();
    let job = rig.stall_job("save");
    rig.core.handle(crate::message::Msg::Settings(Settings {
        dictation_languages: vec![tag("uk")],
        ..rig.core.settings.clone()
    }));
    job.finish(&mut rig);
    assert_eq!(rig.history()[0].language, Some(english()));
}

#[test]
fn a_language_without_a_pack_is_shown_and_the_recording_kept() {
    let mut rig = Rig::new();
    listening_for(&mut rig, 500);
    rig.change_settings(|s| s.dictation_languages = vec![tag("de"), english()]);
    assert_eq!(
        rig.core.bar,
        BarState::LanguageMissing {
            language: tag("de")
        }
    );
    rig.advance(u64::from(limits::BAR_ACTION_MS));
    assert!(matches!(rig.core.bar, BarState::Listening { .. }));
    rig.release();
    let saved = rig.history().remove(0);
    assert_eq!(saved.error, Some(ErrorCode::LanguageMissing));
    assert!(saved.has_audio);

    let language = Some(english());
    let id = saved.id.clone();
    rig.command(crate::message::Command::Retry { id, language })
        .unwrap();
    let retried = rig.store.dictation(&saved.id).unwrap();
    assert_eq!(retried.language, Some(english()));
    assert_eq!(rig.desktop.clipboard(), Some("hello there".into()));
}

#[test]
fn cleanup_is_told_the_text_around_the_cursor_only_for_a_paste() {
    let mut rig = Rig::new();
    rig.desktop.set_context(ContextResult::Text {
        before: "Dear ".into(),
        selected: "".into(),
        after: " and co".into(),
    });
    rig.dictate();
    rig.press();
    rig.say(500);
    let id = rig.history()[0].id.clone();
    rig.release();
    rig.retry(id);
    let around = rig.notes.lock().unwrap().around.clone();
    let told = (Some("Dear ".into()), Some(" and co".into()));
    assert_eq!(around, [told.clone(), told, (None, None)]);
}

#[test]
fn keeping_nothing_still_types_and_leaves_no_history() {
    let mut rig = Rig::new();
    rig.change_settings(|s| s.retention_days = 0);
    rig.dictate();
    assert_eq!(rig.desktop.typed().len(), 1);
    assert!(matches!(rig.core.bar, BarState::Typed { .. }));
    assert!(rig.history().is_empty());
}

#[test]
fn a_retry_asked_for_while_talking_leaves_the_recording_alone() {
    let mut rig = Rig::new();
    rig.dictate();
    let id = rig.history()[0].id.clone();
    listening_for(&mut rig, 500);
    let before = rig.events().len();
    rig.retry(id);
    assert!(matches!(rig.core.bar, BarState::Listening { .. }));
    rig.say(100);
    assert!(
        rig.events()[before..]
            .iter()
            .any(|e| matches!(e, AppEvent::Level { .. }))
    );
}

#[test]
fn a_cancel_without_a_word_leaves_the_message_before_it() {
    let mut rig = Rig::new();
    rig.dictate();
    let typed = rig.core.bar.clone();
    rig.press();
    rig.keys.press_other(0);
    rig.settle();
    assert_eq!(rig.core.bar, typed);
}

#[test]
fn cleanup_keeps_to_one_line_where_the_field_does() {
    let mut rig = Rig::new();
    rig.dictate();
    rig.desktop.focus(Target {
        multiline: Known::No,
        ..FakeDesktop::window(1)
    });
    rig.dictate();
    assert_eq!(rig.notes.lock().unwrap().single_line, [false, true]);
}
