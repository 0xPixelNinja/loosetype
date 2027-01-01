import i18next, { type i18n, type Resource } from "i18next";
import { initReactI18next } from "react-i18next";
import { lengthen } from "./lengthen";

type Texts = Record<string, string>;

/** Each screen folder holds `locales/<language>.json`. The folder name is the namespace. */
export const files = import.meta.glob<Texts>("../*/locales/*.json", {
  eager: true,
  import: "default",
});

/** English with long, marked words. It shows text that is cut off or not translated. */
export const LONG = "en-XA";

export function resources(): Resource {
  const all: Record<string, Record<string, Texts>> = {};
  for (const [path, texts] of Object.entries(files)) {
    const [, screen, , file] = path.split("/");
    const language = file?.replace(".json", "");
    if (!screen || !language) continue;
    all[language] = { ...all[language], [screen]: texts };
    if (language === "en") all[LONG] = { ...all[LONG], [screen]: lengthen(texts) };
  }
  return all;
}

const RIGHT_TO_LEFT = new Set(["ar", "fa", "he", "ur"]);

export function direction(language: string): "ltr" | "rtl" {
  return RIGHT_TO_LEFT.has(language.split("-")[0] ?? language) ? "rtl" : "ltr";
}

export const languages = Object.keys(resources()).filter((language) => language !== LONG);

/** The user's choice, or else the first system language that has a translation. */
export function pickLanguage(chosen: string | null, system: readonly string[]): string {
  const wanted = chosen ? [chosen, ...system] : system;
  for (const tag of wanted) {
    if (tag === LONG || languages.includes(tag)) return tag;
    const primary = tag.split("-")[0];
    if (primary && languages.includes(primary)) return primary;
  }
  return "en";
}

export function createI18n(language: string): i18n {
  const instance = i18next.createInstance();
  void instance.use(initReactI18next).init({
    lng: language,
    fallbackLng: "en",
    resources: resources(),
    initAsync: false,
    interpolation: { escapeValue: false },
  });
  return instance;
}

export async function showLanguage(instance: i18n, language: string) {
  await instance.changeLanguage(language);
  document.documentElement.lang = language;
  document.documentElement.dir = direction(language);
}

export { createFormat, numerals, ownName, useFormat } from "./format";
