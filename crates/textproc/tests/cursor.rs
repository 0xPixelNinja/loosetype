#![allow(clippy::unwrap_used)]

use loosetype_contracts::*;
use loosetype_textproc::Processor;

fn run(raw: &str, language: &str, before: Option<&str>, after: Option<&str>) -> String {
    let options = CleanOptions {
        language: LanguageTag::parse(language).unwrap(),
        cleanup: Cleanup::Light,
        dictionary: vec![DictionaryEntry {
            id: 0,
            term: "Acme Inc.".into(),
            sounds_like: None,
            language: None,
            source: EntrySource::User,
            created_at: 0,
        }],
        before: before.map(Private::from),
        after: after.map(Private::from),
        single_line: false,
    };
    Processor.clean(&raw.into(), &options).into_inner()
}

/// Each case: before, what was said, after, what is put in.
fn check(language: &str, cases: &[(&str, &str, &str, &str)]) {
    for (before, raw, after, expected) in cases {
        let text = run(raw, language, Some(before), Some(after));
        assert_eq!(text, *expected, "{language}: {before:?} {raw:?} {after:?}");
    }
}

#[test]
fn sentence_starts() {
    check(
        "en",
        &[
            ("", "the end.", "", "The end."),
            ("Done.", "the end.", "", " The end."),
            ("Done? ", "the end.", "", "The end."),
            ("He said \"stop.\"", "then go.", "", " Then go."),
            ("Done. (", "the end", ")", "The end"),
            ("Hi Bob,\n", "The end.", "", "The end."),
            ("a line\n  ", "the end.", "", "The end."),
            ("- ", "milk", "", "Milk"),
        ],
    );
}

#[test]
fn middle_of_a_sentence() {
    check(
        "en",
        &[
            ("I think", "The plan works.", "", " the plan works."),
            ("I think ", "That is fine.", "", "that is fine."),
            ("First, ", "And then", "", "and then"),
            ("I met", "Mark today", "", " Mark today"),
            ("I saw", "The Beatles", "", " The Beatles"),
            ("we use", "Acme Inc.", " today", " Acme Inc."),
            ("so", "NASA said", "", " NASA said"),
            ("and then", "iPhone sales", "", " iPhone sales"),
            ("this works (", "And that", ")", "and that"),
            ("(see above)", "For more", "", " for more"),
        ],
    );
}

#[test]
fn the_sentence_goes_on_behind_the_cursor() {
    check(
        "en",
        &[
            ("We can ", "And go home.", "tomorrow.", "and go home "),
            ("We can ", "go.", " tomorrow.", "go"),
            ("We can ", "go.", ", or stay.", "go"),
            ("We can ", "go.", ".", "go"),
            ("We can ", "go.", " Tomorrow we stay.", "go."),
            ("We can ", "go.", "\nthen", "go."),
            ("We can ", "go.", "Tomorrow", "go. "),
            ("We can ", "go...", "tomorrow", "go... "),
            ("We can ", "go?", "tomorrow", "go? "),
            ("Bring pens, ", "paper, etc.", "and more", "paper, etc. "),
            ("", "We met.", "\"yes\" he said", "We met. "),
            ("", "Look", "(here)", "Look "),
            ("", "print", "()", "Print"),
            ("", "I.", ".gitignore", "I."),
        ],
    );
}

#[test]
fn quotes_and_joined_signs_get_no_space() {
    check(
        "en",
        &[
            ("He said \"", "We are here.", "\"", "We are here."),
            ("He said “", "we are here", "”", "we are here"),
            ("the word \"no\"", "is short", "", " is short"),
            ("well-", "Known", "", "Known"),
            ("user@", "Example", "", "Example"),
            ("$", "5", "", "5"),
            ("version 3.", "14", "", "14"),
            ("it costs 50%", "More", "", " More"),
            ("hello", ", and bye", "", ", and bye"),
        ],
    );
    check("de", &[("Er sagte „", "Wir kommen", "“", "Wir kommen")]);
    check("de", &[("Er sagte „ja“", "Und ging", "", " und ging")]);
}

#[test]
fn inside_a_word_nothing_is_added() {
    check("en", &[("wor", "The", "ld", "The")]);
}

#[test]
fn an_unclear_place_keeps_the_capital_as_heard() {
    check(
        "en",
        &[
            ("See e.g.", "The docs", "", " The docs"),
            ("Note: ", "The docs", "", "The docs"),
            ("Note: ", "the docs", "", "the docs"),
            ("wait...", "and see", "", " and see"),
        ],
    );
}

#[test]
fn other_languages() {
    check(
        "de",
        &[("Ich glaube,", "Dass es geht.", "", " dass es geht.")],
    );
    check("de", &[("Wir sehen", "Berge.", "", " Berge.")]);
    // German nouns are capitalised, so a capital on the next word does not mark a title.
    check(
        "de",
        &[
            ("Wir sehen", "Die Berge.", "", " die Berge."),
            ("Wir lesen", "Die Zeit.", "", " die Zeit."),
            ("Dann kommen", "Sie morgen.", "", " Sie morgen."),
            ("Das ist", "Ihr Haus.", "", " Ihr Haus."),
        ],
    );
    check("ru", &[("Я думаю,", "Что да.", "", " что да.")]);
    check("fr", &[("Je pense", "Que oui.", "", " que oui.")]);
    check("tr", &[("Bence", "Bu iyi.", "", " Bu iyi.")]);
    check("ka", &[("კარგი.", "გამარჯობა", "", " გამარჯობა")]);
}

#[test]
fn a_dictionary_title_keeps_its_capital() {
    let options = CleanOptions {
        language: LanguageTag::parse("de").unwrap(),
        cleanup: Cleanup::Light,
        dictionary: vec![DictionaryEntry {
            id: 0,
            term: "Die Zeit".into(),
            sounds_like: None,
            language: None,
            source: EntrySource::User,
            created_at: 0,
        }],
        before: Some("Wir lesen".into()),
        after: None,
        single_line: false,
    };
    let text = Processor.clean(&"Die Zeit.".into(), &options);
    assert_eq!(text.into_inner(), " Die Zeit.");
}

#[test]
fn scripts_without_spaces() {
    check(
        "zh",
        &[
            ("我们明天", "去北京。", "看看。", "去北京"),
            ("好的。", "我们走吧。", "他们也是。", "我们走吧。"),
            ("好的。", "我们走吧。", "", "我们走吧。"),
            ("我们用", "GitHub", "", "GitHub"),
            ("we use", "我们", "", "我们"),
        ],
    );
    check("ja", &[("今日は", "いい天気です。", "ね", "いい天気です")]);
    check("th", &[("ฉันจะ", "ไปตลาด", "พรุ่งนี้", "ไปตลาด")]);
}

#[test]
fn right_to_left() {
    check("ar", &[("مرحبا،", "كيف حالك؟", "", " كيف حالك؟")]);
    check("ar", &[("أنا", "ذاهب.", " غدا", " ذاهب")]);
    check("he", &[("שלום.", "מה שלומך?", "", " מה שלומך?")]);
    check("he", &[("אני ", "הולך.", "מחר", "הולך ")]);
}

#[test]
fn only_one_side_is_known() {
    assert_eq!(run("go.", "en", None, Some("now")), "Go ");
    assert_eq!(run("Go.", "en", Some("we"), None), " Go.");
    assert_eq!(run("um", "en", Some("we"), Some("now")), "");
}

#[test]
fn off_adds_only_the_spaces() {
    let off = |raw: &str, before: &str, after: &str| {
        let options = CleanOptions {
            language: LanguageTag::parse("en").unwrap(),
            cleanup: Cleanup::Off,
            dictionary: Vec::new(),
            before: Some(before.into()),
            after: Some(after.into()),
            single_line: false,
        };
        Processor.clean(&raw.into(), &options).into_inner()
    };
    assert_eq!(off("The um end.", "we", " now"), " The um end.");
    assert_eq!(off("The end.", "we ", "now"), "The end. ");
    assert_eq!(off("The end.", "(", ")"), "The end.");
    assert_eq!(off("", "we", "now"), "");
}
