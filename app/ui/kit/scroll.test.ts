import { globSync, readFileSync } from "node:fs";
import { expect, test } from "vitest";

/* jsdom has no layout, so these are the rules that keep the page itself from scrolling. */
const rules = globSync("**/*.css", { cwd: "ui" })
  .map((file) => file.replaceAll("\\", "/"))
  .filter((file) => !file.includes("/gallery/"))
  .flatMap((file) => {
    const css = readFileSync(`ui/${file}`, "utf8").replace(/\/\*.*?\*\//gs, "");
    return [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map(([, selector = "", body = ""]) => ({
      name: `${file} ${selector.trim()}`,
      body,
    }));
  });
const named = (test: (body: string) => boolean) =>
  rules.filter(({ body }) => test(body)).map(({ name }) => name);

test("hidden text lies at the start corner, where it cannot make a page larger", () => {
  const hidden = named((body) => /inline-size: 1px/.test(body) && /position: absolute/.test(body));
  expect(hidden).toContain("kit/base.css .k-hidden");
  const loose = named(
    (body) =>
      /inline-size: 1px/.test(body) &&
      !(/inset-block-start: 0/.test(body) && /inset-inline-start: 0/.test(body)),
  );
  expect(loose).toEqual([]);
});

test("the page itself never scrolls", () => {
  expect(rules.find(({ name }) => name === "kit/base.css html")?.body).toContain(
    "overflow: hidden",
  );
});

test("only the shared rule makes something scroll, and never sideways", () => {
  const scrolling = rules.filter(({ body }) => /overflow(-[a-z]+)?:[^;]*(auto|scroll)/.test(body));
  expect(scrolling.map(({ name }) => name)).toEqual([
    expect.stringMatching(/^kit\/base\.css \.k-scroll,/),
    "kit/frame.css .k-frame",
  ]);
  for (const { body } of scrolling) expect(body).toContain("overflow: hidden auto");
});

test("there are no scroll bars, except in high contrast", () => {
  const base = readFileSync("ui/kit/base.css", "utf8");
  expect(base).toMatch(
    /@media not \(forced-colors: active\) \{\s*\* \{\s*scrollbar-width: none;[^@]*::-webkit-scrollbar \{\s*display: none;/,
  );
  expect(named((body) => /scrollbar-(width|color|gutter)/.test(body))).toHaveLength(1);
});
