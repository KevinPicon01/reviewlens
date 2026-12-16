-- Estado humano de cada hallazgo (por id estable de causa y evidencia).
CREATE TABLE finding_states (
    snapshot_id TEXT NOT NULL REFERENCES snapshots (id) ON DELETE CASCADE,
    finding_id TEXT NOT NULL,
    state TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (snapshot_id, finding_id)
);
