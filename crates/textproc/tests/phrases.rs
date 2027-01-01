#![allow(clippy::unwrap_used)]

use loosetype_contracts::*;
use loosetype_testkit::{LogCapture, MARKER, assert_unmarked};
use loosetype_textproc::Processor;

fn entry(term: &str) -> DictionaryEntry {
    DictionaryEntry {
        id: 0,
        term: term.into(),
        sounds_like: Some(term.into()),
        language: None,
        source: EntrySource::User,
        created_at: 0,
    }
}

fn phrases(words: &[&str], before: &str, selected: &str, after: &str) -> Vec<String> {
    let dictionary: Vec<_> = words.iter().map(|word| entry(word)).collect();
    let context = ContextResult::Text {
        before: before.into(),
        selected: selected.into(),
        after: after.into(),
    };
    Processor
        .phrases(&dictionary, &context)
        .into_iter()
        .map(Private::into_inner)
        .collect()
}

#[test]
fn dictionary_first_then_the_nearest_names() {
    let found = phrases(
        &["Loosetype", " loosetype ", ""],
        "Hello Marek, I'm meeting Priya Nair. Then we call Ada's team about the iPhone",
        "with Loosetype and Tomas",
        " and NASA.",
    );
    assert_eq!(
        found,
        [
            "Loosetype",
            "iPhone",
            "Ada",
            "Priya Nair",
            "Marek",
            "Tomas",
            "NASA"
        ]
    );
}

#[test]
fn code_addresses_and_sentence_starts_are_not_names() {
    let found = phrases(
        &[],
        "The End. Next see https://Example.com/A and Foo_Bar V2",
        "",
        "",
    );
    assert_eq!(found, ["End"]);
}

#[test]
fn a_word_cut_off_by_the_reader_is_left_out() {
    let after = format!("{} Alice and Rober", "a".repeat(500));
    assert_eq!(phrases(&[], "", "", &after), ["Alice"]);
}

#[test]
fn the_list_is_bounded() {
    let many: Vec<String> = (0..300).map(|n| format!("Word{n}")).collect();
    let words: Vec<&str> = many.iter().map(String::as_str).collect();
    assert_eq!(phrases(&words, "see Ada", "", "").len(), 100);
    let names: String = (b'a'..=b'z')
        .flat_map(|a| (b'a'..=b'z').map(move |b| format!("and N{}{}, ", a as char, b as char)))
        .collect();
    assert_eq!(phrases(&[], &names, "", "").len(), 30);
}

#[test]
fn no_text_gives_only_the_dictionary() {
    let found = Processor.phrases(&[entry("Ada")], &ContextResult::TimedOut);
    assert_eq!(found, [Private::from("Ada")]);
}

#[test]
fn user_text_stays_private() {
    let logs = LogCapture::start();
    let found = phrases(&[MARKER], MARKER, MARKER, MARKER);
    assert!(!found.is_empty());
    let options = CleanOptions {
        language: LanguageTag::parse("en").unwrap(),
        cleanup: Cleanup::Light,
        dictionary: vec![entry(MARKER)],
        before: Some(MARKER.into()),
        after: Some(MARKER.into()),
        single_line: false,
    };
    let cleaned = Processor.clean(&MARKER.into(), &options);
    let returned = format!(
        "{cleaned:?} {:?} {options:?}",
        Processor.phrases(&options.dictionary, &ContextResult::Unavailable)
    );
    assert_unmarked(returned.as_bytes());
    assert_unmarked(&logs.bytes());
}
