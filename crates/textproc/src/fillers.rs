use std::collections::HashSet;

use crate::words::fold;

/// Hesitation sounds that are not also words of the language. One file for each language.
const LISTS: &[(&str, &str)] = &[
    ("de", include_str!("fillers/de.txt")),
    ("en", include_str!("fillers/en.txt")),
    ("es", include_str!("fillers/es.txt")),
    ("fr", include_str!("fillers/fr.txt")),
    ("it", include_str!("fillers/it.txt")),
    ("nl", include_str!("fillers/nl.txt")),
    ("pt", include_str!("fillers/pt.txt")),
    ("ru", include_str!("fillers/ru.txt")),
    ("uk", include_str!("fillers/uk.txt")),
];

/// Empty for a language we have no list for.
pub(crate) fn for_language(primary: &str) -> HashSet<String> {
    LISTS
        .iter()
        .filter(|(language, _)| *language == primary)
        .flat_map(|(_, list)| list.lines().map(fold))
        .collect()
}
