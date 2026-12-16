-- Phase 7: AgentTube .qlesson distillation, inter-bot delegations & persisted workflows
CREATE TABLE IF NOT EXISTS lessons (
    id                  TEXT PRIMARY KEY,
    title               TEXT NOT NULL,
    domain              TEXT NOT NULL,
    teacher_model       TEXT NOT NULL,
    verified_command    TEXT NOT NULL,
    verified_pass       INTEGER NOT NULL DEFAULT 1,
    payload_json        TEXT NOT NULL,
    sha256              TEXT NOT NULL,
    enabled             INTEGER NOT NULL DEFAULT 1,
    created_at          INTEGER NOT NULL
);

CREATE VIRTUAL TABLE IF NOT EXISTS lessons_fts USING fts5(
    id UNINDEXED,
    title,
    domain,
    tags
);

CREATE TABLE IF NOT EXISTS bot_lessons (
    bot_id              TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    lesson_id           TEXT NOT NULL REFERENCES lessons(id) ON DELETE CASCADE,
    PRIMARY KEY (bot_id, lesson_id)
);

CREATE TABLE IF NOT EXISTS delegations (
    id                  TEXT PRIMARY KEY,
    from_handle         TEXT NOT NULL,
    to_handle           TEXT NOT NULL,
    task_brief          TEXT NOT NULL,
    chain_json          TEXT NOT NULL,
    status              TEXT NOT NULL DEFAULT 'Running',
    created_at          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS workflows (
    id                  TEXT PRIMARY KEY,
    name                TEXT NOT NULL,
    owner_handle        TEXT NOT NULL,
    schedule            TEXT NOT NULL,
    objective           TEXT NOT NULL,
    active              INTEGER NOT NULL DEFAULT 1,
    created_at          INTEGER NOT NULL
);
