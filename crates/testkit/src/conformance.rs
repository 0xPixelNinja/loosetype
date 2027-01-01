//! Checks that every implementation of an interface must pass, the fake one included.

use loosetype_contracts::*;

use crate::{FakeClock, WavCodec, example_manifest, installed, samples};

const DAY_MS: i64 = 86_400_000;

fn record(store: &dyn Store, id: &str, started_at: i64) -> DictationId {
    let new = NewDictation {
        id: id.into(),
        started_at,
        app_id: None,
        app_name: None,
        error: None,
    };
    let audio = WavCodec.encode(&samples::speech_like(200)).unwrap();
    store.save_recording(&new, &audio, 14).unwrap();
    new.id
}

fn transcribe(store: &dyn Store, id: &DictationId, original: &str, cleaned: Option<&str>) {
    let transcript = Transcript {
        text: original.into(),
        language: LanguageTag::parse("en").unwrap(),
        took_ms: 1,
    };
    let pack = installed(example_manifest().packs.remove(1));
    store
        .save_transcript(id, &transcript, cleaned.map(Private::from).as_ref(), &pack)
        .unwrap();
}

fn search(store: &dyn Store, text: &str) -> Vec<DictationId> {
    let query = HistoryQuery {
        search: text.into(),
        ..HistoryQuery::default()
    };
    store
        .history(&query)
        .unwrap()
        .items
        .into_iter()
        .map(|d| d.id)
        .collect()
}

/// `make` returns a new, empty store each time.
pub fn store<S: Store>(make: impl Fn() -> S) {
    life_of_a_dictation(&make());
    history_pages_and_search(&make());
    deleting(&make());
    retention(&make());
    dictionary(&make());
    settings_and_packs(&make());
}

fn life_of_a_dictation(store: &dyn Store) {
    let id = record(store, "a", FakeClock::START);
    assert_eq!(store.unfinished().unwrap(), std::slice::from_ref(&id));
    assert_eq!(store.audio(&id).unwrap().duration_ms, 200);

    transcribe(store, &id, "um hello", Some("hello"));
    assert!(store.unfinished().unwrap().is_empty());
    let delivery = Delivery::CopiedOnly {
        reason: CopyReason::WindowChanged,
    };
    store.save_delivery(&id, delivery).unwrap();
    let saved = store.dictation(&id).unwrap();
    assert_eq!(saved.state, DictationState::Delivered);
    assert_eq!(saved.delivery, Some(delivery));
    assert_eq!(saved.original, Some("um hello".into()));
    assert_eq!(saved.cleaned, Some("hello".into()));

    assert_eq!(store.context(&id).unwrap(), None);
    let context = ContextResult::Skipped {
        reason: SkipReason::Terminal,
    };
    store.save_context(&id, &context).unwrap();
    assert_eq!(store.context(&id).unwrap(), Some(context));

    let failed = record(store, "b", FakeClock::START);
    store
        .save_failure(&failed, ErrorCode::EngineCrashed)
        .unwrap();
    assert_eq!(
        store.dictation(&failed).unwrap().error,
        Some(ErrorCode::EngineCrashed)
    );
    assert!(store.audio(&failed).is_ok());

    let missing = "missing".into();
    assert_eq!(
        store.dictation(&missing).unwrap_err().code,
        ErrorCode::NotFound
    );
    assert_eq!(
        store.save_delivery(&missing, delivery).unwrap_err().code,
        ErrorCode::NotFound
    );
}

fn history_pages_and_search(store: &dyn Store) {
    let texts = [
        "开会时间",
        "GRÜSSE an alle",
        "مرحبا بكم",
        "100% sure",
        "plain",
    ];
    let ids: Vec<_> = texts
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let id = record(store, &format!("id-{i}"), FakeClock::START + i as i64);
            transcribe(store, &id, text, None);
            id
        })
        .collect();

    let first = HistoryQuery {
        limit: 3,
        ..HistoryQuery::default()
    };
    let page = store.history(&first).unwrap();
    assert!(page.has_more);
    let shown: Vec<_> = page.items.iter().map(|d| d.id.clone()).collect();
    assert_eq!(shown, [ids[4].clone(), ids[3].clone(), ids[2].clone()]);
    let rest = HistoryQuery {
        before: shown.last().cloned(),
        ..first
    };
    let page = store.history(&rest).unwrap();
    assert_eq!((page.items.len(), page.has_more), (2, false));

    assert_eq!(search(store, "开会"), [ids[0].clone()]);
    assert_eq!(search(store, "grüsse"), [ids[1].clone()]);
    assert_eq!(search(store, "مرحبا"), [ids[2].clone()]);
    assert_eq!(search(store, "%"), [ids[3].clone()]);
    assert!(search(store, "nothing like it").is_empty());
}

fn deleting(store: &dyn Store) {
    let now = FakeClock::START;
    let undo_ms = i64::from(limits::UNDO_DELETE_MS);
    let id = record(store, "a", now);
    store.delete(&id, now).unwrap();
    assert!(search(store, "").is_empty());
    assert!(store.audio(&id).is_err());
    assert!(store.unfinished().unwrap().is_empty());
    assert_eq!(store.purge(now + undo_ms - 1).unwrap(), 0);
    store.undo_delete(&id).unwrap();
    assert!(store.audio(&id).is_ok());

    store.delete(&id, now).unwrap();
    assert_eq!(store.purge(now + undo_ms).unwrap(), 1);
    assert_eq!(
        store.undo_delete(&id).unwrap_err().code,
        ErrorCode::NotFound
    );

    record(store, "b", now);
    store.delete_all().unwrap();
    assert!(search(store, "").is_empty());
}

fn retention(store: &dyn Store) {
    let start = FakeClock::START;
    record(store, "old", start);
    record(store, "new", start + 10 * DAY_MS);
    let now = start + 12 * DAY_MS;
    assert_eq!(store.purge(now).unwrap(), 0);
    assert_eq!(store.count_expired(7, now).unwrap(), 1);
    store.set_retention(7).unwrap();
    assert_eq!(store.purge(now).unwrap(), 1);
    assert_eq!(search(store, ""), [DictationId::from("new")]);
    assert_eq!(
        store.purge(start).unwrap(),
        0,
        "a clock set back deletes nothing"
    );
}

fn dictionary(store: &dyn Store) {
    let draft = |term: &str| DictionaryDraft {
        term: term.into(),
        sounds_like: None,
        language: None,
    };
    let word = store.add_word(&draft("Priya"), FakeClock::START).unwrap();
    for refused in ["priya", "", "  "] {
        let error = store
            .add_word(&draft(refused), FakeClock::START)
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput, "{refused:?}");
    }
    let changed = store.change_word(word.id, &draft("PRIYA")).unwrap();
    assert_eq!((changed.id, changed.term), (word.id, "PRIYA".into()));
    store.remove_word(word.id).unwrap();
    assert!(store.dictionary().unwrap().is_empty());
}

fn settings_and_packs(store: &dyn Store) {
    let mut settings = store.settings().unwrap();
    assert_eq!(settings, Settings::default());
    settings.apply(SettingChange::RetentionDays(3));
    store.save_settings(&settings).unwrap();
    assert_eq!(store.settings().unwrap(), settings);

    let pack = installed(example_manifest().packs.remove(1));
    store.save_installed_pack(&pack).unwrap();
    store.save_installed_pack(&pack).unwrap();
    assert_eq!(
        store.installed_packs().unwrap(),
        std::slice::from_ref(&pack)
    );
    store
        .remove_installed_pack(&pack.pack.id, &pack.pack.version)
        .unwrap();
    assert!(store.installed_packs().unwrap().is_empty());
}
