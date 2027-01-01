import { expect, test } from "vitest";
import { direction, files, languages, pickLanguage } from ".";

const names = (text: string) => [...text.matchAll(/\{\{(.*?)\}\}/g)].map((m) => m[1]).sort();
/** Languages differ in how many plural forms they have. */
const base = (key: string) => key.replace(/_(zero|one|two|few|many|other)$/, "");

const english = Object.keys(files).filter((path) => path.endsWith("/en.json"));

test.each(english)("%s has every text in every language", (path) => {
  const source = files[path] ?? {};
  const keys = new Set(Object.keys(source).map(base));
  for (const language of languages) {
    const texts = files[path.replace("/en.json", `/${language}.json`)] ?? {};
    expect(new Set(Object.keys(texts).map(base)), language).toEqual(keys);
    for (const [key, text] of Object.entries(texts)) {
      expect(text.trim(), `${language} ${key}`).not.toBe("");
      const original = source[key] ?? source[`${base(key)}_other`] ?? "";
      if (!key.match(/_(zero|one|two)$/)) expect(names(text), key).toEqual(names(original));
    }
  }
});

test("picks a language that has texts", () => {
  expect(pickLanguage("ar", ["en-GB"])).toBe("ar");
  expect(pickLanguage(null, ["xx", "de-AT"])).toBe("de");
  expect(pickLanguage(null, ["xx"])).toBe("en");
});

test("knows which languages run right to left", () => {
  expect(direction("ar-EG")).toBe("rtl");
  expect(direction("de")).toBe("ltr");
});
