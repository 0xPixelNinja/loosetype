#![allow(clippy::unwrap_used)]

use loosetype_contracts::*;
use loosetype_textproc::Processor;

fn options(language: &str) -> CleanOptions {
    CleanOptions {
        language: LanguageTag::parse(language).unwrap(),
        cleanup: Cleanup::Light,
        dictionary: Vec::new(),
        before: None,
        after: None,
        single_line: false,
    }
}

fn run(raw: &str, options: &CleanOptions) -> Option<String> {
    Processor
        .before_enter(&raw.into(), options)
        .map(Private::into_inner)
}

fn check(language: &str, cases: &[(&str, &str)]) {
    for (raw, before) in cases {
        let found = run(raw, &options(language));
        assert_eq!(found.as_deref(), Some(*before), "{language}: {raw:?}");
    }
}

#[test]
fn the_last_words_set_off_are_the_command() {
    check(
        "en",
        &[
            ("See you at five. Press enter.", "See you at five."),
            ("See you at five, press enter", "See you at five"),
            ("Are you there? press Enter. \n", "Are you there?"),
            ("First line\nPress enter", "First line"),
            ("Press enter.", ""),
            ("press enter", ""),
            ("Done. Press enter. Press enter.", "Done. Press enter."),
            ("He said \"stop.\" Press enter.", "He said \"stop.\""),
        ],
    );
}

#[test]
fn any_doubt_keeps_the_words() {
    for text in [
        "",
        "I told him to press enter.",
        "I told him to press enter",
        "Then press enter.",
        "Press enter to go on.",
        "Press enter. Then wait.",
        "Type your name, press enter, and wait.",
        "Did you press enter?",
        "Done. Press enter?",
        "Done. Press enter!",
        "Done. \"Press enter.\"",
        "The button says: press enter.",
        "Open file.press enter",
        "Done. Press enter.txt",
        "Done. Press, enter.",
        "Done. Press entering.",
        "Done. New line.",
    ] {
        assert_eq!(run(text, &options("en")), None, "{text:?}");
    }
}

#[test]
fn each_language() {
    check("de", &[("Bis morgen. Enter drücken.", "Bis morgen.")]);
    check("de", &[("Bis morgen, drücke Enter", "Bis morgen")]);
    check("es", &[("Hasta luego. Presiona Enter.", "Hasta luego.")]);
    check("es", &[("Hasta luego. Pulsa Intro.", "Hasta luego.")]);
    check("fr", &[("À demain. Appuie sur Entrée.", "À demain.")]);
    check("fr", &[("À demain. Appuyez sur entrée.", "À demain.")]);
    check("it", &[("A domani. Premi Invio.", "A domani.")]);
    check("nl", &[("Tot morgen. Druk op enter.", "Tot morgen.")]);
    check("pt", &[("Até logo. Pressione Enter.", "Até logo.")]);
    check("ru", &[("До завтра. Нажми Enter.", "До завтра.")]);
    check("ru", &[("До завтра. Нажми энтер.", "До завтра.")]);
    check("uk", &[("До завтра. Натисни Enter.", "До завтра.")]);
    check("zh", &[("明天见。按回车。", "明天见。")]);
    check("zh", &[("明天见，按回车键。", "明天见")]);
}

#[test]
fn a_language_without_the_words_or_another_language_keeps_them() {
    assert_eq!(run("مرحبا. Press enter.", &options("ar")), None);
    assert_eq!(run("你好。请按回车。", &options("zh")), None);
    assert_eq!(run("Hallo. Press enter.", &options("de")), None);
    assert_eq!(run("Du musst Enter drücken.", &options("de")), None);
}

#[test]
fn it_never_becomes_a_line_break() {
    let text = "Done. Press enter.";
    let cleaned = Processor.clean(&text.into(), &options("en"));
    assert_eq!(cleaned.expose(), text);
}

#[test]
fn the_dictionary_can_keep_the_words() {
    let mut words = options("en");
    words.dictionary = vec![DictionaryEntry {
        id: 0,
        term: "Press Enter".into(),
        sounds_like: None,
        language: None,
        source: EntrySource::User,
        created_at: 0,
    }];
    assert_eq!(run("Done. Press enter.", &words), None);
}
