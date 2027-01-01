#!/usr/bin/env bash
# Imports the fixed signing certificate into a temporary keychain and tells Tauri to use it.
# Without the secret the app keeps the ad-hoc signature from tauri.conf.json.
# Tauri's own APPLE_CERTIFICATE only accepts certificates issued by Apple.
set -euo pipefail

if [ -z "${MACOS_CERTIFICATE:-}" ]; then
  echo "No certificate: the app is signed ad-hoc."
  exit 0
fi

keychain="$RUNNER_TEMP/signing.keychain-db"
certificate="$RUNNER_TEMP/signing.p12"
trap 'rm -f "$certificate"' EXIT
password=$(openssl rand -hex 24)

security create-keychain -p "$password" "$keychain"
security set-keychain-settings -lut 3600 "$keychain"
security unlock-keychain -p "$password" "$keychain"
printf '%s' "$MACOS_CERTIFICATE" | base64 --decode > "$certificate"
security import "$certificate" -k "$keychain" -f pkcs12 -P "$MACOS_CERTIFICATE_PASSWORD" -T /usr/bin/codesign
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$keychain" > /dev/null
# shellcheck disable=SC2046
security list-keychains -d user -s "$keychain" $(security list-keychains -d user | tr -d '"')

# Without -v, so that a self-signed certificate that nobody trusts is listed too.
identity=$(security find-identity -p codesigning "$keychain" | grep -oE '[0-9A-F]{40}' | head -n 1)
echo "APPLE_SIGNING_IDENTITY=$identity" >> "$GITHUB_ENV"
