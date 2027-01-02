//! Checks that every implementation of an interface must pass, the fake one included.

use loosetype_contracts::*;

use crate::{FakeClock, WavCodec, example_manifest, installed, samples};

const DAY_MS: i64 = 86_400_000;

fn record(store: &dyn Store, id: &str, started_at: i64) -> DictationId {
    let new = new_dictation(id, started_at);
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

/// `make` returns a new, empty store each time. `crash` drops a store without closing it properly
/// and opens the same data again.
pub fn store<S: Store>(make: impl Fn() -> S, crash: impl Fn(S) -> S) {
    spool_survives_a_crash(make(), &crash);
    spool_is_erased(make(), &crash);
    keep_nothing(&make());
    life_of_a_dictation(&make());
    history_pages_and_search(&make());
    deleting(&make());
    retention(&make());
    dictionary(&make());
    settings_and_packs(&make());
}

fn new_dictation(id: &str, started_at: i64) -> NewDictation {
    NewDictation {
        id: id.into(),
        started_at,
        app_id: Some("org.example.mail".into()),
        app_name: None,
        error: None,
    }
}

fn spool_survives_a_crash<S: Store>(store: S, crash: &impl Fn(S) -> S) {
    let new = new_dictation("a", FakeClock::START);
    let speech = samples::speech_like(1_000);
    let (first, second) = speech.split_at(8_000);
    store.spool(&new, first).unwrap();
    store.spool(&new, second).unwrap();
    assert!(store.unfinished().unwrap().is_empty());
    assert!(search(&store, "").is_empty());

    let store = crash(store);
    assert_eq!(store.unfinished().unwrap(), std::slice::from_ref(&new.id));
    let found = store.dictation(&new.id).unwrap();
    assert_eq!(found.state, DictationState::Recorded);
    assert_eq!(
        (found.started_at, found.duration_ms),
        (new.started_at, 1_000)
    );
    assert_eq!(found.app_id, new.app_id);
    let days = Settings::default().retention_days;
    assert_eq!(
        found.expires_at,
        expires_at(new.started_at, found.state, days)
    );
    assert!(store.audio(&new.id).is_ok());

    store.delete(&new.id, FakeClock::START).unwrap();
    let store = crash(store);
    assert!(store.unfinished().unwrap().is_empty(), "recovered twice");
}

fn spool_is_erased<S: Store>(store: S, crash: &impl Fn(S) -> S) {
    let dropped = new_dictation("dropped", FakeClock::START);
    let saved = new_dictation("saved", FakeClock::START);
    let speech = samples::speech_like(200);
    store.spool(&dropped, &speech).unwrap();
    store.drop_spool(&dropped.id).unwrap();
    store.drop_spool(&dropped.id).unwrap();
    store.spool(&saved, &speech).unwrap();
    let audio = WavCodec.encode(&speech).unwrap();
    store.save_recording(&saved, &audio, 14).unwrap();
    store.delete(&saved.id, FakeClock::START).unwrap();
    store
        .purge(FakeClock::START + i64::from(limits::UNDO_DELETE_MS))
        .unwrap();

    let store = crash(store);
    assert!(store.unfinished().unwrap().is_empty());
    for id in [&dropped.id, &saved.id] {
        assert_eq!(store.dictation(id).unwrap_err().code, ErrorCode::NotFound);
    }
}

fn keep_nothing(store: &dyn Store) {
    let start = FakeClock::START;
    let audio = WavCodec.encode(&samples::speech_like(200)).unwrap();
    let save = |id: &str, days| {
        let new = new_dictation(id, start);
        store.save_recording(&new, &audio, days).unwrap();
        new.id
    };
    let delivered = save("delivered", 0);
    store.save_delivery(&delivered, Delivery::Read).unwrap();
    assert_eq!(
        store.dictation(&delivered).unwrap_err().code,
        ErrorCode::NotFound
    );

    let lost = save("lost", 0);
    let failed = Delivery::Failed {
        code: ErrorCode::ClipboardUnavailable,
    };
    store.save_delivery(&lost, failed).unwrap();
    assert_eq!(
        store.dictation(&lost).unwrap().state,
        DictationState::Failed
    );
    assert_eq!(store.purge(start + DAY_MS - 1).unwrap(), 0);
    assert_eq!(store.purge(start + DAY_MS).unwrap(), 1);

    let earlier = save("earlier", 14);
    store.save_delivery(&earlier, Delivery::Read).unwrap();
    save("waiting", 14);
    assert_eq!(store.count_expired(0, start).unwrap(), 1);
    store.set_retention(0).unwrap();
    assert_eq!(store.purge(start).unwrap(), 1);
    assert_eq!(search(store, ""), [DictationId::from("waiting")]);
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

    store.add_word(&draft("Zürich"), FakeClock::START).unwrap();
    let before = store.dictionary().unwrap();
    store.remove_word(word.id).unwrap();
    store.undo_remove_word(word.id).unwrap();
    assert_eq!(store.dictionary().unwrap(), before, "the old place");
    let undone_twice = store.undo_remove_word(word.id).unwrap_err();
    assert_eq!(undone_twice.code, ErrorCode::NotFound);

    store.remove_word(word.id).unwrap();
    store.add_word(&draft("priya"), FakeClock::START).unwrap();
    let repeated = store.undo_remove_word(word.id).unwrap_err();
    assert_eq!(repeated.code, ErrorCode::InvalidInput);
    for word in store.dictionary().unwrap() {
        store.remove_word(word.id).unwrap();
    }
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
