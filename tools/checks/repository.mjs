import { readFileSync } from "node:fs";
import { finish, repositoryFiles, treeHash } from "./files.mjs";
import { lintProblems, logProblems, pinProblems, secretProblems, sideProblems } from "./rules.mjs";

const files = repositoryFiles();
const problems = [secretProblems, logProblems, sideProblems, pinProblems, lintProblems].flatMap(
  (rule) => files.flatMap(rule),
);
const vendored = "third_party/tinyasr";
if (treeHash(vendored) !== JSON.parse(readFileSync(`${vendored}/UPSTREAM.json`, "utf8")).sha256) {
  problems.push(`${vendored} differs from upstream. Use tools/vendor/tinyasr.mjs`);
}
finish("repository", problems);
