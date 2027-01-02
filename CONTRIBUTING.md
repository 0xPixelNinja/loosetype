# Contributing

For anything larger than a small fix, open an issue first, so that nobody does work that cannot be used. [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) explains how to build and test.

The [roadmap](https://github.com/0xPixelNinja/loosetype/issues/71) shows what is planned. Issues marked [help wanted](https://github.com/0xPixelNinja/loosetype/labels/help%20wanted) are the best place to start.

Your contribution is published under [GPL-3.0-or-later](LICENSE).

## Branches
- `main` always builds and passes every check. Nobody commits to it directly.
- One branch per change, short-lived: `feat/history-search`, `fix/stuck-key`, `docs/build-guide`.
- Open a pull request and say what you tested. Write `Closes #12` when it finishes an issue. A maintainer reviews it and squashes it into one commit.

## Commits
[Conventional Commits](https://www.conventionalcommits.org): `type(scope): what changed`, in the imperative, lower case, no full stop, 72 characters or fewer.

| Type | Use for |
|---|---|
| `feat` | something a user can now do |
| `fix` | a bug |
| `docs` | documentation only |
| `refactor` | same behaviour, better code |
| `perf` | faster or lighter |
| `test` | tests only |
| `build` | dependencies, packaging |
| `ci` | automatic checks |
| `chore` | anything else that does not touch the app |

Scope is the crate or screen: `feat(history): add search`, `fix(audio): keep the last word`.

- One commit does one thing. Do not mix a fix with a tidy-up.
- The body says why, when that is not obvious.
- A breaking change has `!` and a `BREAKING CHANGE:` line.

## Code
- No dead code, commented-out code, debug prints, unused dependencies or placeholder features.
- No `TODO` without an issue number.
- A comment explains why, never what.
- New behaviour comes with a test. A bug fix comes with a test that failed before it.
- Every warning is an error.
- Small files with one job. Reuse before adding.
- Text shown to users goes in the translation files.

## Never in this repository
- Keys, tokens, certificates, `.env` files.
- Recordings, dictated text, personal data, crash dumps.
- Speech packs, installers or other build output.
- Code copied from GPL projects or any closed product. The origin and authors of every file must be known and listed in `THIRD_PARTY.md`, as is code from MIT or Apache projects.

Automatic checks enforce what they can: commit format, formatting, lint, tests, licences and secrets.
