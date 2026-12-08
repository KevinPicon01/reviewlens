-- Repositorios locales vinculados a un owner/repo de GitHub (claves en minusculas).
CREATE TABLE repositories (
    owner TEXT NOT NULL,
    name TEXT NOT NULL,
    local_path TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    PRIMARY KEY (owner, name)
);

-- Snapshots inmutables de un PR en un par base/head concreto.
CREATE TABLE snapshots (
    id TEXT PRIMARY KEY,
    owner TEXT NOT NULL,
    repo TEXT NOT NULL,
    number INTEGER NOT NULL,
    base_sha TEXT NOT NULL,
    head_sha TEXT NOT NULL,
    diff_hash TEXT NOT NULL,
    merge_base TEXT,
    title TEXT NOT NULL,
    author TEXT NOT NULL,
    state TEXT NOT NULL,
    imported_at TEXT NOT NULL,
    payload TEXT NOT NULL,
    UNIQUE (owner, repo, number, head_sha, diff_hash)
);

CREATE INDEX snapshots_by_pr ON snapshots (owner, repo, number, imported_at DESC);
