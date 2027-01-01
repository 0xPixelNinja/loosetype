use std::time::{Duration, Instant};

use loosetype_contracts::*;

use super::*;

fn found(store: &SqliteStore, search: &str) -> Vec<String> {
    let query = HistoryQuery {
        search: search.into(),
        ..HistoryQuery::default()
    };
    let page = store.history(&query).unwrap();
    page.items.into_iter().map(|d| d.id.0).collect()
}

#[test]
fn finds_text_in_every_script_whatever_its_case() {
    let dir = folder();
    let store = open(dir.path());
    for (id, text) in [
        ("zh", "我们明天开会"),
        ("ja", "会議はﾄｳｷｮｳであります"),
        ("ar", "مرحبا بكم في الاجتماع"),
        ("tr", "İSTANBUL'da IŞIK ve ılık su"),
        ("de", "Straße und ΟΔΟΣ"),
    ] {
        let id = record(&store, id);
        transcribe(&store, &id, text);
    }
    for (search, id) in [
        ("开会", "zh"),
        ("会", "ja"),
        ("会議", "ja"),
        ("トウキョウ", "ja"),
        ("مرحبا", "ar"),
        ("الاجتماع", "ar"),
        ("istanbul", "tr"),
        ("İstanbul", "tr"),
        ("ışık", "tr"),
        ("ILIK", "tr"),
        ("STRASSE", "de"),
        ("οδοσ", "de"),
    ] {
        assert!(found(&store, search).contains(&id.to_owned()), "{search}");
    }
    assert_eq!(found(&store, "开会"), ["zh"]);
    assert!(found(&store, "閉会").is_empty());
}

#[test]
fn wildcards_are_plain_characters() {
    let dir = folder();
    let store = open(dir.path());
    for (id, text) in [
        ("percent", "100% sure"),
        ("digits", "1000 sure"),
        ("under", "file_name"),
        ("space", "file name"),
        ("slash", r"a\b"),
    ] {
        let id = record(&store, id);
        transcribe(&store, &id, text);
    }
    assert_eq!(found(&store, "100%"), ["percent"]);
    assert_eq!(found(&store, "％"), ["percent"]);
    assert_eq!(found(&store, "e_n"), ["under"]);
    assert_eq!(found(&store, r"\"), ["slash"]);
    assert_eq!(found(&store, r"a\b"), ["slash"]);
}

#[test]
fn the_cleaned_text_is_the_one_searched() {
    let dir = folder();
    let store = open(dir.path());
    let id = record(&store, "a");
    let transcript = Transcript {
        text: "um hello".into(),
        language: LanguageTag::parse("en").unwrap(),
        took_ms: 1,
    };
    let pack = installed(example_manifest().packs.remove(1));
    let cleaned = Private::from("Hello.");
    store
        .save_transcript(&id, &transcript, Some(&cleaned), &pack)
        .unwrap();
    assert_eq!(found(&store, "hello."), ["a"]);
    assert!(found(&store, "um").is_empty());
}

#[test]
#[cfg_attr(debug_assertions, ignore = "timing needs a release build")]
fn searching_50_000_dictations_is_fast_enough_to_type_along() {
    let dir = folder();
    let store = open(dir.path());
    store
        .run(|db| {
            let tx = db.conn.transaction().unwrap();
            for n in 0..50_000 {
                let text = format!("{}{n}", "我们明天下午三点开会讨论".repeat(10));
                tx.execute(
                    "INSERT INTO dictation (id, started_at, duration_ms, state, original,
                         search_text, retention_days, expires_at)
                     VALUES (?1, 0, 1, 'transcribed', ?2, ?2, 14, 0)",
                    [format!("{n:06}"), text],
                )
                .unwrap();
            }
            tx.commit().unwrap();
            Ok(())
        })
        .unwrap();

    // Nothing found and one old row found both read the whole table.
    for (search, hits) in [("閉会", 0), ("讨论7777", 1), ("开会", 50), ("", 50)] {
        let started = Instant::now();
        assert_eq!(found(&store, search).len(), hits);
        let took = started.elapsed();
        assert!(
            took < Duration::from_millis(250),
            "{search:?} took {took:?}"
        );
    }
}
