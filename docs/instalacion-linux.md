# Instalar ReviewLens en Linux

ReviewLens funciona en distros de 2022 en adelante (Ubuntu 22.04, Debian 12, Fedora 36 o más
nuevas). Hay dos caminos:

- **Compilarla desde el código** (sección 1): sirve para cualquiera con acceso al repositorio.
- **Instalar un .deb o una AppImage** que alguien te compartió (sección 2).

Estado: la compilación y los tests pasan en Ubuntu 22.04 (x86_64 y arm64). Falta probar la app
abierta y el sandbox de Codex en un equipo Linux real; si algo falla, abre un issue en el
repositorio.

## 1. Compilar desde el código

**1.1. Dependencias del sistema.** En Ubuntu, Debian, Mint y derivadas:

```bash
sudo apt update && sudo apt install -y build-essential curl wget file git pkg-config libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

En Fedora (sin probar):

```bash
sudo dnf install -y webkit2gtk4.1-devel openssl-devel curl wget file git libappindicator-gtk3-devel librsvg2-devel libxdo-devel && sudo dnf group install -y c-development
```

En Arch (sin probar):

```bash
sudo pacman -S --needed webkit2gtk-4.1 base-devel curl wget file git openssl libappindicator-gtk3 librsvg xdotool
```

**1.2. Rust:**

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Acepta la instalación por defecto y abre una terminal nueva (o ejecuta `source ~/.cargo/env`).

**1.3. Node.js 22 y pnpm.** Con [nvm](https://github.com/nvm-sh/nvm):

```bash
nvm install 22 && corepack enable
```

**1.4. Descargar y compilar:**

```bash
git clone https://github.com/KevinPicon01/reviewlens.git
```

```bash
cd reviewlens && pnpm install && pnpm --filter desktop tauri build --bundles deb
```

La primera compilación tarda varios minutos. Instala el resultado:

```bash
sudo apt install ./target/release/bundle/deb/*.deb
```

En distros sin apt, compila con `--bundles appimage` (o `--bundles rpm` en Fedora) y usa el
archivo que queda en `target/release/bundle/`.

Sigue con la [configuración guiada](#3-configuración-guiada).

## 2. Instalar un .deb o una AppImage

**Ubuntu, Debian, Mint y derivadas (.deb):**

```bash
sudo apt install ./ReviewLens-<version>-linux-amd64.deb
```

Queda en el menú de aplicaciones como **ReviewLens**.

**Cualquier distro (AppImage, cuando esté disponible para tu arquitectura):**

```bash
chmod +x ReviewLens-<version>-linux-<arquitectura>.AppImage
./ReviewLens-<version>-linux-<arquitectura>.AppImage
```

La AppImage x86_64 no se puede generar desde un Mac (el emulador de Docker rechaza las
herramientas de empaquetado); se arma en un equipo Linux x86_64 con
`pnpm release:linux`.

Si la AppImage no abre y menciona FUSE, instala `libfuse2` (`sudo apt install libfuse2` en
Ubuntu 22.04, `libfuse2t64` en Ubuntu 24.04) o ejecútala con
`--appimage-extract-and-run`.

Para verificar que el archivo no cambió en el camino, compara su huella con el archivo
`.sha256` que viene junto al instalador:

```bash
sha256sum -c ReviewLens-<version>-linux-amd64.sha256
```

## 3. Configuración guiada

Al abrirla por primera vez, ReviewLens revisa git, GitHub CLI, tu cuenta de GitHub y tu
agente. Cada paso muestra el comando exacto y lo abre en tu terminal (GNOME Terminal,
Konsole, Xfce Terminal, kitty, Alacritty o xterm). Los comandos de instalación usan el gestor
de paquetes de tu distro (apt, dnf o pacman) y te piden tu contraseña; si tu distro usa otro,
la guía te indica instalar ese paso a mano.

Notas para Linux:

- **GitHub CLI:** las versiones de `gh` de algunos repositorios son antiguas. Si algo falla,
  instala la versión oficial siguiendo
  [github.com/cli/cli](https://github.com/cli/cli/blob/trunk/docs/install_linux.md).
- **Node.js y el agente:** Claude Code y Codex se instalan con `npm install -g`. Si npm
  responde `EACCES`, configura una carpeta propia para paquetes globales (ReviewLens la busca
  automáticamente):

  ```bash
  npm config set prefix ~/.npm-global
  ```

  También funciona Node instalado con nvm.

## 4. Qué sale de tu equipo

Lo mismo que en macOS: ReviewLens usa `gh` con tu cuenta para leer PRs y publicar tus
comentarios, y envía el código del PR que analizas al proveedor del agente que elijas. Ver
[instalacion.md](instalacion.md#qué-sale-de-tu-equipo).

## Desinstalar

```bash
sudo apt remove review-lens       # si instalaste el .deb
rm -rf ~/.local/share/dev.reviewlens.desktop ~/.config/dev.reviewlens.desktop
```
