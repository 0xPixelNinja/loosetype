# Installers

`node tools/installer/build.mjs` builds the installer for the system it runs on: NSIS on Windows x64,
dmg on a Mac with an Apple chip. Run `just setup` first. Plain `pnpm tauri build` leaves out the
speech engine programs, so its installer is not usable.

## Release
Run the `release` workflow by hand on `main`. It makes a draft release with the installers,
`SHA256SUMS` and build provenance. A person checks and publishes it. The version comes from the root
`Cargo.toml`. To check a download: `gh attestation verify <file> --repo <owner>/<repository>`.

## Windows
The installer is not signed yet, so Windows warns about it.

## Mac signing
There is no Apple membership yet, so nothing is notarised and the first start needs "Open Anyway" in
System Settings. By default the app is signed ad-hoc. macOS then treats every version as a new app
and asks for the permissions again. One fixed self-signed certificate is meant to avoid that. Neither
way has been run on a Mac yet.

Make the certificate once and keep two copies offline. A new certificate loses the permissions again.

```
openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -keyout signing.key -out signing.crt \
  -subj "/CN=Loosetype self-signed" \
  -addext "keyUsage=critical,digitalSignature" -addext "extendedKeyUsage=critical,codeSigning"
openssl pkcs12 -export -legacy -inkey signing.key -in signing.crt -out signing.p12
base64 -w0 signing.p12
```

(`-legacy` needs OpenSSL 3; macOS cannot read the newer format.) Add two repository secrets:
`MACOS_CERTIFICATE` with the base64 text and `MACOS_CERTIFICATE_PASSWORD` with the export password.
Then delete the local files.

## Signed updates
The app has no updater yet. Once the repository secrets `TAURI_SIGNING_PRIVATE_KEY` and
`TAURI_SIGNING_PRIVATE_KEY_PASSWORD` exist (`pnpm tauri signer generate`), the release also holds a
`.sig` for each update file. Without them that step is skipped. Losing the key ends updates for
installed apps, so keep two copies offline.
