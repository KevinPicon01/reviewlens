# Roadmap

Entregas definidas en la especificacion (seccion 10). Este archivo refleja el estado del codigo.

## E0: spikes

- [x] Workspace Cargo + pnpm, Tauri 2, CI.
- [x] Importacion de PR por URL con `gh` (metadata, diff, verificacion de head estable).
- [x] Parser determinista de diff con IDs de linea y cobertura de casos limite.
- [x] Empaquetado macOS con firma ad-hoc (sin Apple Developer).
- [x] Adaptador de Claude Code: modo no interactivo, streaming JSON, cancelacion, timeout,
  entorno minimo, verificacion del evento init y deteccion de sesion vencida.
- [x] Gate real del sandbox (G1-G3) con Claude Code 2.1.211: lecturas acotadas a `./**`, stream crudo sin el secreto, 3 denegaciones (ruta absoluta, `..`, Grep).
- [x] Smoke real de publicacion en el repo propio (PR #1): review COMMENT con comentario anclado, sin doble publicacion (`examples/publish_smoke.rs`).
- [x] Autorrevision: ReviewLens analizo su propio PR #1 (563/563 lineas).
- [x] Analisis real de un PR publico (`cargo run -p reviewlens-app --example analyze_pr -- <url> --model haiku`).
  Requiere sesion valida de `claude`.

## E1: setup, Home, snapshots y diff

- [x] Setup grafico: git, gh y cuenta activa.
- [x] Selector de agente (Claude Code, Codex, Copilot CLI) con estado de instalacion y sesion,
  y boton que abre la Terminal con el comando de login. Claude Code y Codex tienen adaptador; Copilot CLI queda pendiente.
- [x] Workspace con lista de archivos y diff unificado.
- [x] Persistencia SQLite de snapshots (idempotentes) y lista de recientes en Home.
- [x] Vinculacion del clon local (remote validado) y descarga de commits a
  `refs/reviewlens/pr/N/*` sin tocar ramas del usuario.
- [x] Diff lado a lado y contexto expandible (lectura de objetos Git por SHA).
- [x] Vista acotada de archivos para el agente (sin secretos, symlinks ni submodulos).
- [x] Delta desde checkpoint e interdiff tras rebase (ver E4).

## E2: analisis semantico y riesgo

- [x] Inventario determinista de fragmentos (hunk o meta) y lotes acotados.
- [x] Agrupacion por el agente con `--json-schema`; validacion estricta (IDs, evidencia, formato),
  un reintento por lote y respaldo "Sin clasificar" con cobertura del 100%.
- [x] Reglas de riesgo que solo elevan (migraciones destructivas, permisos, dinero, secretos,
  dependencias).
- [x] Persistencia transaccional con version de prompt y adaptador.
- [x] UI: bloques, resumen (intencion declarada frente a inferida, categorias, riesgos, avisos),
  hallazgos y evidencia navegable, progreso y cancelacion.

## E3: chat contextual

- [x] Conversaciones por PR o por bloque, persistidas; borrar historial.
- [x] Contexto: descripcion, fragmentos del bloque, seleccion de lineas, historial acotado.
- [x] Streaming, cancelacion y timeout de 120 s; respuesta parcial guardada si falla.
- [x] Citas `[ref:...]` clicables solo si existen en el PR (y en el archivo, con repo).
- [x] Seleccion de lineas en el diff (clic y Shift+clic).
- [x] Convertir respuesta en borrador.

## E4: comentarios y publicacion

- [x] Borradores generales o anclados a linea/rango, validados contra el diff; edicion con version (sin sobrescrituras silenciosas).
- [x] Marcar bloques como revisados; aviso de bloques sin marcar al finalizar.
- [x] Vista previa exacta del payload (hash) y confirmacion explicita antes de publicar.
- [x] Publicacion via `gh api` con stdin; verificacion del head antes y despues; sin doble publicacion.
- [x] Timeout: reconciliacion contra las reviews remotas (mismo usuario, commit y cuerpo) o estado Desconocido.
- [x] Actualizar PR crea un snapshot nuevo; checkpoint explicito ("revisado hasta aqui").
- [x] Delta desde el checkpoint: entre heads (aviso de force-push), interdiff por archivo tras rebase, o diff completo con el motivo.
- [x] Archivos con el mismo cambio ya revisado y archivos que salieron del PR.
- [x] Refs propias por SHA (`refs/reviewlens/pr/<n>/sha/`), liberadas al avanzar el checkpoint.
- [x] Limpieza al iniciar: refs de PRs cerrados hace mas de 30 dias (configurable) y refs huerfanas.
- [x] Al iniciar, las publicaciones Pendientes pasan a Desconocidas; reintentar el mismo contenido verifica primero en GitHub.

## E5: hardening

- [x] Bandeja (`gh search prs`) con todas las cuentas de gh, cache local, pestanas, filtros y sincronizacion cada 5 min.
- [x] Cuenta de gh por repositorio sin cambiar la activa; respaldo automatico al importar repos privados.
- [x] Log local (sin contenido ni tokens) para el mantenimiento al iniciar; retencion de refs configurable.
- [x] R15: hilos existentes en el panel Conversaciones, con navegacion al diff, respuesta confirmada y resolver o reabrir (GraphQL), con estado fresco y permisos de la cuenta.
- [x] R14: borradores con aprobacion, descarte reversible, obsoletos tras un push con reanclaje y publicacion individual con reconciliacion.
- [x] Estado del espacio de trabajo por snapshot (pestana, bloque, archivo, scroll, seleccion) para retomar la revision.
- [x] R13: PR dependiente cuando la base es la rama head de otro PR abierto, con SHA y estado desconocido si no se puede comprobar.
- [x] R11: metodo, clase y archivo completo desde la seleccion, leidos por SHA (tree-sitter para Ruby y Rust; sin limites inventados ante errores de sintaxis).
- [x] R12: alcance por bloque sin inferir requisitos ausentes, hallazgos con id estable deduplicados por causa y evidencia, estado humano persistido y aviso ante afirmaciones de ejecucion.
