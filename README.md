<p align="center"><img src="app/src-tauri/icons/icon.svg" alt="" width="112"></p>
<h1 align="center">Loosetype</h1>
<p align="center">Hold a key, speak, let go. Your words appear where the cursor is, in any app.</p>
<p align="center">
  <a href="https://github.com/0xPixelNinja/loosetype/actions/workflows/check.yml"><img src="https://github.com/0xPixelNinja/loosetype/actions/workflows/check.yml/badge.svg?branch=main" alt="Checks"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0--or--later-blue" alt="Licence: GPL-3.0-or-later"></a>
</p>

> [!IMPORTANT]
> Loosetype is being built, and there is no download yet. On Windows it already dictates if you build it yourself. On a Mac it copies the text for you to paste, and nobody has tried it on a real Mac yet. On Linux it only shows sample data.

## What it does
- Turn speech into text on your own computer. Your voice and your words stay there.
- Work without the internet once you have downloaded a language.
- Remove hesitation sounds, fix spacing and capitals, and use the words in your dictionary.
- Copy the text instead of pasting it when the window has changed while you spoke.

It is free and needs no account. The first version is for Windows 10 and 11, and for macOS 14 or newer on Apple chips.

## Build it
You need Rust, Node 24 or newer, pnpm and [`just`](https://just.systems). [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) lists the system packages.

```
git clone https://github.com/0xPixelNinja/loosetype.git
cd loosetype
just setup
just app
```

## Where things are
| Folder | What is in it |
|---|---|
| `app/src-tauri` | The desktop app. It connects the parts |
| `app/ui` | The screens and the floating bar |
| `crates` | The parts: audio, shortcuts, pasting, storage and others, one crate each |
| `workers` | One program for each speech engine |
| `third_party` | Code from other projects, unchanged |
| `tools` | Checks and scripts |
| `docs` | [Architecture](docs/ARCHITECTURE.md), [development guide](docs/DEVELOPMENT.md), [notes on each part](docs/PARTS.md) |

## Help
- [See what is planned](https://github.com/0xPixelNinja/loosetype/issues/71)
- [Report a bug or suggest something](https://github.com/0xPixelNinja/loosetype/issues/new/choose)
- [Ask a question](https://github.com/0xPixelNinja/loosetype/discussions)
- [Report a security problem in private](SECURITY.md)
- [Contribute](CONTRIBUTING.md)

## Licence
[GPL-3.0-or-later](LICENSE). [THIRD_PARTY.md](THIRD_PARTY.md) lists work by others.
