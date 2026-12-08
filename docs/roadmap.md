# Roadmap

Entregas definidas en la especificacion (seccion 10). Este archivo refleja el estado del codigo.

## E0: spikes

- [x] Workspace Cargo + pnpm, Tauri 2, CI.
- [x] Importacion de PR por URL con `gh` (metadata, diff, verificacion de head estable).
- [x] Parser determinista de diff con IDs de linea y cobertura de casos limite.
- [x] Empaquetado macOS con firma ad-hoc (sin Apple Developer).
- [x] Adaptador de Claude Code: modo no interactivo, streaming JSON, cancelacion, timeout,
  entorno minimo, verificacion del evento init y deteccion de sesion vencida.
- [ ] Gate real del sandbox (G1-G3): `cargo run -p reviewlens-agents --example verify_sandbox`.
  Requiere sesion valida de `claude`.
- [ ] Consultas de bandeja (`gh search prs`).

## E1: setup, Home, snapshots y diff

- [x] Setup grafico: git, gh y cuenta activa, agente.
- [x] Workspace con lista de archivos y diff unificado.
- [x] Persistencia SQLite de snapshots (idempotentes) y lista de recientes en Home.
- [x] Vinculacion del clon local (remote validado) y descarga de commits a
  `refs/reviewlens/pr/N/*` sin tocar ramas del usuario.
- [x] Diff lado a lado y contexto expandible (lectura de objetos Git por SHA).
- [x] Vista acotada de archivos para el agente (sin secretos, symlinks ni submodulos).
- [ ] Delta desde checkpoint e interdiff tras rebase.

## E2: analisis semantico y riesgo

- [x] Inventario determinista de fragmentos (hunk o meta) y lotes acotados.
- [x] Agrupacion por el agente con `--json-schema`; validacion estricta (IDs, evidencia, formato),
  un reintento por lote y respaldo "Sin clasificar" con cobertura del 100%.
- [x] Reglas de riesgo que solo elevan (migraciones destructivas, permisos, dinero, secretos,
  dependencias).
- [x] Persistencia transaccional con version de prompt y adaptador.
- [x] UI: bloques, resumen (intencion declarada frente a inferida, categorias, riesgos, avisos),
  hallazgos y evidencia navegable, progreso y cancelacion.

## E3 a E5

Chat contextual, comentarios y publicacion, hardening y piloto. Ver la especificacion.
