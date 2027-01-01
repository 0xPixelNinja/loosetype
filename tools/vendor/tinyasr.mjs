// Replaces third_party/tinyasr with the files needed to build it at one commit:
//   node tools/vendor/tinyasr.mjs <full commit>
import { execFileSync } from "node:child_process";
import { cpSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { treeHash } from "../checks/files.mjs";

const REPOSITORY = "https://github.com/dkaraush/tinyasr";
const KEEP = ["Cargo.toml", "LICENSE", "src"];
const target = "third_party/tinyasr";

const commit = process.argv[2] ?? "";
if (!/^[0-9a-f]{40}$/.test(commit)) {
  console.error("usage: node tools/vendor/tinyasr.mjs <full commit>");
  process.exit(1);
}
const clone = mkdtempSync(join(tmpdir(), "tinyasr-"));
const git = (...args) => execFileSync("git", ["-C", clone, ...args], { stdio: "inherit" });
try {
  git("init", "--quiet");
  git("remote", "add", "origin", REPOSITORY);
  // Without `--filter` this would download every published model.
  git("sparse-checkout", "set", "--no-cone", ...KEEP.map((path) => `/${path}`));
  git("fetch", "--quiet", "--depth=1", "--filter=blob:none", "origin", commit);
  git("checkout", "--quiet", commit);
  rmSync(target, { recursive: true, force: true });
  for (const path of KEEP) cpSync(join(clone, path), join(target, path), { recursive: true });
} finally {
  rmSync(clone, { recursive: true, force: true });
}
const upstream = {
  repository: REPOSITORY,
  commit,
  licence: "Apache-2.0",
  kept: KEEP,
  changes: "none",
  sha256: treeHash(target),
};
writeFileSync(`${target}/UPSTREAM.json`, `${JSON.stringify(upstream, null, 2)}\n`);
console.log(`tinyasr: ${commit}`);
