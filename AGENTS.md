# AGENTS.md

Instrucciones para agentes de IA (Claude Code, Codex u otros) que trabajan con este
repositorio. Hay dos tareas posibles: **instalar ReviewLens** para la persona que te lo pidió
o **modificar el código**. Si no está claro cuál te pidieron, pregunta.

## Instalar ReviewLens

Objetivo: la persona termina con ReviewLens abierto en su equipo y la guía de primer uso en
pantalla. La fuente de verdad de los pasos es la sección "Instalación" del
[README](README.md) y, en Linux, [docs/instalacion-linux.md](docs/instalacion-linux.md).
Este archivo dice cómo recorrerlos.

### Reglas

- **Nunca escribas contraseñas ni completes inicios de sesión.** Cuando un paso pida la
  contraseña del equipo (`sudo`, el instalador de Homebrew), un login en el navegador o
  aceptar una ventana del sistema, detente, di exactamente qué tiene que hacer la persona y
  espera a que confirme.
- No cambies la cuenta activa de `gh` ni la configuración del agente de la persona.
- Antes de instalar algo, comprueba si ya está (`command -v`, `--version`) y sáltalo si lo
  está.
- Si un paso falla, muestra el error y busca la causa en la tabla "Solución de problemas"
  del README antes de improvisar.
- Windows no está soportado: si el equipo es Windows, dilo y no sigas.

### Pasos

1. **Detecta el sistema:** `uname -s` y `uname -m`. En Linux, lee `/etc/os-release` para
   elegir el gestor de paquetes (apt, dnf o pacman). Fedora y Arch están sin probar: avísalo.
2. **Herramientas de compilación.**
   - macOS: `xcode-select -p` dice si ya están. Si no, ejecuta `xcode-select --install`: abre
     una ventana que la persona debe aceptar. Espera a que termine (puede tardar minutos).
     Necesitas Homebrew (`command -v brew`); si falta, la persona lo instala desde
     https://brew.sh porque pide su contraseña.
   - Linux: el comando de dependencias de la sección 1.1 de
     [docs/instalacion-linux.md](docs/instalacion-linux.md). Usa `sudo`: pide a la persona
     que lo ejecute o que apruebe la contraseña.
3. **Rust:** `command -v cargo`. Si falta, instala con rustup (README, paso 2) usando
   `-s -- -y` para aceptar la instalación por defecto y luego `source ~/.cargo/env`.
4. **Node.js y pnpm:** Node 22 o más nuevo. macOS: `brew install node pnpm`. Linux: nvm y
   `corepack enable`.
5. **GitHub CLI:** macOS `brew install gh`; Linux según la guía. **No ejecutes
   `gh auth login` tú:** la app lo hace en su guía de primer uso.
6. **Clona y compila:**

   ```bash
   git clone https://github.com/KevinPicon01/reviewlens.git && cd reviewlens && pnpm install
   ```

   - macOS: `pnpm build` y luego
     `cp -R target/release/bundle/macos/ReviewLens.app /Applications/`.
   - Linux con apt: `pnpm --filter desktop tauri build --bundles deb` y luego
     `sudo apt install ./target/release/bundle/deb/*.deb` (pide contraseña). Sin apt:
     `--bundles appimage` (o `rpm` en Fedora).

   La primera compilación tarda varios minutos; no la interrumpas. No borres ni muevas la
   carpeta del repo: la app la usa para actualizarse sola desde `main`.
7. **Abre la app:** macOS `open -a ReviewLens`; Linux `reviewlens-desktop &` (también queda
   en el menú de aplicaciones como ReviewLens).
8. **Comprueba que abrió:** macOS
   `pgrep -f ReviewLens.app/Contents/MacOS/reviewlens-desktop`; Linux
   `pgrep -x reviewlens-desktop`. Si no hay proceso, ejecútala desde la terminal para ver el
   error.

### Al terminar

Dile a la persona que en la app hay una guía de cuatro pasos (git, GitHub CLI, cuenta de
GitHub y agente). Lo que le falta es suyo, porque son inicios de sesión:

- **Cuenta de GitHub:** el botón abre `gh auth login` en el navegador. Si usa una cuenta de
  empresa con SSO, debe autorizar también la organización.
- **Agente:** elegir Claude Code o Codex. Si es el mismo agente que está usando contigo, ya
  está instalado y con sesión.

Resume qué instalaste, qué ya estaba y si algo quedó pendiente.

## Modificar el código

Tauri 2 con Rust (`crates/`, `apps/desktop/src-tauri/`) y React con TypeScript
(`apps/desktop/src/`). Estructura y detalles en la sección "Desarrollo" del README.

Antes de dar un cambio por terminado, desde la raíz:

```bash
cargo fmt --all
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

```bash
cargo test --workspace
```

```bash
pnpm --filter desktop exec tsc --noEmit && pnpm --filter desktop exec vitest run
```

- Los tipos de `apps/desktop/src/bindings/` se generan desde Rust con ts-rs al correr
  `cargo test`; no los edites a mano.
- `unsafe` está prohibido por lint.
- Textos de la interfaz y documentación en español.
- El agente que usa la app es de solo lectura: no relajes el sandbox de
  `crates/reviewlens-agents` sin tests que lo cubran.
