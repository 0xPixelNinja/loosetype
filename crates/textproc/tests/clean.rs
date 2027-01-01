#![allow(clippy::unwrap_used)]

use loosetype_contracts::*;
use loosetype_textproc::Processor;

fn entry(term: &str, sounds_like: Option<&str>, language: Option<&str>) -> DictionaryEntry {
    DictionaryEntry {
        id: 0,
        term: term.into(),
        sounds_like: sounds_like.map(Private::from),
        language: language.map(|tag| LanguageTag::parse(tag).unwrap()),
        source: EntrySource::User,
        created_at: 0,
    }
}

fn run(raw: &str, language: &str, cleanup: Cleanup, dictionary: &[DictionaryEntry]) -> String {
    let options = CleanOptions {
        language: LanguageTag::parse(language).unwrap(),
        cleanup,
        dictionary: dictionary.to_vec(),
        before: None,
        after: None,
        single_line: false,
    };
    Processor.clean(&raw.into(), &options).into_inner()
}

fn check(language: &str, cases: &[(&str, &str)]) {
    for (raw, expected) in cases {
        let cleaned = run(raw, language, Cleanup::Light, &[]);
        assert_eq!(cleaned, *expected, "{language}: {raw:?}");
        assert_eq!(run(&cleaned, language, Cleanup::Light, &[]), cleaned);
    }
}

#[test]
fn english() {
    check(
        "en-US",
        &[
            (
                "um so I think, uh, we should go",
                "So I think, we should go",
            ),
            ("Um, hello there.", "Hello there."),
            ("we are done, um.", "We are done."),
            ("I went home umm. then I slept", "I went home. Then I slept"),
            ("I like it so well", "I like it so well"),
            (
                "it was very very good, he had had enough",
                "It was very very good, he had had enough",
            ),
            ("uh-huh, mm, hmm, er", "Uh-huh, mm, hmm, er"),
            ("the gap is 5 um wide", "The gap is 5 um wide"),
            ("I study at UM", "I study at UM"),
            ("did you say \"um\" or um?", "Did you say \"um\" or um?"),
            ("hello   world , how are you ?", "Hello world, how are you?"),
            (
                "first line\num second line\r\nthird",
                "First line\nsecond line\r\nthird",
            ),
            (
                "fruit, e.g. apples, etc. and more",
                "Fruit, e.g. apples, etc. and more",
            ),
            ("wait... what", "Wait... what"),
            ("um", ""),
            ("", ""),
        ],
    );
}

#[test]
fn german_keeps_um() {
    check(
        "de",
        &[(
            "äh ich komme um acht, ähm, zu dir",
            "Ich komme um acht, zu dir",
        )],
    );
}

#[test]
fn portuguese_keeps_um_and_e() {
    check("pt-BR", &[("ãh é um carro", "É um carro")]);
}

#[test]
fn spanish() {
    check(
        "es",
        &[(
            "ehm vale, em, ¿vienes mañana? sí",
            "Vale, ¿vienes mañana? Sí",
        )],
    );
}

#[test]
fn french_keeps_the_space_before_a_question_mark() {
    check(
        "fr",
        &[("euh tu viens , heu, demain ?", "Tu viens, demain ?")],
    );
}

#[test]
fn italian() {
    check("it", &[("ehm sono qui, uhm, adesso", "Sono qui, adesso")]);
}

#[test]
fn dutch() {
    check("nl", &[("uh ik kom, ehm, morgen", "Ik kom, morgen")]);
}

#[test]
fn russian() {
    check(
        "ru",
        &[
            ("эм ну вот, э-э, я думаю. да", "Ну вот, я думаю. Да"),
            ("длина 5 мм", "Длина 5 мм"),
        ],
    );
}

#[test]
fn ukrainian() {
    check("uk", &[("ем я думаю, е-е, що так", "Я думаю, що так")]);
}

#[test]
fn a_language_without_a_list_loses_no_words() {
    check("uz", &[("um uh salom", "Um uh salom")]);
}

#[test]
fn text_that_must_survive() {
    for text in [
        "我们明天去北京。好的",
        "こんにちは、元気ですか？",
        "ฉันจะไปตลาด",
        "مرحبا، كيف حالك؟",
        "שלום, מה שלומך?",
        "नमस्ते आप कैसे हैं।",
        "გამარჯობა როგორ ხარ",
        "👍🏽 👨‍👩‍👧 🇮🇳",
        "3.5 % of 1,000 , or €20",
        "https://example.com/a?b=1",
        "user@example.com",
        "snake_case fooBar() x=1 C++ C# .env",
        "a\u{a0}b\u{3000}c",
    ] {
        let expected = text.replace("1,000 , or", "1,000, or");
        assert_eq!(run(text, "en", Cleanup::Light, &[]), expected);
    }
}

#[test]
fn dictionary_spellings_and_sounds_like() {
    let words = [
        entry("GitHub", Some("git hub"), None),
        entry("Priya Nair", Some("pria nair"), None),
        entry("Nair", None, None),
        entry("New York City", Some("new york"), None),
        entry(".NET", Some("dot net"), None),
        entry("npm", None, None),
        entry("Zoë", None, None),
        entry("Erm", None, None),
        entry("Köln", Some("cologne"), Some("de")),
    ];
    for (raw, expected) in [
        (
            "push it to git hub, pria nair.",
            "Push it to GitHub, Priya Nair.",
        ),
        ("(github) and GITHUB's", "(GitHub) and GITHUB's"),
        ("I love new york", "I love New York City"),
        ("New York City is big", "New York City is big"),
        ("we use dot net and .net here", "We use .NET and .NET here"),
        ("the net is down", "The net is down"),
        ("npm is great", "npm is great"),
        ("zoe\u{308} and ZOË", "Zoë and Zoë"),
        ("ask erm about it", "Ask Erm about it"),
        ("git, hub and git um hub", "Git, hub and GitHub"),
        ("git\nhub", "Git\nhub"),
        ("cologne", "Cologne"),
    ] {
        let cleaned = run(raw, "en", Cleanup::Light, &words);
        assert_eq!(cleaned, expected, "{raw:?}");
        assert_eq!(run(&cleaned, "en", Cleanup::Light, &words), cleaned);
    }
    assert_eq!(run("cologne", "de-DE", Cleanup::Light, &words), "Köln");
}

#[test]
fn off_changes_only_dictionary_words() {
    let words = [entry("GitHub", Some("git hub"), None)];
    assert_eq!(
        run("  um,  git hub  , ok\n", "en", Cleanup::Off, &words),
        "  um,  GitHub  , ok\n"
    );
}

#[test]
fn entries_that_feed_each_other_end() {
    let words = [
        entry("b", Some("a"), None),
        entry("a", Some("b"), None),
        entry("go go", Some("go"), None),
    ];
    assert_eq!(run("a b go", "en", Cleanup::Off, &words), "a b go go");
}

#[test]
fn ten_minutes_of_speech_is_quick() {
    let text = "um so I think we should, uh, ship it to git hub tomorrow. ".repeat(150);
    let words: Vec<_> = (0..500)
        .map(|n| entry(&format!("Term{n}"), Some(&format!("turm {n}")), None))
        .chain([entry("GitHub", Some("git hub"), None)])
        .collect();
    let started = std::time::Instant::now();
    run(&text, "en", Cleanup::Light, &words);
    let took = started.elapsed();
    // The limit is for the program as shipped.
    if !cfg!(debug_assertions) {
        assert!(took.as_millis() < 20, "{took:?}");
    }
}
