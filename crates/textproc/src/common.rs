use std::collections::HashSet;

use crate::words::fold;

/// Short words that are surely not names, so they lose their capital in the middle of a
/// sentence. One file for each language.
/// German "Sie" and "Ihr" never belong here: their capital carries meaning.
const LISTS: &[(&str, &str)] = &[
    ("de", include_str!("common/de.txt")),
    ("en", include_str!("common/en.txt")),
    ("es", include_str!("common/es.txt")),
    ("fr", include_str!("common/fr.txt")),
    ("it", include_str!("common/it.txt")),
    ("nl", include_str!("common/nl.txt")),
    ("pt", include_str!("common/pt.txt")),
    ("ru", include_str!("common/ru.txt")),
    ("uk", include_str!("common/uk.txt")),
];

/// Empty for a language we have no list for.
pub(crate) fn for_language(primary: &str) -> HashSet<String> {
    LISTS
        .iter()
        .filter(|(language, _)| *language == primary)
        .flat_map(|(_, list)| list.lines().map(fold))
        .collect()
}
