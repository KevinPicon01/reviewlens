#!/bin/bash
# Genera el .dmg universal (Apple Silicon e Intel) de ReviewLens en dist/.
#
# Sin certificado, la app queda con firma ad hoc: al abrirla por primera vez macOS pide
# confirmarla (ver docs/instalacion.md). Para firmar y notarizar, exporta antes:
#   APPLE_SIGNING_IDENTITY="Developer ID Application: Nombre (TEAMID)"
#   APPLE_ID, APPLE_PASSWORD (contrasena de app) y APPLE_TEAM_ID
# Tauri firma y notariza automaticamente cuando esas variables existen.
set -euo pipefail
cd "$(dirname "$0")/.."

rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
pnpm install --frozen-lockfile >/dev/null
pnpm --filter desktop tauri build --target universal-apple-darwin --bundles dmg

version=$(jq -r .version apps/desktop/src-tauri/tauri.conf.json)
src=$(ls target/universal-apple-darwin/release/bundle/dmg/*.dmg | head -1)
mkdir -p dist
out="dist/ReviewLens-${version}-mac-universal.dmg"
cp "$src" "$out"
shasum -a 256 "$out" > "$out.sha256"
echo "Listo: $out"
cat "$out.sha256"
