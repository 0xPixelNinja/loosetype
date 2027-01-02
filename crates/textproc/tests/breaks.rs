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

fn run(raw: &str, options: &CleanOptions) -> String {
    Processor.clean(&raw.into(), options).into_inner()
}

fn check(language: &str, cases: &[(&str, &str)]) {
    for (raw, expected) in cases {
        assert_eq!(
            run(raw, &options(language)),
            *expected,
            "{language}: {raw:?}"
        );
    }
}

#[test]
fn a_command_set_off_on_both_sides() {
    check(
        "en",
        &[
            ("Hello Bob, new line, thanks.", "Hello Bob\nThanks."),
            (
                "How are you? New line. i am well.",
                "How are you?\nI am well.",
            ),
            ("First. New paragraph. Second.", "First.\n\nSecond."),
            ("New line. Then this", "\nThen this"),
            ("And that is all. New line.", "And that is all.\n"),
            ("New line", "\n"),
            ("one, newline, two", "One\nTwo"),
            ("one. New line. New line. two", "One.\n\nTwo"),
            ("one, new paragraph, new line, two", "One\n\n\nTwo"),
            ("He said \"stop.\" New line. Go", "He said \"stop.\"\nGo"),
            ("Done. Um, new line, uh, next", "Done.\nNext"),
        ],
    );
}

#[test]
fn normal_speech_keeps_the_words() {
    for text in [
        "A new line of products.",
        "The new line is long.",
        "We launched a new line, and it sold.",
        "However, new line items appear.",
        "Please start a new paragraph.",
        "New line of products today.",
        "Did you add a new line?",
        "Is it done? New line?",
        "He typed \"new line\" twice.",
        "\"New line.\"",
        "Open file.new line.",
        "See. New line.txt is there.",
        "Wait, new, line.",
    ] {
        assert_eq!(run(text, &options("en")), text);
    }
}

#[test]
fn each_language() {
    check("de", &[("Hallo, neue Zeile, danke.", "Hallo\nDanke.")]);
    check("de", &[("Gut. Neuer Absatz. bis dann", "Gut.\n\nBis dann")]);
    check("es", &[("Hola. Nueva línea. adiós", "Hola.\nAdiós")]);
    check("es", &[("Hola. Nuevo párrafo. Adiós", "Hola.\n\nAdiós")]);
    check(
        "fr",
        &[("Bonjour, nouvelle ligne, merci", "Bonjour\nMerci")],
    );
    check(
        "fr",
        &[(
            "Une nouvelle ligne de produits.",
            "Une nouvelle ligne de produits.",
        )],
    );
    check("it", &[("Ciao. A capo. grazie", "Ciao.\nGrazie")]);
    check("it", &[("È a capo della ditta.", "È a capo della ditta.")]);
    check("nl", &[("Hoi. Nieuwe alinea. dank", "Hoi.\n\nDank")]);
    check("pt", &[("Olá, nova linha, obrigado", "Olá\nObrigado")]);
    check(
        "ru",
        &[("Привет. С новой строки. спасибо", "Привет.\nСпасибо")],
    );
    check(
        "ru",
        &[("Это новая строка в таблице.", "Это новая строка в таблице.")],
    );
    check("uk", &[("Привіт. Новий абзац. дякую", "Привіт.\n\nДякую")]);
}

#[test]
fn right_to_left_and_unspaced_scripts() {
    check("ar", &[("مرحبا، سطر جديد، شكرا", "مرحبا\nشكرا")]);
    check(
        "ar",
        &[("فتحنا سطر جديد للإنتاج.", "فتحنا سطر جديد للإنتاج.")],
    );
    check("zh", &[("你好。换行。再见。", "你好。\n再见。")]);
    check("zh", &[("请在这里换行。", "请在这里换行。")]);
    check(
        "ja",
        &[("こんにちは、改行、さようなら", "こんにちは\nさようなら")],
    );
    check(
        "ja",
        &[("改行コードを確認する。", "改行コードを確認する。")],
    );
}

#[test]
fn a_language_without_a_list_keeps_the_words() {
    check("pl", &[("Tak. New line. nie", "Tak. New line. Nie")]);
}

#[test]
fn a_field_with_one_line_gets_a_space() {
    let mut one = options("en");
    one.single_line = true;
    assert_eq!(run("Done. New paragraph. next", &one), "Done. Next");
    assert_eq!(run("shoes, new line, socks", &one), "Shoes socks");
    assert_eq!(run("New line. Next", &one), "Next");
    assert_eq!(run("shoes, new line.", &one), "Shoes ");
    assert_eq!(run("new line", &one), " ");
    assert_eq!(
        run("one\ntwo\r\nthree\u{2028}four", &one),
        "One two three four"
    );
    one.before = Some("Done.".into());
    assert_eq!(run("New line. next", &one), " Next");
}

#[test]
fn it_is_a_command_with_cleanup_off() {
    let mut off = options("en");
    off.cleanup = Cleanup::Off;
    assert_eq!(run("um, new line, thanks.", &off), "um\nThanks.");
    assert_eq!(run("a new line of it", &off), "a new line of it");
}

#[test]
fn the_dictionary_can_keep_the_words() {
    let mut words = options("en");
    words.dictionary = vec![DictionaryEntry {
        id: 0,
        term: "New Line".into(),
        sounds_like: None,
        language: None,
        source: EntrySource::User,
        created_at: 0,
    }];
    assert_eq!(
        run("I like them, new line, most", &words),
        "I like them, New Line, most"
    );
}

#[test]
fn with_text_around_the_cursor() {
    let mut inside = options("en");
    inside.before = Some("I think".into());
    inside.after = Some(" tomorrow".into());
    assert_eq!(
        run("The end. New line. we go.", &inside),
        " the end.\nWe go"
    );
}
