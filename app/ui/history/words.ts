import type { DictionaryEntry } from "../generated/bindings";

/** The dictionary takes no longer entry. */
export const MOST_WORDS = 8;
/* The same marks the dictionary looks past. */
const MARK = `[,.;:!?…"'()\\[\\]{}«»“”‘’„‹›¿¡،؛؟。、！？，：；（）「」『』\\-–—]`;
const AROUND = new RegExp(`^${MARK}+|${MARK}+$`, "g");
const LEADING = new RegExp(`^${MARK}*`);
const UNSPACED =
  /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Thai}\p{Script=Lao}\p{Script=Khmer}\p{Script=Myanmar}]/u;

export type Unit = { start: number; end: number };

/** The words of a text as the dictionary sees them, and where they stand. */
export function units(text: string, language?: string): Unit[] {
  const found: Unit[] = [];
  for (const { 0: token, index } of text.matchAll(/[^ \t\r\n]+/g)) {
    if (UNSPACED.test(token)) {
      /* Nothing marks the words here, so the language has to. */
      const parts = new Intl.Segmenter(language, { granularity: "word" }).segment(token);
      for (const part of parts) {
        if (!part.isWordLike) continue;
        const start = index + part.index;
        found.push({ start, end: start + part.segment.length });
      }
    } else {
      const core = token.replace(AROUND, "");
      if (!core) continue;
      const start = index + (LEADING.exec(token)?.[0].length ?? 0);
      found.push({ start, end: start + core.length });
    }
  }
  return found;
}

const fold = (phrase: string) =>
  phrase
    .normalize()
    .toLowerCase()
    .split(/\s+/)
    .map((word) => word.replace(AROUND, ""))
    .filter(Boolean)
    .join(" ")
    .normalize();

/** Whether the dictionary already has this, as a word or as what one sounds like. */
export function isKnown(phrase: string, entries: DictionaryEntry[], language?: string) {
  const primary = (tag: string) => tag.split("-")[0];
  const wanted = fold(phrase);
  return entries.some(
    (entry) =>
      (!entry.language || !language || primary(entry.language) === primary(language)) &&
      [entry.term, entry.sounds_like].some((known) => known && fold(known) === wanted),
  );
}
