# Third-party work

## Code copied into this repository
None yet. Add a row when you copy code from an MIT or Apache project.

| Our file | Project | Commit | Licence | Copyright line |
|---|---|---|---|---|

Never copy from a GPL or AGPL project, or from a closed product.

## Fonts
In `app/ui/kit/fonts`, all under the [SIL Open Font License 1.1](app/ui/kit/fonts/OFL.txt): Stack Sans Notch, Wix Madefor Text, Alexandria, Vazirmatn, Noto Sans Devanagari.

## Libraries
`Cargo.lock` and `app/pnpm-lock.yaml` are the full lists. `deny.toml` holds the licences we accept for Rust. These need care:

| Library | Licence | Care |
|---|---|---|
| TinyASR | Apache-2.0 from commit `ded454f`; we pin `82df8aaa` | Version 0.1.0 on crates.io is GPL. The checks refuse it |
| sherpa-onnx 2 | Apache-2.0 | Version 1 pulled in a GPL library. Its build downloads ready-made libraries and does not check a hash. Before a release, fetch them ourselves, check the hash and set `SHERPA_ONNX_ARCHIVE_DIR` |
| axe-core (tests only) | MPL-2.0 | Not in the app |

## Speech models
Not in this repository. Each pack in the manifest names its licence and its credit line, and the manifest check refuses non-commercial ones. Parakeet v3 is CC BY 4.0 and needs a visible credit.
