import { expect, test } from "vitest";
import { said } from "./said";

const leftOut = (original: string, typed: string, language?: string) =>
  said(original, typed, language)
    .filter((piece) => piece.isLeftOut)
    .map((piece) => piece.text);

test("marks the words that were left out and keeps the whole text", () => {
  const original = "um so the meeting moved, can you uh come";
  const typed = "The meeting moved. Can you come?";
  expect(leftOut(original, typed)).toEqual(["um", "so", "uh"]);
  expect(
    said(original, typed)
      .map((piece) => piece.text)
      .join(""),
  ).toBe(original);
});

test("does not mark a word that was spelled another way", () => {
  expect(leftOut("we met in rake ya vick yesterday", "We met in Reykjavík yesterday.")).toEqual([]);
});

test("finds words in a script without spaces", () => {
  expect(leftOut("えーと牛乳を買う", "牛乳を買う。", "ja").join("")).toBe("えーと");
});

test("finds words in Arabic", () => {
  expect(leftOut("يعني سأصل آه متأخرًا", "سأصل متأخرًا.", "ar")).toEqual(["يعني", "آه"]);
});

test("marks nothing when nothing changed", () => {
  expect(leftOut("see you", "see you")).toEqual([]);
});
