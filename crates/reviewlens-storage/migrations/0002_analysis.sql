-- Resultado del analisis semantico de un snapshot. Reanalizar reemplaza el anterior.
-- El payload es la fuente de lectura; las tablas normalizadas aseguran integridad
-- (cada fragmento en un solo bloque) y sirven de ancla a estados de revision.
CREATE TABLE analyses (
    snapshot_id TEXT PRIMARY KEY REFERENCES snapshots (id) ON DELETE CASCADE,
    adapter TEXT NOT NULL,
    prompt_version TEXT NOT NULL,
    created_at TEXT NOT NULL,
    payload TEXT NOT NULL
);

CREATE TABLE fragments (
    snapshot_id TEXT NOT NULL REFERENCES analyses (snapshot_id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    file_index INTEGER NOT NULL,
    hunk_index INTEGER,
    path TEXT NOT NULL,
    PRIMARY KEY (snapshot_id, id)
);

CREATE TABLE blocks (
    snapshot_id TEXT NOT NULL REFERENCES analyses (snapshot_id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    position INTEGER NOT NULL,
    risk TEXT NOT NULL,
    payload TEXT NOT NULL,
    PRIMARY KEY (snapshot_id, id)
);

CREATE TABLE block_fragments (
    snapshot_id TEXT NOT NULL,
    block_id TEXT NOT NULL,
    fragment_id TEXT NOT NULL,
    PRIMARY KEY (snapshot_id, fragment_id),
    FOREIGN KEY (snapshot_id, block_id) REFERENCES blocks (snapshot_id, id) ON DELETE CASCADE,
    FOREIGN KEY (snapshot_id, fragment_id) REFERENCES fragments (snapshot_id, id) ON DELETE CASCADE
);
