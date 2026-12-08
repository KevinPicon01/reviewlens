-- Borradores de comentarios por snapshot. `version` evita sobrescrituras concurrentes.
CREATE TABLE drafts (
    id TEXT PRIMARY KEY,
    snapshot_id TEXT NOT NULL REFERENCES snapshots (id) ON DELETE CASCADE,
    version INTEGER NOT NULL,
    status TEXT NOT NULL,
    created_at TEXT NOT NULL,
    payload TEXT NOT NULL
);
CREATE INDEX drafts_by_snapshot ON drafts (snapshot_id, created_at);

-- Estado humano de cada bloque. Reanalizar elimina los bloques y sus estados.
CREATE TABLE block_states (
    snapshot_id TEXT NOT NULL,
    block_id TEXT NOT NULL,
    state TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (snapshot_id, block_id),
    FOREIGN KEY (snapshot_id, block_id) REFERENCES blocks (snapshot_id, id) ON DELETE CASCADE
);

-- Intentos de publicacion, guardados antes de enviar.
CREATE TABLE publications (
    id TEXT PRIMARY KEY,
    snapshot_id TEXT NOT NULL REFERENCES snapshots (id) ON DELETE CASCADE,
    payload_hash TEXT NOT NULL,
    status TEXT NOT NULL,
    created_at TEXT NOT NULL,
    payload TEXT NOT NULL
);
CREATE INDEX publications_by_snapshot ON publications (snapshot_id, created_at);
