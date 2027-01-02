# Development

[CONTRIBUTING.md](../CONTRIBUTING.md) has the rules for branches, commits and code. [ARCHITECTURE.md](ARCHITECTURE.md) shows how the parts fit together, and [PARTS.md](PARTS.md) has the facts that are easy to get wrong in each one. [SCREENS.md](SCREENS.md) says where things go on a screen and how long texts may be.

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

On a Windows computer without a microphone, `cargo run -p loosetype-app --example rig` runs the real app on a WAV file. The top of `app/src-tauri/examples/rig/main.rs` says how.

Browser addresses take `?scene=window_changed&platform=mac&lang=ar&theme=dark`. Scenes are listed in `app/ui/api/fake.ts`. `lang=en-XA` shows long, marked text. `just app` shows the same fake data on Linux; set `LOOSETYPE_SCENE` to a scene. On Windows and Mac it dictates for real, and a development build with `LOOSETYPE_SCENE` set shows the fake instead.

## Rules
1. Depend on `contracts` only, never on another part (engine programs also use `worker`). Test with `testkit`; build what it fakes.
2. Add a library only when it saves real work. Give its licence and the reason in the pull request. Its version goes in the root `Cargo.toml`.
3. If a contract does not fit, change the contract. Do not work around it. Keep that change small and in its own pull request, because every part depends on it.
4. User text stays in `Private<T>`. Call `expose()` only where the text is used. Each part has a test with `testkit::MARKER` in all user text that checks logs, errors and files (see `crates/testkit/tests/marker.rs`).
5. A new `Store` passes `testkit::conformance::store`.
6. Windows and Mac crates are empty on other systems, so `just check` passes everywhere.
7. Screens call `useApi`, never Tauri. All text comes from the screen's `locales/*.json`, with every language filled in. Put `dir="auto"` on dictated text.
8. CSS uses logical sides (`margin-inline-start`). A place on the physical screen needs a comment: `/* physical: why */`.
9. Colours and fonts come from `app/ui/kit/tokens.css`.

## Before a pull request
- `just check` passes and the change has tests.
- A crate without code has the unused-dependency check off. With its first code, replace the `[lints.cargo]` block in its `Cargo.toml` with `[lints]` and `workspace = true`, then remove what it does not use.
- The pull request says what was tried on a real machine and what was not.
