//! Which pack to offer and which to use.

use loosetype_contracts::{LanguageTag, Pack, PackId, PackKind};

const DEFAULT_ENGINE: &str = "tinyasr";
/// Languages for which the larger engine is worth offering next to the default.
const LARGER_OFFERED: [&str; 5] = ["en", "es", "fr", "de", "pt"];
/// An engine is offered when the computer has this many times the memory it needs.
const MEMORY_ROOM: u64 = 4;

/// Sorts the default engine first.
pub(crate) fn rank(pack: &Pack) -> u8 {
    u8::from(pack.engine.0 != DEFAULT_ENGINE)
}

/// Whether `pack` is a larger engine worth having for `language` on this computer.
pub(crate) fn is_upgrade(pack: &Pack, language: &LanguageTag, memory_mb: u64) -> bool {
    rank(pack) > 0
        && LARGER_OFFERED.contains(&language.primary())
        && u64::from(pack.memory_mb) * MEMORY_ROOM <= memory_mb
}

/// The default packs for these languages, followed by the larger ones on offer.
pub(crate) fn recommend(packs: &[Pack], languages: &[LanguageTag], memory_mb: u64) -> Vec<PackId> {
    let speech = || packs.iter().filter(|p| p.kind == PackKind::Speech);
    let usual = languages
        .iter()
        .filter_map(|l| speech().find(|p| rank(p) == 0 && p.supports(l)));
    let larger = languages
        .iter()
        .filter_map(|l| speech().find(|p| p.supports(l) && is_upgrade(p, l, memory_mb)));
    let mut ids: Vec<PackId> = Vec::new();
    for pack in usual.chain(larger) {
        if !ids.contains(&pack.id) {
            ids.push(pack.id.clone());
        }
    }
    ids
}
