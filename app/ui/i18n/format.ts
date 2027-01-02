import { useMemo } from "react";
import { useTranslation } from "react-i18next";

const DAY = 86_400_000;

/** Arabic texts keep the digits that the app, the system and the keyboard show. */
export const numerals = (language: string) =>
  language.split("-")[0] === "ar" ? `${language}-u-nu-latn` : language;

const capital = (text: string, language: string) => {
  const [first = "", ...rest] = text;
  return first.toLocaleUpperCase(language) + rest.join("");
};

/* What these languages call themselves. WebView2 does not know it, and answers in English. */
const OWN_NAMES: Record<string, string> = {
  as: "অসমীয়া",
  ba: "башҡорт",
  be: "беларуская",
  hy: "հայերեն",
  is: "íslenska",
  ka: "ქართული",
  km: "ខ្មែរ",
  ku: "kurdî (kurmancî)",
  ky: "кыргызча",
  lo: "ລາວ",
  mk: "македонски",
  mn: "монгол",
  mt: "Malti",
  my: "မြန်မာ",
  nn: "norsk nynorsk",
  or: "ଓଡ଼ିଆ",
  si: "සිංහල",
  sq: "shqip",
  tg: "тоҷикӣ",
  tk: "türkmen dili",
  tt: "татар",
  yue: "粵語",
};

/* Nor does it have any name for this one. */
const BASHKIR: Record<string, string> = {
  en: "Bashkir",
  de: "Baschkirisch",
  ar: "الباشكيرية",
};

/** What a language calls itself: `Deutsch`, `العربية`. */
export function ownName(tag: string): string {
  const own = OWN_NAMES[tag] ?? new Intl.DisplayNames(tag, { type: "language" }).of(tag) ?? tag;
  return capital(own, tag);
}

function startOfDay(at: number) {
  return new Date(at).setHours(0, 0, 0, 0);
}

export function createFormat(language: string) {
  const locale = numerals(language);
  const names = new Intl.DisplayNames(locale, { type: "language" });
  const near = new Intl.RelativeTimeFormat(locale, { numeric: "auto" });
  const clock = new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit" });
  const size = new Intl.NumberFormat(locale, {
    style: "unit",
    unit: "megabyte",
    maximumFractionDigits: 0,
  });
  const share = new Intl.NumberFormat(locale, { style: "percent" });
  const count = new Intl.NumberFormat(locale);
  const languageName = (tag: string) =>
    (tag === "ba" && BASHKIR[language.split("-")[0] ?? language]) || (names.of(tag) ?? tag);
  const lower = (text: string) => text.toLocaleLowerCase(language);
  return {
    number: (value: number) => count.format(value),
    /** Takes 0 to 100. */
    percent: (value: number) => share.format(value / 100),
    megabytes: (bytes: number) => size.format(bytes / 1_000_000),
    time: (at: number) => clock.format(at),
    /** Today, Yesterday, then the date. The year is shown when it is another one. */
    day(at: number, now = Date.now()) {
      const days = Math.round((startOfDay(at) - startOfDay(now)) / DAY);
      if (days === 0 || days === -1) return capital(near.format(days, "day"), locale);
      const year =
        new Date(at).getFullYear() === new Date(now).getFullYear()
          ? {}
          : { year: "numeric" as const };
      return new Intl.DateTimeFormat(locale, { day: "numeric", month: "long", ...year }).format(at);
    },
    /** Minutes and seconds of a recording. */
    length(seconds: number) {
      const whole = Math.floor(seconds);
      return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
    },
    /** What the interface language calls a language: `German`. */
    languageName,
    /** In the order of their own names. Found by that name, the name here or the tag. */
    findLanguages: (tags: readonly string[], search: string) =>
      tags
        .filter((tag) =>
          lower(`${ownName(tag)}\n${languageName(tag)}\n${tag}`).includes(lower(search.trim())),
        )
        .sort((a, b) => ownName(a).localeCompare(ownName(b), language)),
  };
}

/** Numbers, sizes, dates and language names in the interface language. */
export function useFormat() {
  const { i18n } = useTranslation();
  return useMemo(() => createFormat(i18n.language), [i18n.language]);
}
