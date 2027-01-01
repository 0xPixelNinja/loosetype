import assert from "node:assert/strict";
import { test } from "node:test";
import {
  commitProblems,
  lintProblems,
  logProblems,
  pinProblems,
  secretProblems,
  sideProblems,
} from "./rules.mjs";

const file = (path, text) => ({ path, bytes: Buffer.from(text) });
const fails = (rule, path, text) => assert.notEqual(rule(file(path, text)).length, 0, text);
const passes = (rule, path, text) => assert.deepEqual(rule(file(path, text)), [], text);

test("commit messages", () => {
  for (const good of [
    "feat(history): add search",
    "fix: keep the last word\n\nThe tail was too short.",
    "feat(store)!: drop v0\n\nBREAKING CHANGE: old files are not read",
  ]) {
    assert.deepEqual(commitProblems(good), [], good);
  }
  for (const bad of [
    "Add search",
    "feat: Add search",
    "feat: add search.",
    "feature: add search",
    `fix: ${"a".repeat(70)}`,
    "fix: one\ntwo",
    "feat!: drop v0",
  ]) {
    assert.notEqual(commitProblems(bad).length, 0, bad);
  }
});

test("secrets and files that do not belong here", () => {
  // Joined here so that this file does not contain what it looks for.
  fails(secretProblems, "a.txt", ["-----BEGIN", "PRIVATE KEY-----"].join(" "));
  fails(secretProblems, "a.rs", ["ghp", "a".repeat(36)].join("_"));
  fails(secretProblems, "a.ts", ["const password = ", "correcthorsebattery", ""].join('"'));
  for (const path of [".env", "app/.env.local", "a.pem", "b/c.wav", "x.sqlite"]) {
    fails(secretProblems, path, "");
  }
  passes(secretProblems, ".env.example", "TOKEN=");
  passes(secretProblems, "a.rs", "let password: Known = Known::Yes;");
});

test("private text in logs", () => {
  fails(logProblems, "a.rs", 'info!(\n  "{}",\n  text.expose()\n);');
  fails(logProblems, "a.rs", 'panic!("{}", error.detail());');
  passes(logProblems, "a.rs", 'info!("{text:?}"); let words = text.expose();');
});

test("left and right", () => {
  for (const css of ["margin-left: 1px", "left: 0", "text-align: right", "a { float:left }"]) {
    fails(sideProblems, "app/ui/bar/bar.css", css);
  }
  fails(sideProblems, "app/ui/bar/bar.tsx", "style={{ marginLeft: 4 }}");
  fails(sideProblems, "app/ui/bar/bar.tsx", "style={{ left: 4 }}");
  passes(sideProblems, "app/ui/bar/bar.css", "left: 0; /* physical: a corner of the screen */");
  passes(sideProblems, "app/ui/bar/bar.css", "margin-inline-start: 1px; text-align: start");
  passes(sideProblems, "app/ui/bar/bar.tsx", 'const spot = "bottom_left";');
});

test("pinned versions", () => {
  const registry = "registry+https://github.com/rust-lang/crates.io-index";
  fails(pinProblems, "Cargo.lock", `[[package]]\nname = "tinyasr"\nsource = "${registry}"\n`);
  fails(pinProblems, ".github/workflows/a.yml", "- uses: actions/checkout@v7");
  passes(pinProblems, ".github/workflows/a.yml", `- uses: actions/checkout@${"a".repeat(40)}`);
  fails(pinProblems, "app/package.json", '{"dependencies":{"react":"^19.0.0"}}');
});

test("a filled part uses the shared lints", () => {
  const check = (lints, source) => {
    const files = [file("crates/a/Cargo.toml", lints), file("crates/a/src/lib.rs", source)];
    return files.flatMap(lintProblems).length;
  };
  const own = '[lints.cargo]\nunused_dependencies = "allow"\n';
  const empty = "//! A part.\n#![cfg(windows)]\n";
  assert.equal(check(own, empty), 0);
  assert.equal(check(own, `${empty}pub fn run() {}\n`), 1);
  assert.equal(check("[lints]\nworkspace = true\n", "pub fn run() {}"), 0);
});
