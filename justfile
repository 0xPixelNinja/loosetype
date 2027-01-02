set windows-shell := ["powershell.exe", "-NoLogo", "-Command"]

[private]
default:
    @just --list

# Install what the checks need and turn on the commit hooks. Run once per clone.
setup: install-ui fetch-libraries
    cargo install --locked cargo-deny@0.22.3 cargo-audit@0.23.0
    git config core.hooksPath tools/hooks

# Everything a pull request must pass.
check: check-repository fetch-libraries lint-ui test-ui build-ui lint-rust test-rust deny audit

# Rewrite the generated types, schemas and example files after a contract change.
generate $UPDATE_FIXTURES="1":
    cargo test --locked -p loosetype-contracts -p loosetype-app

# Format everything.
[working-directory: 'app']
format:
    cargo fmt
    pnpm format

# Secrets, private text in logs, left and right in CSS, pinned versions.
check-repository:
    node --test tools/checks/rules.test.mjs
    node tools/checks/repository.mjs

# Commit messages in a range.
check-commits range="main..HEAD":
    node tools/checks/commits.mjs {{ range }}

# Ready-made libraries for the sherpa engine, checked by hash.
fetch-libraries:
    node tools/vendor/sherpa.mjs

lint-rust:
    cargo fmt --check
    cargo clippy --locked --workspace --all-targets -- -D warnings

test-rust:
    cargo test --locked --workspace

[working-directory: 'app']
install-ui:
    pnpm install --frozen-lockfile

[working-directory: 'app']
lint-ui:
    pnpm lint
    pnpm typecheck

[working-directory: 'app']
test-ui:
    pnpm test

[working-directory: 'app']
build-ui:
    pnpm build

# Licences and where code comes from.
deny:
    cargo deny --locked check licenses bans sources

# Known security problems. Exceptions and their reasons are in `.cargo/audit.toml`.
audit: audit-ui
    cargo audit

[working-directory: 'app']
audit-ui:
    pnpm audit

# Type-check the Windows code from Linux. Needs mingw-w64.
check-windows:
    cargo clippy --locked --target x86_64-pc-windows-gnu --workspace --exclude loosetype-worker-sherpa -- -D warnings

# Type-check the Mac code that needs no Apple SDK. Needs clang.
check-mac $CC_aarch64_apple_darwin="clang":
    cargo clippy --locked --target aarch64-apple-darwin -p loosetype-hotkeys-mac -p loosetype-deliver-mac -p loosetype-context-mac -p loosetype-permissions-mac -p loosetype-overlay-mac -p loosetype-sounds -p loosetype-startup -- -D warnings

# The screens in a browser, on fake data.
[working-directory: 'app']
ui:
    pnpm dev

# The app with both windows. On Linux it shows fake data.
[working-directory: 'app']
app:
    pnpm tauri dev

# The app program, without an installer.
[working-directory: 'app']
build-app:
    pnpm tauri build --no-bundle
