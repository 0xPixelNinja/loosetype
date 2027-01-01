/** A sort: a flat block with one nick in its foot, at the side where reading starts. */
export function sortPath(x: number, y: number, width: number, height: number): string {
  const before = width * 0.2;
  const nick = width * 0.24;
  const deep = Math.max(1.4, height * 0.15);
  const after = width - before - nick;
  return `M${x} ${y}h${width}v${height}h${-after}v${-deep}h${-nick}v${deep}h${-before}z`;
}

const LETTERS: Record<string, string> = {
  ar: "ع",
  de: "ä",
  en: "a",
  es: "ñ",
  fr: "ç",
  hi: "अ",
  it: "è",
  ja: "あ",
  ko: "한",
  pl: "ł",
  pt: "ã",
  ru: "я",
  uk: "ї",
  zh: "字",
};

/** The one letter that stands for a language, or else the first letter of its own name. */
export function letterOf(tag: string): string {
  const language = tag.split("-")[0] ?? tag;
  const name = new Intl.DisplayNames(tag, { type: "language" }).of(tag) ?? tag;
  return LETTERS[language] ?? [...name][0] ?? "a";
}

/** How far the baseline sits below the middle and how large the letter is, by script. */
export function fitLetter(letter: string): { size: number; drop: number } {
  if (/\p{Script=Arabic}/u.test(letter)) return { size: 0.82, drop: -0.04 };
  if (/[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}]/u.test(letter)) {
    return { size: 0.79, drop: 0.34 };
  }
  if (/\p{Script=Devanagari}/u.test(letter)) return { size: 0.82, drop: 0.3 };
  return { size: 1, drop: letter === "ç" ? 0.2 : 0.27 };
}
