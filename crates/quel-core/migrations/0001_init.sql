PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS schema_migrations (
    version         INTEGER PRIMARY KEY,
    applied_at      INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS projects (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    root_path       TEXT NOT NULL UNIQUE,
    default_branch  TEXT NOT NULL DEFAULT 'main',
    repospine_db    TEXT,
    created_at      INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS bots (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    handle          TEXT NOT NULL UNIQUE,
    role            TEXT NOT NULL,
    pool_state      TEXT NOT NULL,
    runtime         TEXT NOT NULL,
    worktree_path   TEXT NOT NULL,
    instructions    TEXT NOT NULL,
    powers_json     TEXT NOT NULL,
    warden_yaml     TEXT NOT NULL,
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS agent_sessions (
    id              TEXT PRIMARY KEY,
    bot_id          TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    transport       TEXT NOT NULL,
    acp_session_id  TEXT,
    pool_state      TEXT NOT NULL CHECK (pool_state IN ('Hot', 'Warm', 'Cold', 'Tier1')),
    cgroup_unit     TEXT,
    pid             INTEGER,
    last_rss_kib    INTEGER NOT NULL DEFAULT 0,
    last_summary    TEXT,
    last_active_at  INTEGER NOT NULL,
    created_at      INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_agent_sessions_pool ON agent_sessions(pool_state, last_active_at);

CREATE TABLE IF NOT EXISTS threads (
    id              TEXT PRIMARY KEY,
    kind            TEXT NOT NULL CHECK (kind IN ('team', 'direct')),
    updated_at      INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS messages (
    id              TEXT PRIMARY KEY,
    thread_id       TEXT NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
    sender_name     TEXT NOT NULL,
    sender_handle   TEXT NOT NULL,
    is_user         INTEGER NOT NULL DEFAULT 0,
    body            TEXT NOT NULL,
    thinking_text   TEXT,
    submission_key  TEXT UNIQUE,
    created_at      INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_messages_thread ON messages(thread_id, created_at);

CREATE TABLE IF NOT EXISTS approvals (
    id              TEXT PRIMARY KEY,
    bot_handle      TEXT NOT NULL,
    kind            TEXT NOT NULL,
    title           TEXT NOT NULL,
    summary         TEXT NOT NULL,
    target_ref      TEXT NOT NULL,
    diff_text       TEXT NOT NULL,
    warden_policy   TEXT NOT NULL,
    status          TEXT NOT NULL CHECK (status IN ('Pending', 'Approved', 'Rejected')),
    decided_by      TEXT,
    created_at      INTEGER NOT NULL,
    decided_at      INTEGER
);

CREATE TABLE IF NOT EXISTS mcp_servers (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL UNIQUE,
    transport       TEXT NOT NULL,
    command_or_url  TEXT NOT NULL,
    secret_ref      TEXT,
    idle_reap_secs  INTEGER NOT NULL DEFAULT 300,
    enabled         INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS mcp_tool_catalog (
    server_id       TEXT NOT NULL REFERENCES mcp_servers(id) ON DELETE CASCADE,
    tool_name       TEXT NOT NULL,
    description     TEXT NOT NULL,
    schema_json     TEXT NOT NULL,
    is_mutating     INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (server_id, tool_name)
);

CREATE TABLE IF NOT EXISTS agent_mcp_allowlist (
    bot_id          TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    server_id       TEXT NOT NULL REFERENCES mcp_servers(id) ON DELETE CASCADE,
    tool_pattern    TEXT NOT NULL,
    require_hitl    INTEGER NOT NULL DEFAULT 1,
    max_calls_hour  INTEGER NOT NULL DEFAULT 60,
    PRIMARY KEY (bot_id, server_id, tool_pattern)
);

CREATE TABLE IF NOT EXISTS social_channels (
    id                  TEXT PRIMARY KEY,
    transport           TEXT NOT NULL,
    platform            TEXT NOT NULL,
    remote_channel_id   TEXT,
    remote_org_id       TEXT,
    secret_ref          TEXT,
    remote_slot_cap     INTEGER NOT NULL DEFAULT 9,
    daily_cap           INTEGER NOT NULL DEFAULT 3,
    min_spacing_mins    INTEGER NOT NULL DEFAULT 90,
    cooldown_until      INTEGER NOT NULL DEFAULT 0,
    enabled             INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS social_queue (
    id                  TEXT PRIMARY KEY,
    campaign_id         TEXT,
    channel_id          TEXT NOT NULL REFERENCES social_channels(id),
    bot_handle          TEXT NOT NULL,
    warden_mode         TEXT NOT NULL,
    post_kind           TEXT NOT NULL,
    body_text           TEXT NOT NULL,
    media_paths_json    TEXT NOT NULL DEFAULT '[]',
    metadata_json       TEXT NOT NULL DEFAULT '{}',
    content_hash        TEXT NOT NULL,
    idempotency_key     TEXT NOT NULL UNIQUE,
    revision            INTEGER NOT NULL DEFAULT 1,
    approved_revision   INTEGER,
    approved_by         TEXT,
    approved_at         INTEGER,
    status              TEXT NOT NULL CHECK (status IN (
                            'DRAFT','PENDING_APPROVAL','QUEUED_LOCAL',
                            'DRIPPED_REMOTE','PUBLISHED','FAILED','STALE_SKIPPED'
                        )),
    target_due_at       INTEGER NOT NULL,
    max_delay_mins      INTEGER NOT NULL DEFAULT 90,
    est_cost_usd        REAL NOT NULL DEFAULT 0.0,
    remote_post_id      TEXT,
    attempt_count       INTEGER NOT NULL DEFAULT 0,
    last_error          TEXT,
    created_at          INTEGER NOT NULL,
    updated_at          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS scheduled_jobs (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    bot_handle      TEXT NOT NULL,
    on_calendar     TEXT NOT NULL,
    prompt          TEXT NOT NULL,
    persistent      INTEGER NOT NULL DEFAULT 1,
    enabled         INTEGER NOT NULL DEFAULT 1,
    updated_at      INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS import_fingerprints (
    source_path     TEXT PRIMARY KEY,
    sha256          TEXT NOT NULL,
    imported_at     INTEGER NOT NULL
);
