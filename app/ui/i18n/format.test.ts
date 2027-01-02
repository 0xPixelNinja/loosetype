import { expect, test, vi } from "vitest";
import { createFormat, ownName } from "./format";
import { languages } from "./index";

const now = new Date(2027, 0, 1, 9).getTime();
const at = (day: number, hour = 14) => new Date(2027, 0, day, hour, 2).getTime();

test.each([
  ["en", "Today", "Yesterday", "December 30, 2026"],
  ["de", "Heute", "Gestern", "30. Dezember 2026"],
  ["ar", "اليوم", "أمس", "30 ديسمبر 2026"],
])("names days in %s", (language, today, yesterday, older) => {
  const format = createFormat(language);
  expect(format.day(at(1, 23), now)).toBe(today);
  expect(format.day(at(0, 0), now)).toBe(yesterday);
  expect(format.day(at(-1), now)).toBe(older);
});

test("keeps the digits of the keyboard in Arabic", () => {
  const format = createFormat("ar");
  expect(format.megabytes(36_400_000)).toMatch(/^36\s/);
  expect(format.percent(62)).toContain("62");
});

test("writes the length of a recording", () => {
  const format = createFormat("en");
  expect(format.length(7.9)).toBe("0:07");
  expect(format.length(601)).toBe("10:01");
});

test("writes the own name of a language with a capital", () => {
  expect(ownName("es")).toBe("Español");
  expect(ownName("ja")).toBe("日本語");
});

test("names every language, also where the system has no name for it", () => {
  /* As WebView2 does it. */
  vi.spyOn(Intl.DisplayNames.prototype, "of").mockImplementation((tag) => tag);
  expect(ownName("ba")).toBe("Башҡорт");
  expect(ownName("sq")).toBe("Shqip");
  const names = languages.map((language) => createFormat(language).languageName("ba"));
  expect(new Set([...names, "ba"]).size).toBe(languages.length + 1);
  vi.restoreAllMocks();
});
