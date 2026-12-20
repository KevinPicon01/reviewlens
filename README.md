# ReviewLens

Aplicación de escritorio local para revisar pull requests de GitHub. Convierte el diff en
bloques de cambio con intención y riesgo, permite investigar cada bloque conversando con el
agente de IA que ya usas (BYOA: *bring your own agent*) y publica en GitHub solo lo que tú
confirmas.

- **Bandeja**: los PRs donde participas, de todas tus cuentas de `gh`, con filtros y
  estado de tu revisión.
- **Análisis por bloques**: cada línea del diff queda en un bloque (cobertura del 100 %);
  lo que el agente no clasifica queda visible en "Sin clasificar". Cada bloque indica su
  alcance frente a la descripción del PR y sus hallazgos, que tú verificas o descartas.
- **Contexto real**: expande líneas, abre el método, la clase o el archivo completo del
  commit (Ruby y Rust), sin enviarlo al agente.
- **Chat contextual** sobre el PR, un bloque o una selección de líneas, con citas
  `[ref:...]` verificadas contra el diff.
- **Comentarios y publicación**: borradores en línea o rango que apruebas antes de
  enviarlos, publicación individual o en una revisión final, vista previa exacta,
  confirmación explícita, verificación del head y sin doble publicación.
- **Conversaciones**: los hilos que ya existen en GitHub, con navegación al diff,
  respuesta confirmada y opción de resolver o reabrir cada hilo.
- **Actualizaciones**: "Actualizar PR" crea un snapshot nuevo y la pestaña Delta muestra
  solo lo que cambió desde tu última revisión (con aviso de force-push y rebase); los
  borradores pasan al commit nuevo o quedan obsoletos si su línea cambió.
- **PRs apilados**: si la base es la rama de otro PR abierto, se muestra de cuál depende
  y si su commit coincide.
- **Local primero**: los datos viven en tu equipo; sin telemetría.

Estado y pendientes: [docs/roadmap.md](docs/roadmap.md). Guía de uso:
[docs/guia.md](docs/guia.md).

---

## Instalación

| Tu equipo | Cómo instalar |
| --- | --- |
| Mac (Apple Silicon o Intel) | [Compilar desde el código](#compilar-desde-el-código-macos), unos 15 minutos la primera vez. La app compilada en tu equipo abre sin avisos de macOS. |
| Mac, con un `.dmg` que te compartieron | [docs/instalacion.md](docs/instalacion.md): no compilas nada, pero macOS pide habilitarla una vez. |
| Linux (Ubuntu, Debian, Mint; Fedora y Arch sin probar) | [docs/instalacion-linux.md](docs/instalacion-linux.md): compilar desde el código o instalar un `.deb`. |
| Windows | Todavía no hay soporte. |

En todos los casos necesitas:

- una cuenta de GitHub con acceso a los PRs que quieres revisar;
- un agente de IA con su suscripción: **Claude Code** (Anthropic) o **Codex** (OpenAI).

Al abrir ReviewLens por primera vez, una guía revisa git, GitHub CLI, tu cuenta y tu agente.
Cada paso tiene un botón que abre la terminal con el comando exacto.

**Instalar con tu agente:** abre Claude Code o Codex en una carpeta vacía y pídele:

> Instala ReviewLens siguiendo el AGENTS.md de https://github.com/KevinPicon01/reviewlens

El agente compila y abre la app; se detiene cuando necesita tu contraseña, una ventana del
sistema o un inicio de sesión. Las instrucciones que sigue están en [AGENTS.md](AGENTS.md).

### Generar instaladores para compartir

```bash
pnpm release:mac
```

Deja en `dist/` el `.dmg` universal (Apple Silicon e Intel), sin firmar.

```bash
pnpm release:linux
```

Necesita Docker. Corre los tests en Ubuntu 22.04 y deja en `dist/` el `.deb` (y la AppImage
si el equipo es Linux de la misma arquitectura).

---

## Compilar desde el código (macOS)

ReviewLens se compila en tu equipo. No necesitas cuenta de Apple Developer y la app
compilada localmente abre sin avisos de Gatekeeper.

### 1. Herramientas de desarrollo de Apple

```bash
xcode-select --install
```

Instala el compilador y Git. Si ya los tienes, el comando lo indica.

### 2. Rust

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Acepta la instalación por defecto y abre una terminal nueva (o ejecuta
`source ~/.cargo/env`). El repositorio fija el canal estable en `rust-toolchain.toml`.

### 3. Node.js y pnpm

Con [Homebrew](https://brew.sh):

```bash
brew install node pnpm
```

### 4. GitHub CLI

```bash
brew install gh
```

```bash
gh auth login
```

Elige GitHub.com, HTTPS y el inicio de sesión por navegador. ReviewLens usa la sesión de
`gh`: la app nunca pide, guarda ni ve tokens.

### 5. Un agente de IA

La guía de la app lo instala por ti; si prefieres hacerlo antes, elige uno.

**Claude Code:**

```bash
npm install -g @anthropic-ai/claude-code
```

Inicia sesión una vez: ejecuta `claude` en una terminal y sigue las instrucciones.

**Codex CLI:**

```bash
npm install -g @openai/codex
```

```bash
codex login --device-auth
```

Elige el agente en **Configuración**. Codex corre con un perfil de permisos propio: solo
lee la carpeta del PR, sin escritura, sin red y sin tu configuración personal. GitHub
Copilot CLI aparece en el Setup, pero su adaptador todavía está en desarrollo.

### 6. Compilar ReviewLens

```bash
git clone https://github.com/KevinPicon01/reviewlens.git
```

```bash
cd reviewlens && pnpm install && pnpm build
```

La primera compilación tarda varios minutos. El resultado queda en
`target/release/bundle/macos/ReviewLens.app`. Cópialo a Aplicaciones:

```bash
cp -R target/release/bundle/macos/ReviewLens.app /Applications/
```

**Se actualiza sola.** Cada hora la app revisa `origin/main` de la carpeta del repo con la que
la compilaste. Si hay cambios, avanza esa carpeta, compila en segundo plano, reemplaza la app y
se reinicia cuando no hay ningún análisis ni chat en curso (avisa unos segundos antes). No toca
la carpeta si está en otra rama, tiene cambios sin guardar o commits propios. No se actualiza
sola si la instalaste desde un `.dmg` o un `.deb`, ni con `REVIEWLENS_NO_AUTO_UPDATE=1`. Para
actualizar a mano: `git pull && pnpm install && pnpm build` y vuelve a copiar la app.

Si en vez de compilarla recibes la `.app` ya hecha (por ejemplo, en un zip), macOS la
bloquea por no estar notarizada. Habilítala una vez con
`xattr -dr com.apple.quarantine /Applications/ReviewLens.app` o desde Ajustes del Sistema,
Privacidad y seguridad, "Abrir de todos modos".

---

## Setup (primer uso)

Al abrir ReviewLens por primera vez aparece una guía de cuatro pasos. Los que ya están
listos se marcan solos:

1. **Git.**
2. **GitHub CLI** (`gh`).
3. **Cuenta de GitHub:** abre `gh auth login` en el navegador. Si tu organización usa SSO,
   autoriza también el acceso a ella.
4. **Agente:** elige Claude Code o Codex, instálalo e inicia sesión.

Cada paso muestra el comando exacto y tiene un botón que lo abre en la terminal. Al volver a
la app, el paso se verifica de nuevo. Puedes omitir la guía y reabrirla desde
**Configuración**.

Después, elige un PR de la **Bandeja** o pega su URL (`https://github.com/owner/repo/pull/123`).

### Vincular el repositorio local (recomendado)

Sin repositorio local, el agente solo ve el diff. Con él, ReviewLens muestra más contexto,
expande el código alrededor de cada cambio y calcula deltas entre commits:

1. Con el PR abierto, el aviso superior ofrece **Elegir carpeta**: elige la carpeta donde
   ya tienes clonado ese repositorio. ReviewLens verifica que un remote apunte al mismo
   `owner/repo`.
2. Pulsa **Descargar commits**. Se descargan a refs propias (`refs/reviewlens/pr/<n>/...`):
   tus ramas, tu working tree y tu stash no se tocan. Las refs de PRs cerrados se limpian
   solas a los 30 días.

### Varias cuentas de GitHub (personal y trabajo)

Si tienes más de una cuenta en `gh` (`gh auth status` las lista), el encabezado del PR
muestra el selector **Cuenta**. La cuenta elegida se usa para importar, actualizar y
publicar en ese repositorio, sin cambiar la cuenta activa de `gh` en tu terminal.

Al importar un PR que la cuenta activa no puede ver (por ejemplo, un repo personal privado
cuando la activa es la de trabajo), ReviewLens prueba con tus otras cuentas y recuerda la
que funcione. La vista previa de la revisión siempre muestra la identidad con la que se
publicará.

---

## Solución de problemas

| Síntoma | Causa probable y solución |
| --- | --- |
| "No se encontro el PR" en un repo privado | Ninguna cuenta de `gh` tiene acceso. Inicia sesión con la cuenta correcta (`gh auth login`) y vuelve a importar. |
| No se encuentra `gh` o `git` | Instálalo (pasos 1 y 4). La app busca en las rutas de Homebrew y del sistema. |
| El agente aparece sin sesión | Ejecuta el login del agente (por ejemplo, `claude`) y pulsa "Ya inicie sesion". |
| Codex "responde con error" | Su instalación está incompleta. Reinstala con `npm install -g @openai/codex`. |
| Codex dice que no hay sesión aunque `codex login status` diga lo contrario | La sesión guardada venció. Ejecuta `codex logout` y luego `codex login --device-auth`. |
| "El agente solo ve el diff" | Vincula el repositorio local y descarga los commits del PR. |
| No puedo publicar: "El PR cambio" | Llegaron commits nuevos. Pulsa "Actualizar PR", revisa el Delta y vuelve a finalizar. |
| "No se pudo confirmar la publicacion" | GitHub no respondió a tiempo. Revisa el PR en GitHub; si publicas el mismo contenido, la app verifica primero si ya llegó. |
| La compilación falla por falta de espacio | Libera espacio y ejecuta `cargo clean`. |

Los datos locales viven en `~/Library/Application Support/dev.reviewlens.desktop/` en macOS y
en `~/.local/share/dev.reviewlens.desktop/` en Linux (base SQLite y copias temporales para el
agente). Borrar esa carpeta reinicia la app.

---

## Privacidad y seguridad

- **GitHub**: la autenticación es de `gh`. Para una cuenta distinta de la activa,
  ReviewLens pide el token a `gh` en cada operación y lo pasa solo a ese proceso de `gh`:
  no lo guarda, no lo muestra, no lo comparte con el agente y lo redacta de los errores.
- **Agente en solo lectura**: Claude Code se ejecuta con `Read`, `Grep` y `Glob` limitados a
  una copia temporal del PR (sin secretos habituales, symlinks ni submódulos), sin hooks,
  MCP ni plugins del usuario y con un entorno mínimo sin credenciales de Git ni GitHub. Si
  la CLI reporta herramientas no permitidas, la ejecución se detiene. El gate
  `cargo run -p reviewlens-agents --example verify_sandbox` lo comprueba contra la CLI real.
- **El agente nunca publica**: publicar requiere tu confirmación sobre una vista previa
  exacta, ligada al hash del contenido.
- **Tu código**: si el agente usa un modelo remoto, lo que compartes con él sale de tu
  equipo. ReviewLens no provee ni elige el agente; cada persona es responsable de que su
  uso esté permitido en su contexto.
- **Sin telemetría**. Los logs guardan solo metadata operativa.

---

## Desarrollo

```bash
pnpm install
```

```bash
pnpm dev
```

`pnpm dev` levanta Vite y la ventana de Tauri con recarga en caliente.

### Pruebas y calidad

```bash
cargo test --workspace
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

```bash
pnpm typecheck && pnpm --filter desktop test
```

Pruebas reales sin abrir la app (usan tu sesión de `gh` y del agente):

```bash
cargo run -p reviewlens-agents --example verify_sandbox -- --model haiku
```

```bash
cargo run -p reviewlens-app --example analyze_pr -- https://github.com/BurntSushi/ripgrep/pull/3627 --model haiku
```

### Estructura

```
apps/desktop/                React + Vite (src/) y composición Tauri (src-tauri/)
apps/desktop/src/bindings/   Tipos TS generados desde Rust con ts-rs (no editar)
crates/reviewlens-core/      Modelo de dominio, sin Tauri ni I/O
crates/reviewlens-diff/      Parser determinista de diffs de Git
crates/reviewlens-process/   Procesos externos acotados, sin shell
crates/reviewlens-git/       Objetos Git, refs propias y copias para el agente
crates/reviewlens-github/    Adaptador gh: PRs, diff y publicación de reviews
crates/reviewlens-agents/    Catálogo de agentes y adaptador de Claude Code
crates/reviewlens-analysis/  Lotes, validación y reglas del análisis por bloques
crates/reviewlens-review/    Anclajes y payload de reviews
crates/reviewlens-storage/   SQLite con migraciones
crates/reviewlens-app/       Servicios de aplicación, independientes de Tauri
docs/                        Roadmap y guía de uso
```

Los DTO de Rust son el contrato con la UI: al cambiarlos, `cargo test -p reviewlens-core`
regenera `apps/desktop/src/bindings`.
