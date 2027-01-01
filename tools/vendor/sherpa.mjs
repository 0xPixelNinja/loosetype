// Fetches the sherpa-onnx libraries for this system, or for the one named, and checks them.
// `.cargo/config.toml` points the build at the result, so an unchecked download cannot happen.
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, linkSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

const root = "third_party/sherpa-onnx";
const { version, source, archives } = JSON.parse(readFileSync(`${root}/archives.json`, "utf8"));
const system = process.argv[2] ?? `${process.platform}-${process.arch}`;
const archive = archives[system];
if (!archive) {
  console.error(`sherpa: no library pinned for ${system}. Pinned: ${Object.keys(archives).join(", ")}`);
  process.exit(1);
}
const { file, bytes, sha256 } = archive;
const matches = (data) =>
  data.length === bytes && createHash("sha256").update(data).digest("hex") === sha256;
const isGood = (path) => existsSync(path) && matches(readFileSync(path));

const target = join(root, "archives", file);
// Shared by every clone and worktree of this user.
const cache = join(homedir(), ".cache", "loosetype", "sherpa-onnx");
const cached = join(cache, file);

if (!isGood(target)) {
  mkdirSync(join(root, "archives"), { recursive: true });
  mkdirSync(cache, { recursive: true });
  if (!isGood(cached)) {
    const response = await fetch(`${source}/v${version}/${file}`);
    if (!response.ok) throw new Error(`sherpa: the download answered ${response.status}`);
    const data = Buffer.from(await response.arrayBuffer());
    if (!matches(data)) {
      console.error(`sherpa: ${file} does not have the pinned size and SHA-256. Nothing was kept.`);
      process.exit(1);
    }
    const part = `${cached}.${process.pid}.part`;
    writeFileSync(part, data);
    renameSync(part, cached);
  }
  rmSync(target, { force: true });
  try {
    linkSync(cached, target);
  } catch {
    copyFileSync(cached, target);
  }
}
console.log(`sherpa: ${system} ok`);
