# Roadmap

Entregas definidas en la especificacion (seccion 10). Este archivo refleja el estado del codigo.

## E0: spikes

- [x] Workspace Cargo + pnpm, Tauri 2, CI.
- [x] Importacion de PR por URL con `gh` (metadata, diff, verificacion de head estable).
- [x] Parser determinista de diff con IDs de linea y cobertura de casos limite.
- [x] Empaquetado macOS con firma ad-hoc (sin Apple Developer).
- [ ] Adaptador de Claude Code: modo no interactivo, streaming JSON, cancelacion.
- [ ] Verificacion del sandbox nativo del agente (escritura, red, secretos, publicacion).
- [ ] Consultas de bandeja (`gh search prs`).

## E1: setup, Home, snapshots y diff

- [x] Setup grafico: git, gh y cuenta activa, agente.
- [x] Workspace con lista de archivos y diff unificado.
- [ ] Persistencia SQLite de snapshots.
- [ ] Diff lado a lado y contexto expandible (lectura de objetos Git por SHA).
- [ ] Delta desde checkpoint e interdiff tras rebase.

## E2 a E5

Analisis semantico, chat contextual, comentarios y publicacion, hardening y piloto.
Ver la especificacion para el detalle.
