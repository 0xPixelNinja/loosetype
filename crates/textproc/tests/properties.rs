#![allow(clippy::unwrap_used)]

use loosetype_contracts::*;
use loosetype_textproc::Processor;
use proptest::prelude::*;

/// Pieces that meet the rules often, mixed with any text at all.
fn text() -> impl Strategy<Value = String> {
    let piece = prop_oneof![
        8 => prop::sample::select(vec![
            "um", "Um", "uh", "UM", "äh", "euh", "5", "git", "hub", "new", "york", "city", "a",
            "b", "the", "iPhone", "new line", "New line", "new paragraph", "press enter", "换行", "。", "，", "e.g.", ".net", "ſ", "ǆ", "é", "e\u{301}", "ΟΔΟΣ", "İ",
        ])
        .prop_map(str::to_owned),
        6 => prop::sample::select(vec![
            " ", " ", " ", "  ", "\n", "\r\n", ",", ".", "?", "!", ";", ":", "…", "\"", "'", "-",
        ])
        .prop_map(str::to_owned),
        1 => any::<String>(),
    ];
    prop::collection::vec(piece, 0..24).prop_map(|pieces| pieces.concat())
}

fn language() -> impl Strategy<Value = LanguageTag> {
    prop::sample::select(vec!["en", "de", "fr", "ru", "zh"])
        .prop_map(|tag| LanguageTag::parse(tag).unwrap())
}

fn dictionary() -> impl Strategy<Value = Vec<DictionaryEntry>> {
    let word = prop::sample::select(vec![
        "um",
        "git",
        "hub",
        "GitHub",
        "git hub",
        "New York City",
        "new york",
        "york",
        ".NET",
        "net",
        "a",
        "b",
        "a b",
        "U.S.",
        "s",
        "-",
        "",
    ]);
    let entry = (word.clone(), prop::option::of(word)).prop_map(|(term, sounds)| DictionaryEntry {
        id: 0,
        term: term.into(),
        sounds_like: sounds.map(Private::from),
        language: None,
        source: EntrySource::User,
        created_at: 0,
    });
    prop::collection::vec(entry, 0..4)
}

fn clean(raw: &str, options: &CleanOptions) -> String {
    Processor.clean(&raw.into(), options).into_inner()
}

/// The words, without punctuation, case or spacing.
fn spoken(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4000))]

    #[test]
    fn cleaning_twice_changes_nothing_more(
        raw in text(), language in language(), dictionary in dictionary(),
        single_line in any::<bool>(),
    ) {
        let options = CleanOptions {
            language, cleanup: Cleanup::Light, dictionary, before: None, after: None,
            single_line,
        };
        let once = clean(&raw, &options);
        // With one line, a command at the end leaves its space, which a second pass trims.
        let kept = if single_line { once.trim_end_matches(' ') } else { once.as_str() };
        prop_assert_eq!(clean(kept, &options), kept);
        prop_assert_eq!(clean(&raw, &options), once.as_str());
        let broken = once.contains(['\n', '\r', '\u{2028}']);
        prop_assert!(!(single_line && broken));
    }

    #[test]
    fn no_word_is_added(
        raw in text(), language in language(),
        before in prop::option::of(text()), after in prop::option::of(text()),
    ) {
        let options = CleanOptions {
            language,
            cleanup: Cleanup::Light,
            dictionary: Vec::new(),
            before: before.map(Private::new),
            after: after.map(Private::new),
            single_line: false,
        };
        let mut said = spoken(&raw).into_iter();
        for word in spoken(&clean(&raw, &options)) {
            prop_assert!(said.any(|heard| heard == word), "added {word:?}");
        }
    }

    #[test]
    fn nothing_panics(
        raw in any::<String>(), other in any::<String>(), language in language(),
    ) {
        let dictionary = vec![DictionaryEntry {
            id: 0,
            term: other.as_str().into(),
            sounds_like: Some(raw.chars().take(20).collect::<String>().as_str().into()),
            language: None,
            source: EntrySource::User,
            created_at: 0,
        }];
        let context = ContextResult::Text {
            before: raw.as_str().into(),
            selected: other.as_str().into(),
            after: raw.as_str().into(),
        };
        Processor.phrases(&dictionary, &context);
        for cleanup in [Cleanup::Off, Cleanup::Light] {
            let options = CleanOptions {
                language: language.clone(), cleanup, dictionary: dictionary.clone(),
                before: Some(other.as_str().into()), after: Some(raw.as_str().into()),
                single_line: false,
            };
            clean(&raw, &options);
        }
    }
}
