# ReviewLens

Entorno local de revision de codigo: transforma un pull request de GitHub en unidades de
cambio navegables, permite investigar cada cambio con el agente que el usuario ya tiene
instalado (BYOA) y publica en GitHub solo decisiones confirmadas por una persona.

> Estado: E0 en curso. Hoy la app verifica las herramientas locales, importa un PR por URL
> y muestra su diff por archivo. Ver [docs/roadmap.md](docs/roadmap.md).

## Requisitos

- macOS (Linux deberia funcionar; Windows queda para despues).
- [Rust](https://rustup.rs) stable y [pnpm](https://pnpm.io).
- Git y [GitHub CLI](https://cli.github.com) autenticado (`gh auth login`).
- Opcional por ahora: [Claude Code](https://claude.com/claude-code) como agente.

## Desarrollo

```bash
pnpm install
pnpm dev
```

`pnpm dev` levanta Vite y la ventana de Tauri con recarga en caliente.

## Compilar la app

No se necesita cuenta de Apple Developer. Cada persona compila la app en su equipo:

```bash
pnpm build
```

El resultado queda en `target/release/bundle/macos/ReviewLens.app`. Se puede copiar a
`/Applications`. Una app compilada localmente no queda en cuarentena, asi que abre sin
avisos de Gatekeeper.

Si alguien recibe la `.app` ya compilada (por ejemplo, en un zip), macOS la bloquea por no
estar notarizada. Se habilita una vez con:

```bash
xattr -dr com.apple.quarantine /Applications/ReviewLens.app
```

o desde Ajustes del Sistema, Privacidad y seguridad, "Abrir de todos modos".

## Pruebas y calidad

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
pnpm typecheck
```

Para probar la importacion contra un PR real sin abrir la app:

```bash
cargo run -p reviewlens-github --example import -- https://github.com/cli/cli/pull/9000
```

## Estructura

```
apps/desktop/            React + Vite (src/) y composicion Tauri (src-tauri/)
apps/desktop/src/bindings/  Tipos TS generados desde Rust con ts-rs (no editar a mano)
crates/reviewlens-core/  Modelo de dominio, sin Tauri ni I/O
crates/reviewlens-diff/  Parser determinista de diffs de Git
crates/reviewlens-process/ Procesos externos acotados y resolucion de ejecutables
crates/reviewlens-github/ Adaptador gh: URLs de PR, metadata y diff
crates/reviewlens-agents/ Adaptador de Claude Code en modo de solo lectura
docs/                    Roadmap y documentacion tecnica
```

Los DTO de Rust son el contrato con la UI. Al cambiarlos, `cargo test` regenera
`apps/desktop/src/bindings` y CI falla si quedaron desactualizados.

## Privacidad y seguridad

- La autenticacion con GitHub la gestiona `gh`. La app no pide, guarda ni ve tokens.
- Los procesos externos se ejecutan sin shell, con argumentos validados, timeout y salida
  acotada. La UI no puede ejecutar comandos ni leer archivos arbitrarios.
- ReviewLens no provee ni elige el agente. Si el agente es remoto, el codigo que se le
  comparta puede salir del equipo; cada usuario es responsable de que su uso este permitido
  en su contexto.
- Sin telemetria. Para desarrollo y demos se usan repositorios publicos o fixtures
  sinteticos: no versionar codigo, diffs ni conversaciones de repositorios privados.
