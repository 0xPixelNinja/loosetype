# For builders

Read [CONTRIBUTING.md](../CONTRIBUTING.md), [ARCHITECTURE.md](ARCHITECTURE.md) and the notes on your part in [PARTS.md](PARTS.md).

## Start
Needs Rust (rustup), Node 24 or newer, pnpm, [`just`](https://just.systems) and, on Linux, the [Tauri packages](https://v2.tauri.app/start/prerequisites/) and `libasound2-dev`. Run `just setup` before the first build: the sherpa engine needs libraries that it downloads and checks (25 MB on Linux, 130 MB on Windows).

```
just setup      # once per clone: packages, libraries, check tools, commit hooks
just check      # everything a pull request must pass
just ui         # the screens in a browser, on fake data
just app        # the real windows, on fake data
just format     # format everything
just generate   # after a contract change: types, schemas, example files
just check-windows, just check-mac   # type-check the other systems from Linux
```

Linux cannot build a working Windows program: linking for `windows-gnu` is switched off. Build and test Windows parts on Windows with the MSVC tools.

To test one part: `cargo test -p loosetype-store`, or `pnpm test history` in `app`.

Browser addresses take `?scene=window_changed&platform=mac&lang=ar&theme=dark`. Scenes are listed in `app/ui/api/fake.ts`. `lang=en-XA` shows long, marked text. For `just app`, set `LOOSETYPE_SCENE`.

## Who owns what
One owner per folder. Edit only yours.

| Owner | Folders |
|---|---|
| Lead | root files, both lock files, `third_party`, every `Cargo.toml` (two exceptions under Rules), `app/package.json`, `crates/contracts`, `crates/testkit`, `app/src-tauri`, `app/ui/api`, `app/ui/main`, `app/ui/generated` |
| One builder each | every other folder in `crates/` and `workers/` |
| Components | `app/ui/kit`, `app/ui/i18n` |
| One builder each | `app/ui/setup`, `history`, `dictionary`, `packs`, `settings`, `bar`, each with its `locales/` |
| Checks and installers | `.github`, `tools` |

## Rules
1. Depend on `contracts` only, never on another part. Test with `testkit`; build what it fakes.
2. **Need a library?** Ask the lead with its name, version, licence and why. The crates your part is expected to need are already in your `Cargo.toml`.
   You may change two things in that file yourself: the `[lints]` block, and removing crates you do not use.
3. **Need a contract change?** Ask the lead with the smallest change that works. Do not work around a contract.
4. User text stays in `Private<T>`. Call `expose()` only where the text is used. Each part gets a test with `testkit::MARKER` in all user text that checks logs, errors and files (see `crates/testkit/tests/marker.rs`).
5. A new `Store` passes `testkit::conformance::store`.
6. Windows and Mac crates are empty on other systems, so `just check` passes everywhere.
7. Screens call `useApi`, never Tauri. All text comes from your `locales/*.json`, with every language filled in. Put `dir="auto"` on dictated text.
8. CSS uses logical sides (`margin-inline-start`). A place on the physical screen needs a comment: `/* physical: why */`.
9. Colours and fonts come from `app/ui/kit/tokens.css`.

## Done
- `just check` passes and the part has its own tests.
- Unused-dependency errors are on. Empty parts have them off. With your first code, replace the `[lints.cargo]` block in your `Cargo.toml` with `[lints]` and `workspace = true`, then remove what you do not use. The checks fail for a part that has code and still has them off.
- The pull request says what was tried on a real machine and what was not.
