// One message from a file (the hook), or every commit in a range such as origin/main..HEAD.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { finish } from "./files.mjs";
import { commitProblems } from "./rules.mjs";

const source = process.argv[2];
const messages = existsSync(source)
  ? [readFileSync(source, "utf8")]
  : execFileSync("git", ["log", "--format=%B%x00", source], { encoding: "utf8" })
      .split("\0")
      .map((message) => message.trimStart())
      .filter(Boolean);
finish("commits", messages.flatMap(commitProblems));
