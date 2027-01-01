// Builds the installer for this system, with both speech engine programs beside the app.
// Further arguments go to `tauri build`.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { join, resolve } from "node:path";

const WORKERS = ["loosetype-worker-sherpa", "loosetype-worker-tinyasr"];

const root = resolve(import.meta.dirname, "../..");
const read = (program, args) => execFileSync(program, args, { cwd: root, encoding: "utf8" });
const triple = read("rustc", ["-vV"]).match(/^host: (.+)$/m)[1];
const target = JSON.parse(read("cargo", ["metadata", "--no-deps", "--format-version", "1"])).target_directory;
const windows = process.platform === "win32";

const env = { ...process.env };
// A clean Windows has no Visual C++ runtime, and the sherpa libraries are built without it.
if (windows) env.CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = "-C target-feature=+crt-static";
if (process.platform === "darwin") env.MACOSX_DEPLOYMENT_TARGET = "14.0";

const packages = WORKERS.flatMap((worker) => ["-p", worker]);
execFileSync("cargo", ["build", "--release", "--locked", "--target", triple, ...packages], {
  cwd: root,
  env,
  stdio: "inherit",
});

// Tauri takes each extra program as `<name>-<triple>` and installs it as `<name>`.
const staged = join(root, "target/sidecars");
mkdirSync(staged, { recursive: true });
const suffix = windows ? ".exe" : "";
for (const worker of WORKERS) {
  copyFileSync(join(target, triple, "release", worker + suffix), join(staged, `${worker}-${triple}${suffix}`));
}

const args = ["tauri", "build", "--config", "../tools/installer/tauri.bundle.json", ...process.argv.slice(2)];
// `pnpm` is a script on Windows, which only a shell can start.
execFileSync(windows ? `pnpm ${args.join(" ")}` : "pnpm", windows ? [] : args, {
  cwd: join(root, "app"),
  shell: windows,
  stdio: "inherit",
});
