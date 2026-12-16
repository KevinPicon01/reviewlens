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

## Instalar desde el .dmg

Si te compartieron `ReviewLens-<version>-mac-universal.dmg`, sigue
[docs/instalacion.md](docs/instalacion.md): no necesitas compilar nada y la app te guía en la
configuración al abrirla por primera vez.

En Linux, sigue [docs/instalacion-linux.md](docs/instalacion-linux.md) (.deb o AppImage). La
compilación y los tests pasan en Ubuntu 22.04 (arm64 y x86_64); falta probar la app abierta y el
sandbox de Codex en un equipo Linux real.

Para generar el .dmg universal (Apple Silicon e Intel) desde el código:

```bash
pnpm release:mac
```

Para generar el .deb y la AppImage de Linux (necesita Docker):

```bash
pnpm release:linux
```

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

Hoy el agente soportado es **Claude Code**:

```bash
npm install -g @anthropic-ai/claude-code
```

Inicia sesión una vez: ejecuta `claude` en una terminal y sigue las instrucciones (o usa
`/login` dentro de Claude Code).

También puedes usar **Codex CLI** (`npm install -g @openai/codex`, luego `codex login`).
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

Si en vez de compilarla recibes la `.app` ya hecha (por ejemplo, en un zip), macOS la
bloquea por no estar notarizada. Habilítala una vez con
`xattr -dr com.apple.quarantine /Applications/ReviewLens.app` o desde Ajustes del Sistema,
Privacidad y seguridad, "Abrir de todos modos".

---

## Setup (primer uso)

Al abrir ReviewLens aparece la pantalla de Setup. Revísala de arriba abajo:

1. **Git y GitHub CLI**: deben aparecer como encontrados, junto a tu cuenta de `gh`. Si
   `gh` no tiene sesión, ejecuta `gh auth login` y vuelve a verificar.
2. **Agente**: elige el agente que usarás. Cada opción indica si está instalado y si tiene
   sesión.
   - Si falta la sesión, pulsa **Iniciar sesion en la Terminal**: se abre la Terminal con
     el comando oficial del agente (por ejemplo, `claude`). Completa el login ahí.
   - Vuelve a la app y pulsa **Ya inicie sesion** para verificar de nuevo.
   - La elección queda guardada y puedes cambiarla después desde el Setup.
3. **Abrir un PR**: elige uno de la **Bandeja** o pega la URL de un pull request
   (`https://github.com/owner/repo/pull/123`).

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

Los datos locales viven en `~/Library/Application Support/dev.reviewlens.desktop/` (base
SQLite y copias temporales para el agente). Borrar esa carpeta reinicia la app.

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
