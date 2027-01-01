import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const git = (...args) =>
  execFileSync("git", args, { maxBuffer: 1 << 28, encoding: "buffer" });

/**
 * The files of this repository as `{ path, bytes }`. With `--staged`, what the next commit would
 * hold; otherwise everything that git does not ignore.
 */
export function repositoryFiles(staged = process.argv.includes("--staged")) {
  const list = staged
    ? git("diff", "--cached", "--name-only", "--diff-filter=ACMR", "-z")
    : git("ls-files", "--cached", "--others", "--exclude-standard", "-z");
  return list
    .toString("utf8")
    .split("\0")
    .filter((path) => path && (staged || existsSync(path)))
    .map((path) => ({ path, bytes: staged ? git("show", `:${path}`) : readFileSync(path) }));
}

export const lineOf = (text, index) => text.slice(0, index).split("\n").length;

/** Prints the problems and ends with the right exit code. */
export function finish(name, problems) {
  for (const problem of problems) console.error(`${name}: ${problem}`);
  if (problems.length > 0) process.exit(1);
  console.log(`${name}: ok`);
}

/** One hash over the names and contents of a folder, without `UPSTREAM.json`. */
export function treeHash(folder) {
  const hash = createHash("sha256");
  const names = readdirSync(folder, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile() && entry.name !== "UPSTREAM.json")
    .map((entry) => join(entry.parentPath, entry.name).replaceAll("\\", "/"))
    .sort();
  for (const name of names) {
    const bytes = readFileSync(name);
    hash.update(`${name.slice(folder.length + 1)}\0${bytes.length}\0`).update(bytes);
  }
  return hash.digest("hex");
}
