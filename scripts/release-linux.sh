#!/bin/bash
# Compila y prueba ReviewLens en Linux dentro de Docker, y deja el .deb y la AppImage en
# dist/. Uso: scripts/release-linux.sh [amd64|arm64]  (por defecto amd64)
set -euo pipefail
cd "$(dirname "$0")/.."

arch="${1:-amd64}"
image="reviewlens-linux-build:$arch"
docker build --platform "linux/$arch" -t "$image" packaging/linux

# El codigo se copia dentro del contenedor: node_modules y target del Mac no sirven en Linux.
docker run --rm --platform "linux/$arch" \
  -v "$PWD":/host:ro -v "$PWD/dist":/out \
  -v "reviewlens-cargo-$arch":/opt/cargo/registry \
  "$image" bash -euo pipefail -c '
    mkdir -p /src && cd /host && git ls-files -z | xargs -0 -I{} cp --parents {} /src/ 2>/dev/null || true
    cd /src
    cp -r /host/apps/desktop/src/bindings apps/desktop/src/ 2>/dev/null || true
    pnpm install --frozen-lockfile
    cargo test --workspace 2>&1 | grep -E "test result|FAILED|panicked" | awk "/test result/{p+=\$4;f+=\$6} /FAILED|panicked/{print} END{print \"linux tests: passed\",p,\"failed\",f; exit f>0}"
    pnpm --filter desktop exec vitest run | grep -E "Tests "
    pnpm --filter desktop tauri build --bundles deb
    # La AppImage no se puede armar bajo emulacion (Docker amd64 en un Mac arm64): el emulador
    # rechaza las herramientas AppImage que descarga el empaquetador. En ese caso se entrega
    # solo el .deb y la AppImage se arma en un equipo nativo.
    pnpm --filter desktop tauri build --bundles appimage || echo "AVISO: AppImage no generada en este equipo"
    version=$(jq -r .version apps/desktop/src-tauri/tauri.conf.json)
    deb=$(ls target/release/bundle/deb/*.deb | head -1)
    app=$(ls target/release/bundle/appimage/*.AppImage 2>/dev/null | head -1 || true)
    cp "$deb" "/out/ReviewLens-${version}-linux-'"$arch"'.deb"
    if [ -n "$app" ]; then cp "$app" "/out/ReviewLens-${version}-linux-'"$arch"'.AppImage"; fi
    cd /out && sha256sum ReviewLens-${version}-linux-'"$arch"'.* | grep -v sha256 > ReviewLens-${version}-linux-'"$arch"'.sha256
    ls -la /out
  '
