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
An installed app takes only files signed with our update key. While `plugins.updater.pubkey` in
`app/src-tauri/tauri.conf.json` is empty, it does not look for updates at all.

Set it up once, outside the repository:

```
pnpm --dir app tauri signer generate -w ~/loosetype-update.key
```

1. Add two repository secrets: `TAURI_SIGNING_PRIVATE_KEY` with the content of
   `loosetype-update.key` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` with its password.
2. Put the content of `loosetype-update.key.pub` in `plugins.updater.pubkey` and commit it.
3. Keep two offline copies of the private key and its password. Without them installed apps never
   get another update.
4. Delete the local files.

The release then also holds a `.sig` for each update file and `latest.json`. Installed apps read
`latest.json` from the newest published release, so a draft or a pre-release reaches nobody. The
version in `Cargo.toml` must be higher than the installed one.
