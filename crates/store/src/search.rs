//! How text is compared: the same folding for what is stored and what is searched.

use unicode_normalization::UnicodeNormalization;

/// NFKC and lower case. SQLite ignores case only for ASCII, so this is done here.
pub(crate) fn key(text: &str) -> String {
    text.nfkc().collect::<String>().to_lowercase()
}

/// `key`, and also the letters whose two cases do not meet by lower-casing alone: the Turkish
/// dotted and dotless i, the Greek final sigma and the German sharp s.
pub(crate) fn fold(text: &str) -> String {
    key(text)
        .replace("i\u{307}", "i")
        .replace('ı', "i")
        .replace('ς', "σ")
        .replace('ß', "ss")
}

/// A `LIKE` pattern, with `\` as the escape character, that finds `search` anywhere.
pub(crate) fn pattern(search: &str) -> String {
    let mut pattern = String::from("%");
    for c in fold(search).chars() {
        if matches!(c, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('%');
    pattern
}
