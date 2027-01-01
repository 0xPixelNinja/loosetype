# Third-party work

## Code copied into this repository
Add a row when you copy code from an MIT or Apache project.

| Our files | Project | Commit | Licence | Copyright and notice |
|---|---|---|---|---|
| `third_party/tinyasr`, unchanged | [TinyASR](https://github.com/dkaraush/tinyasr) | `82df8aaa266baacd80f54f80459028dd24e55b31` | [Apache-2.0](third_party/tinyasr/LICENSE) | The TinyASR authors. The project has no NOTICE file and names no holder |

`third_party/tinyasr/UPSTREAM.json` names the commit and a hash, and the checks refuse local edits. To move to another commit: `node tools/vendor/tinyasr.mjs <full commit>`, then update the row above and check that the licence is still Apache-2.0.

Never copy from a GPL or AGPL project, or from a closed product.

## Fonts
In `app/ui/kit/fonts`, all under the [SIL Open Font License 1.1](app/ui/kit/fonts/OFL.txt): Stack Sans Notch, Wix Madefor Text, Alexandria, Vazirmatn, Noto Sans Devanagari.

## Libraries
`Cargo.lock` and `app/pnpm-lock.yaml` are the full lists. `deny.toml` holds the licences we accept for Rust. These need care:

| Library | Licence | Care |
|---|---|---|
| TinyASR | Apache-2.0 | We build our own copy, above. Version 0.1.0 on crates.io is GPL and the checks refuse it |
| sherpa-onnx 2 | Apache-2.0 | Version 1 pulled in a GPL library and is refused. The ready-made libraries are pinned by SHA-256 in `third_party/sherpa-onnx/archives.json`. Change that file together with the version in `Cargo.toml` |
| axe-core (tests only) | MPL-2.0 | Not in the app |

## Speech models
Not in this repository. Each pack in the manifest names its licence and its credit line, and the manifest check refuses non-commercial ones. Parakeet v3 is CC BY 4.0 and needs a visible credit.
