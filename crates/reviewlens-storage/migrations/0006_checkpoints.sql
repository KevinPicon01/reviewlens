-- Checkpoints de revision completa por PR (claves owner/repo en minusculas).
CREATE TABLE checkpoints (
    id TEXT PRIMARY KEY,
    owner TEXT NOT NULL,
    repo TEXT NOT NULL,
    number INTEGER NOT NULL,
    snapshot_id TEXT NOT NULL REFERENCES snapshots (id) ON DELETE CASCADE,
    reviewed_at TEXT NOT NULL,
    payload TEXT NOT NULL
);
CREATE INDEX checkpoints_by_pr ON checkpoints (owner, repo, number, reviewed_at DESC);
