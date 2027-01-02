/** Comparing two texts takes their product in memory. No dictation comes near this. */
const MOST = 4_000_000;

export type Piece = { text: string; isLeftOut: boolean };

function segments(text: string, language: string | undefined) {
  return [...new Intl.Segmenter(language, { granularity: "word" }).segment(text)];
}

const fold = (word: string) => word.normalize().toLocaleLowerCase();

/** How long the common part is from each pair of places to the ends. */
function common(a: readonly string[], b: readonly string[]) {
  const width = b.length + 1;
  const table = new Uint16Array((a.length + 1) * width);
  for (let i = a.length - 1; i >= 0; i -= 1) {
    for (let j = b.length - 1; j >= 0; j -= 1) {
      table[i * width + j] =
        a[i] === b[j]
          ? (table[(i + 1) * width + j + 1] ?? 0) + 1
          : Math.max(table[(i + 1) * width + j] ?? 0, table[i * width + j + 1] ?? 0);
    }
  }
  return (i: number, j: number) => table[i * width + j] ?? 0;
}

/** The places in `a` of words that are gone in `b` with nothing put in their place. */
function dropped(a: readonly string[], b: readonly string[]) {
  const out = new Set<number>();
  if (a.length * b.length > MOST) return out;
  const rest = common(a, b);
  let i = 0;
  let j = 0;
  let gone: number[] = [];
  let isReplaced = false;
  const end = () => {
    if (!isReplaced) for (const place of gone) out.add(place);
    gone = [];
    isReplaced = false;
  };
  while (i < a.length || j < b.length) {
    if (i < a.length && a[i] === b[j]) {
      end();
      i += 1;
      j += 1;
    } else if (j >= b.length || (i < a.length && rest(i + 1, j) >= rest(i, j + 1))) {
      gone.push(i);
      i += 1;
    } else {
      isReplaced = true;
      j += 1;
    }
  }
  end();
  return out;
}

/** What was said, with the words that the cleaning left out marked. */
export function said(original: string, typed: string, language?: string): Piece[] {
  const parts = segments(original, language);
  const words = parts.filter((part) => part.isWordLike);
  const kept = segments(typed, language).filter((part) => part.isWordLike);
  const out = dropped(
    words.map((part) => fold(part.segment)),
    kept.map((part) => fold(part.segment)),
  );
  const marked = new Set(words.filter((_, place) => out.has(place)).map((part) => part.index));
  const pieces: Piece[] = [];
  for (const part of parts) {
    const isLeftOut = marked.has(part.index);
    const last = pieces.at(-1);
    if (last && !isLeftOut && !last.isLeftOut) last.text += part.segment;
    else pieces.push({ text: part.segment, isLeftOut });
  }
  return pieces;
}
