PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS rea_projects (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    target_kind     TEXT NOT NULL,
    target_locator  TEXT NOT NULL,
    review_goal     TEXT,
    created_at      INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS rea_snapshots (
    id              TEXT PRIMARY KEY,
    project_id      TEXT NOT NULL REFERENCES rea_projects(id) ON DELETE CASCADE,
    version_label   TEXT NOT NULL,
    capture_mode    TEXT NOT NULL,
    warden_policy   TEXT NOT NULL,
    captured_at     INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS rea_artifacts (
    id              TEXT PRIMARY KEY,
    snapshot_id     TEXT NOT NULL REFERENCES rea_snapshots(id) ON DELETE CASCADE,
    kind            TEXT NOT NULL,
    sha256          TEXT NOT NULL,
    file_path       TEXT NOT NULL,
    locator         TEXT NOT NULL,
    byte_len        INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS rea_nodes (
    id              TEXT PRIMARY KEY,
    snapshot_id     TEXT NOT NULL REFERENCES rea_snapshots(id) ON DELETE CASCADE,
    node_key        TEXT NOT NULL,
    kind            TEXT NOT NULL,
    label           TEXT NOT NULL,
    attrs_json      TEXT NOT NULL,
    signature_hash  TEXT NOT NULL,
    artifact_id     TEXT NOT NULL REFERENCES rea_artifacts(id),
    UNIQUE(snapshot_id, node_key)
);

CREATE TABLE IF NOT EXISTS rea_edges (
    id              TEXT PRIMARY KEY,
    snapshot_id     TEXT NOT NULL REFERENCES rea_snapshots(id) ON DELETE CASCADE,
    src_node_id     TEXT NOT NULL REFERENCES rea_nodes(id) ON DELETE CASCADE,
    dst_node_id     TEXT NOT NULL REFERENCES rea_nodes(id) ON DELETE CASCADE,
    relation        TEXT NOT NULL,
    artifact_id     TEXT NOT NULL REFERENCES rea_artifacts(id)
);

CREATE TABLE IF NOT EXISTS rea_diffs (
    id               TEXT PRIMARY KEY,
    project_id       TEXT NOT NULL REFERENCES rea_projects(id) ON DELETE CASCADE,
    base_snap_id     TEXT NOT NULL REFERENCES rea_snapshots(id),
    head_snap_id     TEXT NOT NULL REFERENCES rea_snapshots(id),
    node_key         TEXT NOT NULL,
    change_kind      TEXT NOT NULL,
    summary          TEXT NOT NULL,
    base_artifact_id TEXT REFERENCES rea_artifacts(id),
    head_artifact_id TEXT REFERENCES rea_artifacts(id)
);

CREATE TABLE IF NOT EXISTS rea_claims (
    id                TEXT PRIMARY KEY,
    project_id        TEXT NOT NULL REFERENCES rea_projects(id) ON DELETE CASCADE,
    snapshot_id       TEXT NOT NULL REFERENCES rea_snapshots(id) ON DELETE CASCADE,
    subject           TEXT NOT NULL,
    certainty         TEXT NOT NULL CHECK (certainty IN ('Observed', 'Inferred', 'Unknown')),
    statement         TEXT NOT NULL,
    evidence_ids_json TEXT NOT NULL DEFAULT '[]',
    unknown_reason    TEXT,
    created_at        INTEGER NOT NULL,
    CHECK (
      (certainty = 'Unknown' AND unknown_reason IS NOT NULL AND length(trim(unknown_reason)) > 0)
      OR (certainty IN ('Observed', 'Inferred') AND evidence_ids_json != '[]')
    )
);
CREATE INDEX IF NOT EXISTS idx_rea_claims_filter ON rea_claims(project_id, certainty);
