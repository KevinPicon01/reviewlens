# Instalar ReviewLens en Linux

ReviewLens se distribuye para Linux en formato .deb (x86_64 y arm64) y AppImage (por ahora
solo arm64). Funciona en distros de 2022 en adelante (Ubuntu 22.04, Debian 12, Fedora 36 o
más nuevas).

## 1. Instalar la app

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

## 2. Configuración guiada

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

## 3. Qué sale de tu equipo

Lo mismo que en macOS: ReviewLens usa `gh` con tu cuenta para leer PRs y publicar tus
comentarios, y envía el código del PR que analizas al proveedor del agente que elijas. Ver
[instalacion.md](instalacion.md#qué-sale-de-tu-equipo).

## Desinstalar

```bash
sudo apt remove review-lens       # si instalaste el .deb
rm -rf ~/.local/share/dev.reviewlens.desktop ~/.config/dev.reviewlens.desktop
```
