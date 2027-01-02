pub mod migrator;
pub mod mission;
pub mod thread_engine;

use crate::models::{
    ApprovalItem, ApprovalStatus, Bot, BotPowers, BotRole, ChatMessage, PoolState, ThreadArtifact,
    ToolCallRecord, WorkspaceThread,
};
use crate::traits::ScheduledJob;
use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

const INIT_SQL: &str = include_str!("../../migrations/0001_init.sql");

pub(crate) const WORKSPACE_THREAD_SELECT: &str = "SELECT id, project_path, default_bot_handle,
        COALESCE(NULLIF(owner_bot_id, ''), default_bot_handle), title, created_at, updated_at,
        COALESCE(parent_thread_id, ''), COALESCE(mission_task_id, ''), COALESCE(compacted_summary, ''),
        COALESCE(compacted_through_seq, 0), COALESCE(rewind_seq, 0), COALESCE(NULLIF(thread_kind, ''), 'main'),
        (SELECT COUNT(*) FROM messages WHERE messages.thread_id = threads.id AND pinned = 1 AND hidden = 0)
     FROM threads";

pub(crate) fn map_workspace_thread(row: &rusqlite::Row<'_>) -> rusqlite::Result<WorkspaceThread> {
    let owner: String = row.get(3)?;
    let default_bot: String = row.get(2)?;
    Ok(WorkspaceThread {
        id: row.get(0)?,
        project_path: row.get(1)?,
        default_bot_handle: if owner.is_empty() {
            default_bot
        } else {
            owner.clone()
        },
        title: row.get(4)?,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
        owner_bot_id: owner,
        parent_thread_id: row.get(7)?,
        mission_task_id: row.get(8)?,
        compacted_summary: row.get(9)?,
        compacted_through_seq: row.get(10)?,
        rewind_seq: row.get(11)?,
        thread_kind: row.get(12)?,
        pin_count: row.get::<_, i64>(13)? as usize,
    })
}

fn thread_ids_owned_by(tx: &rusqlite::Transaction<'_>, bot: &str) -> Result<Vec<String>> {
    let direct = format!("direct:{bot}");
    let dm = format!("dm:{bot}");
    let direct_child = format!("{direct}:%");
    let dm_child = format!("{dm}:%");
    let mut stmt = tx.prepare(
        "SELECT id FROM threads
         WHERE owner_bot_id = ?1 OR default_bot_handle = ?1
            OR id = ?2 OR id = ?3 OR id LIKE ?4 OR id LIKE ?5",
    )?;
    let rows = stmt.query_map(params![bot, direct, dm, direct_child, dm_child], |row| {
        row.get(0)
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn purge_thread_rows(tx: &rusqlite::Transaction<'_>, thread_id: &str) -> Result<()> {
    tx.execute(
        "DELETE FROM messages WHERE thread_id = ?1",
        params![thread_id],
    )?;
    tx.execute(
        "DELETE FROM thread_artifacts WHERE thread_id = ?1",
        params![thread_id],
    )?;
    tx.execute(
        "DELETE FROM cli_session_ids WHERE thread_id = ?1",
        params![thread_id],
    )?;
    let allow = crate::security::thread_approval_allowlist_kv_key(thread_id);
    tx.execute("DELETE FROM kv_settings WHERE key = ?1", params![allow])?;
    tx.execute("DELETE FROM threads WHERE id = ?1", params![thread_id])?;
    Ok(())
}

pub fn normalize_bot_handle(handle: &str) -> String {
    let trimmed = handle.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with('@') {
        trimmed.to_string()
    } else {
        format!("@{trimmed}")
    }
}

/// Owner encoded in `direct:<handle>` / `direct:<handle>:...` / `dm:<handle>` thread ids.
pub fn owner_bot_id_from_thread_id(thread_id: &str) -> Option<String> {
    let rest = thread_id
        .strip_prefix("direct:")
        .or_else(|| thread_id.strip_prefix("dm:"))?;
    let handle = rest.split(':').next().unwrap_or("").trim();
    if handle.is_empty() {
        None
    } else {
        Some(normalize_bot_handle(handle))
    }
}

/// Strict per-bot membership: `owner_bot_id` or `direct:<handle>` / `direct:<handle>:...`.
pub fn thread_belongs_to_bot(
    thread_id: &str,
    owner_bot_id: &str,
    default_bot_handle: &str,
    bot_handle: &str,
) -> bool {
    let bot = normalize_bot_handle(bot_handle);
    if bot.is_empty() {
        return false;
    }
    let owner = if owner_bot_id.trim().is_empty() {
        default_bot_handle.trim()
    } else {
        owner_bot_id.trim()
    };
    if !owner.is_empty() && normalize_bot_handle(owner) == bot {
        return true;
    }
    let direct = format!("direct:{bot}");
    thread_id == direct || thread_id.starts_with(&format!("{direct}:"))
}

/// Persisted schema cache for one MCP tool (`mcp_tool_catalog`), allowing 0-spawn
/// `search_tools` / `describe_tool` progressive disclosure across restarts.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CachedMcpTool {
    pub server_id: String,
    pub tool_name: String,
    pub summary: String,
    pub input_schema_json: String,
    pub updated_at: i64,
}

/// Persisted VPS or GPU compute box discovered via `~/.ssh/config`, Tailscale, or 1-click pairing.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RemoteBoxRecord {
    pub id: String,
    pub name: String,
    pub provider_id: String,
    pub kind: String, // "vps" | "gpu"
    pub ssh_target: String,
    pub tailscale_ip: String,
    pub ssh_key_path: String,
    pub ollama_url: String,
    pub warden_ready: bool,
    pub last_checked_at: i64,
}

/// Persisted token/cost entry in `usage_ledger` (Phase 6 Usage Binding).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UsageLedgerEntry {
    pub id: String,
    pub thread_id: String,
    pub bot_handle: String,
    pub provider: String,
    pub model: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub cost_usd: f64,
    pub created_at: i64,
}

/// Persisted per-scope token & daily USD cap (`budget_policies`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BudgetPolicyRecord {
    pub scope_key: String,
    pub max_tokens_per_turn: u64,
    pub max_tokens_per_session: u64,
    pub max_usd_per_day: f64,
    pub auto_compact_pct: u8,
    pub updated_at: i64,
}

/// Persisted checkpoint for graceful 429 rate-limit pauses or handover compaction.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MissionCheckpoint {
    pub id: String,
    pub thread_id: String,
    pub bot_handle: String,
    pub reason: String,
    pub handover_note: String,
    pub resume_after_unix: i64,
    pub status: String, // "paused_429" | "compacted" | "resumed"
    pub created_at: i64,
}

/// Persisted Port / Test-DB / Docker-Compose lease for one git worktree (`worktree_leases`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorktreeLease {
    pub worktree_path: String,
    pub bot_handle: String,
    pub port_slot: u16,
    pub http_port: u16,
    pub test_db_path: String,
    pub compose_project_name: String,
    pub created_at: i64,
    pub last_used_at: i64,
}

/// Thread-safe single-writer SQLite WAL store (`$XDG_DATA_HOME/quel/quel.db`).
#[derive(Clone)]
pub struct QuelStore {
    conn: Arc<Mutex<Connection>>,
    db_path: PathBuf,
}

impl QuelStore {
    pub fn default_db_path() -> PathBuf {
        let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("quel").join("quel.db")
    }

    pub fn open_default() -> Result<Self> {
        Self::open(Self::default_db_path())
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let db_path = path.as_ref().to_path_buf();
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("failed to create dir {}", parent.display()))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
            }
        }
        let mut conn = Connection::open(&db_path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&db_path, std::fs::Permissions::from_mode(0o600));
        }
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 3000;
             PRAGMA journal_size_limit = 8388608;
             PRAGMA wal_autocheckpoint = 200;
             PRAGMA temp_store = MEMORY;
             PRAGMA cache_size = -2000;",
        )?;
        // O6: Skip re-running 169 lines of `INIT_SQL` DDL on every open once schema v1 exists.
        let has_v1: bool = conn
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'schema_migrations'",
                [],
                |_| Ok(()),
            )
            .is_ok()
            && conn
                .query_row(
                    "SELECT COALESCE(MAX(version), 0) >= 1 FROM schema_migrations",
                    [],
                    |r| r.get::<_, bool>(0),
                )
                .unwrap_or(false);
        if !has_v1 {
            conn.execute_batch(INIT_SQL)?;
            let now = Utc::now().timestamp();
            conn.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (1, ?1)",
                params![now],
            )?;
        }
        Self::apply_incremental_migrations(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            db_path,
        })
    }

    pub fn open_in_memory() -> Result<Self> {
        let mut conn = Connection::open_in_memory()?;
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;
             PRAGMA cache_size = -4000;",
        )?;
        conn.execute_batch(INIT_SQL)?;
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (1, ?1)",
            params![now],
        )?;
        Self::apply_incremental_migrations(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            db_path: PathBuf::from(":memory:"),
        })
    }

    /// Tracked incremental schema upgrades via `schema_migrations.version` (runs each version once).
    fn apply_incremental_migrations(conn: &mut Connection) -> Result<()> {
        let current_version: i64 = conn.query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |r| r.get(0),
        )?;
        if current_version < 2 {
            let tx = conn.transaction()?;
            let alter_stmts = [
                "ALTER TABLE bots ADD COLUMN provider TEXT NOT NULL DEFAULT ''",
                "ALTER TABLE bots ADD COLUMN model TEXT NOT NULL DEFAULT ''",
                "ALTER TABLE bots ADD COLUMN effort TEXT NOT NULL DEFAULT 'high'",
                "ALTER TABLE bots ADD COLUMN avatar TEXT NOT NULL DEFAULT ''",
                "ALTER TABLE threads ADD COLUMN project_path TEXT NOT NULL DEFAULT ''",
                "ALTER TABLE threads ADD COLUMN default_bot_handle TEXT NOT NULL DEFAULT ''",
                "ALTER TABLE threads ADD COLUMN title TEXT NOT NULL DEFAULT ''",
                "ALTER TABLE threads ADD COLUMN created_at INTEGER NOT NULL DEFAULT 0",
                "ALTER TABLE messages ADD COLUMN tool_calls_json TEXT NOT NULL DEFAULT '[]'",
                "ALTER TABLE messages ADD COLUMN duration_ms INTEGER",
            ];
            for sql in alter_stmts {
                if let Err(err) = tx.execute(sql, []) {
                    let msg = err.to_string().to_lowercase();
                    if !msg.contains("duplicate column name") {
                        return Err(err.into());
                    }
                }
            }
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS kv_settings (
                    key   TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS thread_artifacts (
                    id                  TEXT PRIMARY KEY,
                    thread_id           TEXT NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
                    path                TEXT NOT NULL,
                    kind                TEXT NOT NULL,
                    prompt              TEXT NOT NULL DEFAULT '',
                    style_type          TEXT NOT NULL DEFAULT '',
                    provider            TEXT NOT NULL DEFAULT '',
                    parent_artifact_id  TEXT,
                    created_at          INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_thread_artifacts_thread
                    ON thread_artifacts(thread_id, created_at DESC);
                CREATE INDEX IF NOT EXISTS idx_threads_project_path
                    ON threads(project_path);",
            )?;
            let now = Utc::now().timestamp();
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (2, ?1)",
                params![now],
            )?;
            tx.commit()?;
        }

        if current_version < 3 {
            let now = Utc::now().timestamp();
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS cli_session_ids (
                    thread_id   TEXT NOT NULL,
                    bot_handle  TEXT NOT NULL,
                    session_id  TEXT NOT NULL,
                    updated_at  INTEGER NOT NULL,
                    PRIMARY KEY (thread_id, bot_handle)
                );",
            )?;
            conn.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (3, ?1)",
                params![now],
            )?;
        }

        if current_version < 4 {
            let tx = conn.transaction()?;
            if let Err(err) = tx.execute(
                "ALTER TABLE threads ADD COLUMN owner_bot_id TEXT NOT NULL DEFAULT ''",
                [],
            ) {
                let msg = err.to_string().to_lowercase();
                if !msg.contains("duplicate column name") {
                    return Err(err.into());
                }
            }
            tx.execute_batch(
                "UPDATE threads
                 SET owner_bot_id = default_bot_handle
                 WHERE owner_bot_id = '' AND default_bot_handle != '';
                 CREATE INDEX IF NOT EXISTS idx_threads_owner_bot
                    ON threads(owner_bot_id, project_path);",
            )?;
            {
                let mut stmt = tx.prepare(
                    "SELECT id FROM threads WHERE owner_bot_id = '' AND (id LIKE 'direct:%' OR id LIKE 'dm:%')",
                )?;
                let ids: Vec<String> = stmt
                    .query_map([], |row| row.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                drop(stmt);
                for id in ids {
                    if let Some(owner) = owner_bot_id_from_thread_id(&id) {
                        tx.execute(
                            "UPDATE threads SET owner_bot_id = ?1 WHERE id = ?2",
                            params![owner, id],
                        )?;
                    }
                }
            }
            let now = Utc::now().timestamp();
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (4, ?1)",
                params![now],
            )?;
            tx.commit()?;
        }

        if current_version < 5 {
            let tx = conn.transaction()?;
            let alter_stmts = [
                "ALTER TABLE threads ADD COLUMN parent_thread_id TEXT NOT NULL DEFAULT ''",
                "ALTER TABLE threads ADD COLUMN mission_task_id TEXT NOT NULL DEFAULT ''",
                "ALTER TABLE threads ADD COLUMN compacted_summary TEXT NOT NULL DEFAULT ''",
                "ALTER TABLE threads ADD COLUMN compacted_through_seq INTEGER NOT NULL DEFAULT 0",
                "ALTER TABLE threads ADD COLUMN rewind_seq INTEGER NOT NULL DEFAULT 0",
                "ALTER TABLE threads ADD COLUMN thread_kind TEXT NOT NULL DEFAULT 'main'",
                "ALTER TABLE messages ADD COLUMN seq INTEGER NOT NULL DEFAULT 0",
                "ALTER TABLE messages ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0",
                "ALTER TABLE messages ADD COLUMN compacted INTEGER NOT NULL DEFAULT 0",
                "ALTER TABLE messages ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0",
            ];
            for sql in alter_stmts {
                if let Err(err) = tx.execute(sql, []) {
                    let msg = err.to_string().to_lowercase();
                    if !msg.contains("duplicate column name") {
                        return Err(err.into());
                    }
                }
            }
            tx.execute_batch(
                "UPDATE messages SET seq = (
                    SELECT COUNT(*) FROM messages AS m2
                    WHERE m2.thread_id = messages.thread_id
                      AND (m2.created_at < messages.created_at
                           OR (m2.created_at = messages.created_at AND m2.rowid <= messages.rowid))
                 ) WHERE seq = 0;
                 CREATE INDEX IF NOT EXISTS idx_messages_thread_seq
                    ON messages(thread_id, seq);
                 CREATE INDEX IF NOT EXISTS idx_threads_parent
                    ON threads(parent_thread_id);
                 CREATE INDEX IF NOT EXISTS idx_threads_mission
                    ON threads(mission_task_id);",
            )?;
            let now = Utc::now().timestamp();
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (5, ?1)",
                params![now],
            )?;
            tx.commit()?;
        }

        if current_version < 6 {
            let tx = conn.transaction()?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS missions (
                    id            TEXT PRIMARY KEY,
                    project_path  TEXT NOT NULL,
                    owner_bot_id  TEXT NOT NULL,
                    mode          TEXT NOT NULL,
                    goal          TEXT NOT NULL DEFAULT '',
                    status        TEXT NOT NULL,
                    brief         TEXT NOT NULL DEFAULT '',
                    repo_pulse    TEXT NOT NULL DEFAULT '',
                    locked        INTEGER NOT NULL DEFAULT 0,
                    created_at    INTEGER NOT NULL,
                    updated_at    INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS mission_tasks (
                    id             TEXT PRIMARY KEY,
                    mission_id     TEXT NOT NULL REFERENCES missions(id) ON DELETE CASCADE,
                    title          TEXT NOT NULL,
                    bot_handle     TEXT NOT NULL,
                    thread_id      TEXT NOT NULL DEFAULT '',
                    worktree_path  TEXT NOT NULL DEFAULT '',
                    file_scope     TEXT NOT NULL DEFAULT '',
                    status         TEXT NOT NULL,
                    race_group     TEXT NOT NULL DEFAULT '',
                    created_at     INTEGER NOT NULL,
                    updated_at     INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_missions_project
                    ON missions(project_path, owner_bot_id, updated_at DESC);
                CREATE INDEX IF NOT EXISTS idx_mission_tasks_mission
                    ON mission_tasks(mission_id, created_at ASC);",
            )?;
            let now = Utc::now().timestamp();
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (6, ?1)",
                params![now],
            )?;
            tx.commit()?;
        }

        if current_version < 7 {
            let tx = conn.transaction()?;
            let _ = tx.execute(
                "ALTER TABLE missions ADD COLUMN done_checks_json TEXT NOT NULL DEFAULT '[]'",
                [],
            );
            let _ = tx.execute(
                "ALTER TABLE missions ADD COLUMN non_goals_json TEXT NOT NULL DEFAULT '[]'",
                [],
            );
            let now = Utc::now().timestamp();
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (7, ?1)",
                params![now],
            )?;
            tx.commit()?;
        }

        // O7: Partial + covering indexes for pinned counts and visible message pagination.
        if current_version < 8 {
            let tx = conn.transaction()?;
            tx.execute_batch(
                "CREATE INDEX IF NOT EXISTS idx_messages_pinned
                    ON messages(thread_id) WHERE pinned = 1 AND hidden = 0;
                 CREATE INDEX IF NOT EXISTS idx_messages_thread_hidden_seq
                    ON messages(thread_id, hidden, seq DESC);",
            )?;
            let now = Utc::now().timestamp();
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (8, ?1)",
                params![now],
            )?;
            tx.commit()?;
        }

        // Phase 4: Extend existing `mcp_tool_catalog` with `updated_at` + index (0-spawn
        // progressive disclosure) and create `remote_boxes` for VPS / GPU boxes.
        if current_version < 9 {
            let tx = conn.transaction()?;
            if let Err(err) = tx.execute(
                "ALTER TABLE mcp_tool_catalog ADD COLUMN updated_at INTEGER NOT NULL DEFAULT 0",
                [],
            ) {
                let msg = err.to_string().to_lowercase();
                if !msg.contains("duplicate column name") {
                    return Err(err.into());
                }
            }
            tx.execute_batch(
                "CREATE INDEX IF NOT EXISTS idx_mcp_tool_catalog_server
                    ON mcp_tool_catalog(server_id);
                CREATE TABLE IF NOT EXISTS remote_boxes (
                    id              TEXT PRIMARY KEY,
                    name            TEXT NOT NULL,
                    provider_id     TEXT NOT NULL DEFAULT '',
                    kind            TEXT NOT NULL DEFAULT 'vps',
                    ssh_target      TEXT NOT NULL DEFAULT '',
                    tailscale_ip    TEXT NOT NULL DEFAULT '',
                    ssh_key_path    TEXT NOT NULL DEFAULT '',
                    ollama_url      TEXT NOT NULL DEFAULT '',
                    warden_ready    INTEGER NOT NULL DEFAULT 0,
                    last_checked_at INTEGER NOT NULL DEFAULT 0
                );
                CREATE INDEX IF NOT EXISTS idx_remote_boxes_kind
                    ON remote_boxes(kind, name);",
            )?;
            let now = Utc::now().timestamp();
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (9, ?1)",
                params![now],
            )?;
            tx.commit()?;
        }

        // Phase 6: Hard Token & Quota Binding (`usage_ledger`, `budget_policies`, `mission_checkpoints`).
        if current_version < 10 {
            let tx = conn.transaction()?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS usage_ledger (
                    id                 TEXT PRIMARY KEY,
                    thread_id          TEXT NOT NULL,
                    bot_handle         TEXT NOT NULL,
                    provider           TEXT NOT NULL DEFAULT '',
                    model              TEXT NOT NULL DEFAULT '',
                    input_tokens       INTEGER NOT NULL DEFAULT 0,
                    output_tokens      INTEGER NOT NULL DEFAULT 0,
                    cache_read_tokens  INTEGER NOT NULL DEFAULT 0,
                    cache_write_tokens INTEGER NOT NULL DEFAULT 0,
                    cost_usd           REAL NOT NULL DEFAULT 0.0,
                    created_at         INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_usage_ledger_thread
                    ON usage_ledger(thread_id, created_at DESC);
                CREATE INDEX IF NOT EXISTS idx_usage_ledger_created
                    ON usage_ledger(created_at DESC);
                CREATE TABLE IF NOT EXISTS budget_policies (
                    scope_key              TEXT PRIMARY KEY,
                    max_tokens_per_turn    INTEGER NOT NULL DEFAULT 250000,
                    max_tokens_per_session INTEGER NOT NULL DEFAULT 2000000,
                    max_usd_per_day        REAL NOT NULL DEFAULT 25.0,
                    auto_compact_pct       INTEGER NOT NULL DEFAULT 60,
                    updated_at             INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS mission_checkpoints (
                    id                TEXT PRIMARY KEY,
                    thread_id         TEXT NOT NULL,
                    bot_handle        TEXT NOT NULL,
                    reason            TEXT NOT NULL DEFAULT '',
                    handover_note     TEXT NOT NULL DEFAULT '',
                    resume_after_unix INTEGER NOT NULL DEFAULT 0,
                    status            TEXT NOT NULL DEFAULT 'paused_429',
                    created_at        INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_mission_checkpoints_status
                    ON mission_checkpoints(status, resume_after_unix ASC);",
            )?;
            let now = Utc::now().timestamp();
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (10, ?1)",
                params![now],
            )?;
            tx.commit()?;
        }

        // Phase 7: Worktree Port/DB/Compose Lease Manager (`worktree_leases`).
        if current_version < 11 {
            let tx = conn.transaction()?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS worktree_leases (
                    worktree_path        TEXT PRIMARY KEY,
                    bot_handle           TEXT NOT NULL DEFAULT '',
                    port_slot            INTEGER NOT NULL UNIQUE,
                    http_port            INTEGER NOT NULL UNIQUE,
                    test_db_path         TEXT NOT NULL DEFAULT '',
                    compose_project_name TEXT NOT NULL DEFAULT '',
                    created_at           INTEGER NOT NULL,
                    last_used_at         INTEGER NOT NULL
                );",
            )?;
            let now = Utc::now().timestamp();
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (11, ?1)",
                params![now],
            )?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn upsert_worktree_lease(&self, lease: &WorktreeLease) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO worktree_leases
                (worktree_path, bot_handle, port_slot, http_port, test_db_path, compose_project_name, created_at, last_used_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(worktree_path) DO UPDATE SET
                bot_handle = excluded.bot_handle,
                last_used_at = excluded.last_used_at",
            params![
                lease.worktree_path,
                lease.bot_handle,
                lease.port_slot as i64,
                lease.http_port as i64,
                lease.test_db_path,
                lease.compose_project_name,
                lease.created_at,
                lease.last_used_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_worktree_leases(&self) -> Result<Vec<WorktreeLease>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare(
            "SELECT worktree_path, bot_handle, port_slot, http_port, test_db_path, compose_project_name, created_at, last_used_at
             FROM worktree_leases ORDER BY port_slot ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(WorktreeLease {
                worktree_path: row.get(0)?,
                bot_handle: row.get(1)?,
                port_slot: row.get::<_, i64>(2)? as u16,
                http_port: row.get::<_, i64>(3)? as u16,
                test_db_path: row.get(4)?,
                compose_project_name: row.get(5)?,
                created_at: row.get(6)?,
                last_used_at: row.get(7)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn delete_worktree_lease(&self, worktree_path: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "DELETE FROM worktree_leases WHERE worktree_path = ?1",
            params![worktree_path],
        )?;
        Ok(())
    }

    pub fn record_usage(&self, entry: &UsageLedgerEntry) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO usage_ledger
                (id, thread_id, bot_handle, provider, model, input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, cost_usd, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                entry.id,
                entry.thread_id,
                entry.bot_handle,
                entry.provider,
                entry.model,
                entry.input_tokens as i64,
                entry.output_tokens as i64,
                entry.cache_read_tokens as i64,
                entry.cache_write_tokens as i64,
                entry.cost_usd,
                if entry.created_at > 0 {
                    entry.created_at
                } else {
                    Utc::now().timestamp()
                }
            ],
        )?;
        Ok(())
    }

    pub fn thread_usage_totals(&self, thread_id: &str) -> Result<(u64, f64)> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let (toks, usd): (i64, f64) = conn.query_row(
            "SELECT COALESCE(SUM(input_tokens + output_tokens + cache_read_tokens + cache_write_tokens), 0),
                    COALESCE(SUM(cost_usd), 0.0)
             FROM usage_ledger WHERE thread_id = ?1",
            params![thread_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok((toks.max(0) as u64, usd))
    }

    pub fn daily_spend_usd(&self) -> Result<f64> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let since = Utc::now().timestamp() - 86_400;
        let usd: f64 = conn.query_row(
            "SELECT COALESCE(SUM(cost_usd), 0.0) FROM usage_ledger WHERE created_at >= ?1",
            params![since],
            |r| r.get(0),
        )?;
        Ok(usd)
    }

    pub fn upsert_budget_policy(&self, policy: &BudgetPolicyRecord) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO budget_policies (scope_key, max_tokens_per_turn, max_tokens_per_session, max_usd_per_day, auto_compact_pct, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(scope_key) DO UPDATE SET
                max_tokens_per_turn = excluded.max_tokens_per_turn,
                max_tokens_per_session = excluded.max_tokens_per_session,
                max_usd_per_day = excluded.max_usd_per_day,
                auto_compact_pct = excluded.auto_compact_pct,
                updated_at = excluded.updated_at",
            params![
                policy.scope_key,
                policy.max_tokens_per_turn as i64,
                policy.max_tokens_per_session as i64,
                policy.max_usd_per_day,
                policy.auto_compact_pct as i64,
                Utc::now().timestamp(),
            ],
        )?;
        Ok(())
    }

    pub fn get_budget_policy(&self, scope_key: &str) -> Result<Option<BudgetPolicyRecord>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare(
            "SELECT scope_key, max_tokens_per_turn, max_tokens_per_session, max_usd_per_day, auto_compact_pct, updated_at
             FROM budget_policies WHERE scope_key = ?1",
        )?;
        let mut rows = stmt.query(params![scope_key])?;
        if let Some(row) = rows.next()? {
            Ok(Some(BudgetPolicyRecord {
                scope_key: row.get(0)?,
                max_tokens_per_turn: row.get::<_, i64>(1)?.max(0) as u64,
                max_tokens_per_session: row.get::<_, i64>(2)?.max(0) as u64,
                max_usd_per_day: row.get(3)?,
                auto_compact_pct: row.get::<_, i64>(4)?.clamp(10, 95) as u8,
                updated_at: row.get(5)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn save_mission_checkpoint(&self, cp: &MissionCheckpoint) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO mission_checkpoints (id, thread_id, bot_handle, reason, handover_note, resume_after_unix, status, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                handover_note = excluded.handover_note,
                resume_after_unix = excluded.resume_after_unix,
                status = excluded.status",
            params![
                cp.id,
                cp.thread_id,
                cp.bot_handle,
                cp.reason,
                cp.handover_note,
                cp.resume_after_unix,
                cp.status,
                cp.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_pending_checkpoints(&self) -> Result<Vec<MissionCheckpoint>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare(
            "SELECT id, thread_id, bot_handle, reason, handover_note, resume_after_unix, status, created_at
             FROM mission_checkpoints WHERE status = 'paused_429' ORDER BY resume_after_unix ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(MissionCheckpoint {
                id: row.get(0)?,
                thread_id: row.get(1)?,
                bot_handle: row.get(2)?,
                reason: row.get(3)?,
                handover_note: row.get(4)?,
                resume_after_unix: row.get(5)?,
                status: row.get(6)?,
                created_at: row.get(7)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn mark_checkpoint_resumed(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "UPDATE mission_checkpoints SET status = 'resumed' WHERE id = ?1",
            params![id],
        )?;
        Ok(())
    }

    pub fn upsert_mcp_tool_catalog(&self, tools: &[CachedMcpTool]) -> Result<()> {
        if tools.is_empty() {
            return Ok(());
        }
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction()?;
        for t in tools {
            // Ensure parent row exists in `mcp_servers` to satisfy foreign key constraint.
            let (srv_name, srv_tr, srv_cmd) = crate::mcp_mux::find_mcp_catalog_entry(&t.server_id)
                .map(|e| (e.name, e.transport, e.command_or_url))
                .unwrap_or((t.server_id.as_str(), "streamable_http", ""));
            tx.execute(
                "INSERT OR IGNORE INTO mcp_servers (id, name, transport, command_or_url, enabled)
                 VALUES (?1, ?2, ?3, ?4, 1)",
                params![t.server_id, srv_name, srv_tr, srv_cmd],
            )?;
            tx.execute(
                "INSERT INTO mcp_tool_catalog (server_id, tool_name, description, schema_json, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(server_id, tool_name) DO UPDATE SET
                    description = excluded.description,
                    schema_json = excluded.schema_json,
                    updated_at = excluded.updated_at",
                params![
                    t.server_id,
                    t.tool_name,
                    t.summary,
                    t.input_schema_json,
                    if t.updated_at > 0 {
                        t.updated_at
                    } else {
                        Utc::now().timestamp()
                    }
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn load_mcp_tool_catalog(&self, server_id: Option<&str>) -> Result<Vec<CachedMcpTool>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut out = Vec::new();
        if let Some(sid) = server_id {
            let mut stmt = conn.prepare(
                "SELECT server_id, tool_name, description, schema_json, updated_at
                 FROM mcp_tool_catalog WHERE server_id = ?1 ORDER BY tool_name ASC",
            )?;
            let rows = stmt.query_map(params![sid], |row| {
                Ok(CachedMcpTool {
                    server_id: row.get(0)?,
                    tool_name: row.get(1)?,
                    summary: row.get(2)?,
                    input_schema_json: row.get(3)?,
                    updated_at: row.get(4)?,
                })
            })?;
            for row in rows {
                out.push(row?);
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT server_id, tool_name, description, schema_json, updated_at
                 FROM mcp_tool_catalog ORDER BY server_id ASC, tool_name ASC",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(CachedMcpTool {
                    server_id: row.get(0)?,
                    tool_name: row.get(1)?,
                    summary: row.get(2)?,
                    input_schema_json: row.get(3)?,
                    updated_at: row.get(4)?,
                })
            })?;
            for row in rows {
                out.push(row?);
            }
        }
        Ok(out)
    }

    pub fn delete_mcp_tool_catalog(&self, server_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "DELETE FROM mcp_tool_catalog WHERE server_id = ?1",
            params![server_id],
        )?;
        Ok(())
    }

    pub fn upsert_remote_box(&self, record: &RemoteBoxRecord) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO remote_boxes
                (id, name, provider_id, kind, ssh_target, tailscale_ip, ssh_key_path, ollama_url, warden_ready, last_checked_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                provider_id = excluded.provider_id,
                kind = excluded.kind,
                ssh_target = excluded.ssh_target,
                tailscale_ip = excluded.tailscale_ip,
                ssh_key_path = excluded.ssh_key_path,
                ollama_url = excluded.ollama_url,
                warden_ready = excluded.warden_ready,
                last_checked_at = excluded.last_checked_at",
            params![
                record.id,
                record.name,
                record.provider_id,
                record.kind,
                record.ssh_target,
                record.tailscale_ip,
                record.ssh_key_path,
                record.ollama_url,
                if record.warden_ready { 1i64 } else { 0i64 },
                record.last_checked_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_remote_boxes(&self) -> Result<Vec<RemoteBoxRecord>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare(
            "SELECT id, name, provider_id, kind, ssh_target, tailscale_ip, ssh_key_path, ollama_url, warden_ready, last_checked_at
             FROM remote_boxes ORDER BY kind ASC, name ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(RemoteBoxRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                provider_id: row.get(2)?,
                kind: row.get(3)?,
                ssh_target: row.get(4)?,
                tailscale_ip: row.get(5)?,
                ssh_key_path: row.get(6)?,
                ollama_url: row.get(7)?,
                warden_ready: row.get::<_, i64>(8)? != 0,
                last_checked_at: row.get(9)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn delete_remote_box(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute("DELETE FROM remote_boxes WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Persist the latest CLI session ID for a `(thread_id, bot_handle)` pair.
    pub fn save_cli_session_id(
        &self,
        thread_id: &str,
        bot_handle: &str,
        session_id: &str,
    ) -> Result<()> {
        if session_id.trim().is_empty() {
            return self.clear_cli_session_id(thread_id, bot_handle);
        }
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO cli_session_ids (thread_id, bot_handle, session_id, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(thread_id, bot_handle) DO UPDATE SET
                session_id = excluded.session_id,
                updated_at = excluded.updated_at",
            params![
                thread_id,
                bot_handle,
                session_id.trim(),
                Utc::now().timestamp()
            ],
        )?;
        Ok(())
    }

    pub fn clear_cli_session_id(&self, thread_id: &str, bot_handle: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "DELETE FROM cli_session_ids WHERE thread_id = ?1 AND bot_handle = ?2",
            params![thread_id, bot_handle],
        )?;
        Ok(())
    }

    pub fn list_cli_session_ids(&self) -> Result<HashMap<(String, String), String>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare(
            "SELECT thread_id, bot_handle, session_id FROM cli_session_ids ORDER BY updated_at ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                (row.get::<_, String>(0)?, row.get::<_, String>(1)?),
                row.get(2)?,
            ))
        })?;
        let mut ids = HashMap::new();
        for row in rows {
            let (key, session_id) = row?;
            ids.insert(key, session_id);
        }
        Ok(ids)
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare("SELECT value FROM kv_settings WHERE key = ?1")?;
        let mut rows = stmt.query(params![key])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO kv_settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn delete_setting(&self, key: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute("DELETE FROM kv_settings WHERE key = ?1", params![key])?;
        Ok(())
    }

    /// Atomically read, transform, and conditionally persist a `kv_settings` entry inside a
    /// `BEGIN IMMEDIATE` SQLite transaction. If `f` returns `(Some(new_val), out)`, the write
    /// is committed before returning; if `f` returns `(None, out)`, no write occurs.
    pub fn update_setting_atomic<T, F>(&self, key: &str, f: F) -> Result<T>
    where
        F: FnOnce(Option<String>) -> Result<(Option<String>, T)>,
    {
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let current: Option<String> = {
            let mut stmt = tx.prepare("SELECT value FROM kv_settings WHERE key = ?1")?;
            let mut rows = stmt.query(params![key])?;
            if let Some(row) = rows.next()? {
                Some(row.get(0)?)
            } else {
                None
            }
        };
        let (next_val, out) = f(current)?;
        if let Some(val) = next_val {
            tx.execute(
                "INSERT INTO kv_settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, val],
            )?;
        }
        tx.commit()?;
        Ok(out)
    }

    /// Atomically check and (for once-only grants) consume a durable approval grant in SQLite.
    pub fn claim_thread_approval_grant(
        &self,
        ctx: &crate::security::ApprovalScopeContext,
        now_unix: i64,
    ) -> Result<crate::security::GrantCheckOutcome> {
        crate::security::claim_thread_approval_grant(self, ctx, now_unix)
    }

    /// Persist a thread-scoped Warden allowlist in `kv_settings` keyed by `thread_id`.
    pub fn save_thread_approval_allowlist(
        &self,
        list: &crate::security::ThreadApprovalAllowlist,
    ) -> Result<()> {
        crate::security::save_thread_approval_allowlist(self, list)
    }

    pub fn load_thread_approval_allowlist(
        &self,
        thread_id: &str,
    ) -> crate::security::ThreadApprovalAllowlist {
        crate::security::load_thread_approval_allowlist(self, thread_id)
    }

    /// Drop the persisted allowlist when a thread is reset or closed.
    pub fn clear_thread_approval_allowlist(&self, thread_id: &str) -> Result<()> {
        crate::security::clear_thread_approval_allowlist(self, thread_id)
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    pub fn save_bot(&self, bot: &Bot, warden_yaml: &str) -> Result<String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        Self::save_bot_on_conn(&conn, bot, warden_yaml)
    }

    pub(crate) fn save_bot_on_conn(
        conn: &Connection,
        bot: &Bot,
        warden_yaml: &str,
    ) -> Result<String> {
        let now = Utc::now().timestamp();
        let id = Uuid::now_v7().to_string();
        let role_str = serde_json::to_string(&bot.role)?;
        let pool_str = serde_json::to_string(&bot.pool)?;
        let powers_json = serde_json::to_string(&bot.powers)?;
        let provider = if bot.provider.trim().is_empty() {
            bot.runtime.clone()
        } else {
            bot.provider.clone()
        };
        let model = if bot.model.trim().is_empty() {
            crate::runtime::default_model_for_provider(&provider).to_string()
        } else {
            bot.model.clone()
        };
        let effort = if bot.effort.trim().is_empty() {
            "high".to_string()
        } else {
            bot.effort.clone()
        };
        let avatar = if bot.avatar.trim().is_empty() {
            bot.role.default_avatar_for_bot(&bot.handle).to_string()
        } else {
            bot.avatar.trim().to_string()
        };
        let persisted_id: String = conn.query_row(
            "INSERT INTO bots (id, name, handle, role, pool_state, runtime, provider, model, effort, worktree_path, instructions, powers_json, warden_yaml, avatar, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15)
             ON CONFLICT(handle) DO UPDATE SET
                name = excluded.name,
                role = excluded.role,
                pool_state = excluded.pool_state,
                runtime = excluded.runtime,
                provider = excluded.provider,
                model = excluded.model,
                effort = excluded.effort,
                worktree_path = excluded.worktree_path,
                instructions = excluded.instructions,
                powers_json = excluded.powers_json,
                warden_yaml = excluded.warden_yaml,
                avatar = excluded.avatar,
                updated_at = excluded.updated_at
             RETURNING id",
            params![
                id,
                bot.name,
                bot.handle,
                role_str,
                pool_str,
                bot.runtime,
                provider,
                model,
                effort,
                bot.worktree,
                bot.instructions,
                powers_json,
                warden_yaml,
                avatar,
                now
            ],
            |row| row.get(0),
        )?;
        Ok(persisted_id)
    }

    pub fn list_bots(&self) -> Result<Vec<Bot>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare(
            "SELECT name, handle, role, pool_state, runtime, provider, model, effort, worktree_path, instructions, powers_json, avatar
             FROM bots ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let handle: String = row.get(1)?;
            let role_s: String = row.get(2)?;
            let pool_s: String = row.get(3)?;
            let runtime: String = row.get(4)?;
            let raw_provider: String = row.get(5)?;
            let raw_model: String = row.get(6)?;
            let raw_effort: String = row.get(7)?;
            let powers_s: String = row.get(10)?;
            let raw_avatar: String = row.get(11)?;
            let role: BotRole = serde_json::from_str(&role_s).unwrap_or(BotRole::Custom);
            let pool: PoolState = serde_json::from_str(&pool_s).unwrap_or(PoolState::Cold);
            let powers: BotPowers = serde_json::from_str(&powers_s).unwrap_or_default();
            let provider = if raw_provider.trim().is_empty() {
                runtime.clone()
            } else {
                raw_provider
            };
            let model = if raw_model.trim().is_empty() {
                crate::runtime::default_model_for_provider(&provider).to_string()
            } else {
                raw_model
            };
            let effort = if raw_effort.trim().is_empty() {
                "high".to_string()
            } else {
                raw_effort
            };
            let avatar = if raw_avatar.trim().is_empty() {
                role.default_avatar_for_bot(&handle).to_string()
            } else {
                raw_avatar
            };
            Ok(Bot {
                name: row.get(0)?,
                handle,
                role,
                pool,
                runtime,
                provider,
                model,
                effort,
                worktree: row.get(8)?,
                rss_mib: if pool == PoolState::Tier1 { 4.0 } else { 0.0 },
                status_text: "Loaded from quel.db".into(),
                instructions: row.get(9)?,
                powers,
                avatar,
            })
        })?;
        let bots = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(bots)
    }

    pub fn delete_bot(&self, handle: &str) -> Result<bool> {
        let normalized = normalize_bot_handle(handle);
        if normalized.is_empty() {
            return Ok(false);
        }
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction()?;
        let ids = thread_ids_owned_by(&tx, &normalized)?;
        for id in &ids {
            purge_thread_rows(&tx, id)?;
        }
        let rows = tx.execute("DELETE FROM bots WHERE handle = ?1", params![&normalized])?;
        tx.commit()?;
        Ok(rows > 0)
    }

    /// Drop threads whose owner bot is no longer in `bots`. Used after a bot was
    /// deleted by an older build that left the sidebar rows behind.
    pub fn delete_orphan_bot_threads(&self) -> Result<usize> {
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction()?;
        let bots: std::collections::HashSet<String> = {
            let mut stmt = tx.prepare("SELECT handle FROM bots")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut stmt = tx.prepare(
            "SELECT id, owner_bot_id, default_bot_handle FROM threads
             WHERE owner_bot_id != '' OR default_bot_handle != ''
                OR id LIKE 'direct:%' OR id LIKE 'dm:%'",
        )?;
        let candidates: Vec<(String, String, String)> = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        drop(stmt);
        let mut n = 0usize;
        for (id, owner, default_bot) in candidates {
            let owner = if owner.trim().is_empty() {
                default_bot
            } else {
                owner
            };
            let owner = if owner.trim().is_empty() {
                owner_bot_id_from_thread_id(&id).unwrap_or_default()
            } else {
                normalize_bot_handle(&owner)
            };
            if owner.is_empty() || bots.contains(&owner) {
                continue;
            }
            purge_thread_rows(&tx, &id)?;
            n += 1;
        }
        tx.commit()?;
        Ok(n)
    }

    pub fn append_message(
        &self,
        thread_id: &str,
        kind: &str,
        msg: &ChatMessage,
        submission_key: Option<&str>,
    ) -> Result<()> {
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction()?;
        let now = Utc::now().timestamp();
        let owner = owner_bot_id_from_thread_id(thread_id).unwrap_or_default();
        tx.execute(
            "INSERT INTO threads (id, kind, updated_at, owner_bot_id) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET
                updated_at = excluded.updated_at,
                owner_bot_id = CASE
                    WHEN threads.owner_bot_id = '' THEN excluded.owner_bot_id
                    ELSE threads.owner_bot_id
                END",
            params![thread_id, kind, now, owner],
        )?;
        let id = Uuid::now_v7().to_string();
        // N5: Centralize secret redaction at the SQLite persistence boundary so API keys or
        // tokens from user prompts, pooled daemons, or HTTP runtimes never land on disk.
        let safe_body = crate::context::output_compressor::redact_secrets(&msg.body);
        let safe_thinking = msg
            .thinking
            .as_deref()
            .map(crate::context::output_compressor::redact_secrets);
        let safe_tools: Vec<crate::models::ToolCallRecord> = msg
            .tool_calls
            .iter()
            .map(|t| {
                let mut cloned = t.clone();
                cloned.summary = crate::context::output_compressor::redact_secrets(&cloned.summary);
                cloned
            })
            .collect();
        let tool_calls_json = serde_json::to_string(&safe_tools).unwrap_or_else(|_| "[]".into());
        let duration_ms_i64 = msg.duration_ms.map(|d| d as i64);
        let seq: i64 = tx.query_row(
            "SELECT COALESCE(MAX(seq), 0) + 1 FROM messages WHERE thread_id = ?1",
            params![thread_id],
            |r| r.get(0),
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO messages (id, thread_id, sender_name, sender_handle, is_user, body, thinking_text, tool_calls_json, duration_ms, submission_key, created_at, seq, pinned, compacted, hidden)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 0, 0, 0)",
            params![
                id,
                thread_id,
                msg.sender,
                msg.handle,
                if msg.is_user { 1 } else { 0 },
                safe_body,
                safe_thinking,
                tool_calls_json,
                duration_ms_i64,
                submission_key,
                now,
                seq
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_messages(&self, thread_id: &str, limit: usize) -> Result<Vec<ChatMessage>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare(
            "SELECT sender_name, sender_handle, is_user, body, thinking_text, tool_calls_json, duration_ms, created_at
             FROM messages WHERE thread_id = ?1 AND hidden = 0 ORDER BY seq DESC, created_at DESC, rowid DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![thread_id, limit as i64], |row| {
            let ts: i64 = row.get(7)?;
            let time_str = chrono::DateTime::from_timestamp(ts, 0)
                .map(|dt| dt.format("%H:%M").to_string())
                .unwrap_or_else(|| "now".into());
            let tool_calls_s: String = row.get(5).unwrap_or_else(|_| "[]".into());
            let tool_calls: Vec<ToolCallRecord> =
                serde_json::from_str(&tool_calls_s).unwrap_or_default();
            let duration_ms: Option<u64> = row
                .get::<_, Option<i64>>(6)
                .ok()
                .flatten()
                .map(|v| v.max(0) as u64);
            Ok(ChatMessage {
                sender: row.get(0)?,
                handle: row.get(1)?,
                timestamp: time_str,
                body: row.get(3)?,
                thinking: row.get(4)?,
                thinking_expanded: false,
                tool_calls,
                duration_ms,
                ask_card: None,
                is_user: row.get::<_, i64>(2)? != 0,
            })
        })?;
        let mut msgs: Vec<ChatMessage> = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        msgs.reverse();
        Ok(msgs)
    }

    pub fn create_workspace_thread(
        &self,
        project_path: &str,
        default_bot_handle: &str,
        title: Option<&str>,
    ) -> Result<WorkspaceThread> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let now = Utc::now().timestamp();
        let id = format!("thread:{}", Uuid::now_v7());
        let owner = normalize_bot_handle(default_bot_handle);
        let clean_title = title
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("New thread")
            .to_string();
        conn.execute(
            "INSERT INTO threads (id, kind, project_path, default_bot_handle, owner_bot_id, title, created_at, updated_at, thread_kind)
             VALUES (?1, 'direct', ?2, ?3, ?3, ?4, ?5, ?5, 'main')",
            params![id, project_path, owner, clean_title, now],
        )?;
        Ok(WorkspaceThread {
            id,
            project_path: project_path.to_string(),
            default_bot_handle: owner.clone(),
            title: clean_title,
            created_at: now,
            updated_at: now,
            owner_bot_id: owner,
            ..WorkspaceThread::default()
        })
    }

    pub fn list_workspace_threads(&self, project_path: &str) -> Result<Vec<WorkspaceThread>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare(&format!(
            "{WORKSPACE_THREAD_SELECT} WHERE project_path = ?1 ORDER BY created_at ASC, rowid ASC"
        ))?;
        let rows = stmt.query_map(params![project_path], map_workspace_thread)?;
        let threads = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(threads)
    }

    /// Threads owned by `bot_handle` in this project, plus that bot's `direct:<handle>` thread.
    /// Never returns another bot's threads, including `direct:@bot10` vs `direct:@bot1`.
    pub fn list_workspace_threads_for_bot(
        &self,
        project_path: &str,
        bot_handle: &str,
    ) -> Result<Vec<WorkspaceThread>> {
        let bot = normalize_bot_handle(bot_handle);
        let direct_id = format!("direct:{bot}");
        let direct_prefix = format!("{direct_id}:%");
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare(&format!(
            "{WORKSPACE_THREAD_SELECT}
             WHERE (
                owner_bot_id = ?2
                OR (owner_bot_id = '' AND default_bot_handle = ?2)
                OR id = ?3
                OR id LIKE ?4
             )
             AND (
                project_path = ?1
                OR id = ?3
                OR id LIKE ?4
             )
             AND COALESCE(NULLIF(thread_kind, ''), 'main') != 'btw'
             ORDER BY CASE WHEN id = ?3 THEN 0 ELSE 1 END, created_at ASC, rowid ASC"
        ))?;
        let rows = stmt.query_map(
            params![project_path, bot, direct_id, direct_prefix],
            map_workspace_thread,
        )?;
        let threads = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(threads)
    }

    pub fn rename_workspace_thread(&self, thread_id: &str, new_title: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let now = Utc::now().timestamp();
        let rows = conn.execute(
            "UPDATE threads SET title = ?1, updated_at = ?2 WHERE id = ?3",
            params![new_title.trim(), now, thread_id],
        )?;
        Ok(rows > 0)
    }

    /// Ensure `direct:@bot` exists and is attached to `project_path` when empty.
    pub fn ensure_direct_bot_thread(
        &self,
        project_path: &str,
        bot_handle: &str,
    ) -> Result<WorkspaceThread> {
        let bot = normalize_bot_handle(bot_handle);
        let id = format!("direct:{bot}");
        let now = Utc::now().timestamp();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO threads (id, kind, project_path, default_bot_handle, owner_bot_id, title,
                    created_at, updated_at, thread_kind)
                 VALUES (?1, 'direct', ?2, ?3, ?3, 'main', ?4, ?4, 'main')
                 ON CONFLICT(id) DO UPDATE SET
                    project_path = CASE
                        WHEN threads.project_path = '' THEN excluded.project_path
                        ELSE threads.project_path
                    END,
                    owner_bot_id = CASE
                        WHEN threads.owner_bot_id = '' THEN excluded.owner_bot_id
                        ELSE threads.owner_bot_id
                    END,
                    default_bot_handle = CASE
                        WHEN threads.default_bot_handle = '' THEN excluded.default_bot_handle
                        ELSE threads.default_bot_handle
                    END,
                    updated_at = excluded.updated_at",
                params![id, project_path, bot, now],
            )?;
            Ok(())
        })?;
        self.get_workspace_thread(&id)?
            .ok_or_else(|| anyhow::anyhow!("direct thread missing after ensure"))
    }

    pub fn ensure_default_workspace_thread(
        &self,
        project_path: &str,
        default_bot_handle: &str,
    ) -> Result<WorkspaceThread> {
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let owner = normalize_bot_handle(default_bot_handle);
        let existing = {
            let mut stmt = tx.prepare(&format!(
                "{WORKSPACE_THREAD_SELECT}
                 WHERE project_path = ?1
                   AND (owner_bot_id = ?2 OR (owner_bot_id = '' AND default_bot_handle = ?2))
                 ORDER BY created_at ASC, rowid ASC LIMIT 1"
            ))?;
            let mut rows = stmt.query(params![project_path, owner])?;
            if let Some(row) = rows.next()? {
                Some(map_workspace_thread(row)?)
            } else {
                None
            }
        };
        if let Some(first) = existing {
            tx.commit()?;
            return Ok(first);
        }
        let now = Utc::now().timestamp();
        let id = format!("thread:{}", Uuid::now_v7());
        tx.execute(
            "INSERT INTO threads (id, kind, project_path, default_bot_handle, owner_bot_id, title, created_at, updated_at, thread_kind)
             VALUES (?1, 'direct', ?2, ?3, ?3, 'default', ?4, ?4, 'main')",
            params![id, project_path, owner, now],
        )?;
        tx.commit()?;
        Ok(WorkspaceThread {
            id,
            project_path: project_path.to_string(),
            default_bot_handle: owner.clone(),
            title: "default".into(),
            created_at: now,
            updated_at: now,
            owner_bot_id: owner,
            ..WorkspaceThread::default()
        })
    }

    pub fn save_thread_artifact(&self, artifact: &ThreadArtifact) -> Result<()> {
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction()?;
        let now = Utc::now().timestamp();
        let owner = owner_bot_id_from_thread_id(&artifact.thread_id).unwrap_or_default();
        tx.execute(
            "INSERT OR IGNORE INTO threads (id, kind, updated_at, owner_bot_id) VALUES (?1, 'direct', ?2, ?3)",
            params![artifact.thread_id, now, owner],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO thread_artifacts
             (id, thread_id, path, kind, prompt, style_type, provider, parent_artifact_id, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                artifact.id,
                artifact.thread_id,
                artifact.path,
                artifact.kind,
                artifact.prompt,
                artifact.style_type,
                artifact.provider,
                artifact.parent_artifact_id,
                artifact.created_at,
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_latest_thread_artifacts(
        &self,
        thread_id: &str,
        limit: usize,
    ) -> Result<Vec<ThreadArtifact>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare(
            "SELECT id, thread_id, path, kind, prompt, style_type, provider, parent_artifact_id, created_at
             FROM thread_artifacts
             WHERE thread_id = ?1
             ORDER BY created_at DESC, rowid DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![thread_id, limit as i64], |row| {
            Ok(ThreadArtifact {
                id: row.get(0)?,
                thread_id: row.get(1)?,
                path: row.get(2)?,
                kind: row.get(3)?,
                prompt: row.get(4)?,
                style_type: row.get(5)?,
                provider: row.get(6)?,
                parent_artifact_id: row.get(7)?,
                created_at: row.get(8)?,
            })
        })?;
        let artifacts = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(artifacts)
    }

    pub fn decide_approval(&self, approval_id: &str, status: ApprovalStatus) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let status_str = match status {
            ApprovalStatus::Pending => "Pending",
            ApprovalStatus::Approved => "Approved",
            ApprovalStatus::Rejected => "Rejected",
        };
        let now = Utc::now().timestamp();
        conn.execute(
            "UPDATE approvals SET status = ?1, decided_by = 'user', decided_at = ?2 WHERE id = ?3",
            params![status_str, now, approval_id],
        )?;
        Ok(())
    }

    pub fn upsert_approval(&self, item: &ApprovalItem) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let status_str = match item.status {
            ApprovalStatus::Pending => "Pending",
            ApprovalStatus::Approved => "Approved",
            ApprovalStatus::Rejected => "Rejected",
        };
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO approvals (id, bot_handle, kind, title, summary, target_ref, diff_text, warden_policy, status, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET status = excluded.status",
            params![
                item.id,
                item.bot_handle,
                item.kind,
                item.title,
                item.summary,
                item.command_or_path,
                item.diff_lines.join("\n"),
                item.warden_policy.join("\n"),
                status_str,
                now
            ],
        )?;
        Ok(())
    }

    pub fn list_approvals(&self) -> Result<Vec<ApprovalItem>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare(
            "SELECT id, bot_handle, kind, title, summary, target_ref, diff_text, warden_policy, status
             FROM approvals ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let status_s: String = row.get(8)?;
            let status = match status_s.as_str() {
                "Approved" => ApprovalStatus::Approved,
                "Rejected" => ApprovalStatus::Rejected,
                _ => ApprovalStatus::Pending,
            };
            let diff_s: String = row.get(6)?;
            let pol_s: String = row.get(7)?;
            Ok(ApprovalItem {
                id: row.get(0)?,
                bot_handle: row.get(1)?,
                kind: row.get(2)?,
                title: row.get(3)?,
                summary: row.get(4)?,
                command_or_path: row.get(5)?,
                diff_lines: diff_s.lines().map(|s| s.to_string()).collect(),
                warden_policy: pol_s.lines().map(|s| s.to_string()).collect(),
                status,
            })
        })?;
        let approvals = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(approvals)
    }

    pub fn upsert_scheduled_job(&self, job: &ScheduledJob) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO scheduled_jobs (id, name, bot_handle, on_calendar, prompt, persistent, enabled, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                bot_handle = excluded.bot_handle,
                on_calendar = excluded.on_calendar,
                prompt = excluded.prompt,
                persistent = excluded.persistent,
                enabled = excluded.enabled,
                updated_at = excluded.updated_at",
            params![
                job.id,
                job.name,
                job.bot_handle,
                job.on_calendar,
                job.prompt,
                if job.persistent { 1 } else { 0 },
                if job.enabled { 1 } else { 0 },
                now
            ],
        )?;
        Ok(())
    }

    pub fn list_scheduled_jobs(&self) -> Result<Vec<ScheduledJob>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare(
            "SELECT id, name, bot_handle, on_calendar, prompt, persistent, enabled FROM scheduled_jobs ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ScheduledJob {
                id: row.get(0)?,
                name: row.get(1)?,
                bot_handle: row.get(2)?,
                on_calendar: row.get(3)?,
                prompt: row.get(4)?,
                persistent: row.get::<_, i64>(5)? != 0,
                enabled: row.get::<_, i64>(6)? != 0,
            })
        })?;
        let jobs = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(jobs)
    }

    pub fn upsert_mcp_server(
        &self,
        id: &str,
        name: &str,
        transport: &str,
        command_or_url: &str,
        secret_ref: Option<&str>,
        enabled: bool,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO mcp_servers (id, name, transport, command_or_url, secret_ref, idle_reap_secs, enabled)
             VALUES (?1, ?2, ?3, ?4, ?5, 300, ?6)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               transport = excluded.transport,
               command_or_url = excluded.command_or_url,
               secret_ref = excluded.secret_ref,
               enabled = excluded.enabled",
            params![
                id,
                name,
                transport,
                command_or_url,
                secret_ref,
                if enabled { 1 } else { 0 }
            ],
        )?;
        Ok(())
    }

    pub fn list_enabled_mcp_ids(&self) -> Result<Vec<String>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt =
            conn.prepare("SELECT id FROM mcp_servers WHERE enabled = 1 ORDER BY id ASC")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let ids = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(ids)
    }

    pub(crate) fn with_conn<T>(&self, f: impl FnOnce(&mut Connection) -> Result<T>) -> Result<T> {
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut conn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bot_provider_model_effort_roundtrip_and_kv_settings() {
        let store = QuelStore::open_in_memory().unwrap();
        let bot = Bot {
            name: "Growth".into(),
            handle: "@marketing".into(),
            role: BotRole::GrowthBot,
            pool: PoolState::Hot,
            runtime: "gemini".into(),
            provider: "gemini".into(),
            model: "gemini-2.5-pro".into(),
            effort: "max".into(),
            worktree: "/tmp/proj".into(),
            rss_mib: 0.0,
            status_text: "Ready".into(),
            instructions: "Own positioning".into(),
            powers: BotRole::GrowthBot.default_powers(),
            avatar: "🚀".into(),
        };
        store.save_bot(&bot, "yaml").unwrap();
        store.set_setting("last_active_bot", "@marketing").unwrap();

        let loaded = store.list_bots().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].provider, "gemini");
        assert_eq!(loaded[0].model, "gemini-2.5-pro");
        assert_eq!(loaded[0].effort, "max");
        assert_eq!(loaded[0].avatar, "🚀");
        assert_eq!(BotRole::CodingBuilder.default_avatar(), "⚡");
        assert_eq!(BotRole::GrowthBot.default_avatar(), "🎨");
        assert_eq!(BotRole::ResearchRea.default_avatar(), "🔬");
        assert_eq!(BotRole::Reviewer.default_avatar(), "🛡");
        assert_eq!(BotRole::Custom.default_avatar(), "🤖");
        assert_eq!(BotRole::Custom.default_avatar_for_bot("@lead-coord"), "◈");
        assert_eq!(
            store.get_setting("last_active_bot").unwrap().as_deref(),
            Some("@marketing")
        );
    }

    #[test]
    fn delete_bot_removes_its_threads_and_leaves_other_bots() {
        let store = QuelStore::open_in_memory().unwrap();
        let mut gone = Bot {
            name: "Builder".into(),
            handle: "@builder-2".into(),
            role: BotRole::CodingBuilder,
            pool: PoolState::Hot,
            runtime: "claude".into(),
            provider: "claude".into(),
            model: "claude-sonnet".into(),
            effort: "high".into(),
            worktree: "/tmp/proj".into(),
            rss_mib: 0.0,
            status_text: "Ready".into(),
            instructions: String::new(),
            powers: BotRole::CodingBuilder.default_powers(),
            avatar: "⚡".into(),
        };
        store.save_bot(&gone, "").unwrap();
        gone.handle = "@keep".into();
        gone.name = "Keep".into();
        store.save_bot(&gone, "").unwrap();
        let main = store
            .ensure_direct_bot_thread("/tmp/p", "@builder-2")
            .unwrap();
        let extra = store
            .create_workspace_thread("/tmp/p", "@builder-2", Some("image"))
            .unwrap();
        let msg = ChatMessage {
            sender: "Builder".into(),
            handle: "@builder-2".into(),
            timestamp: "now".into(),
            body: "hello".into(),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: true,
        };
        store
            .append_message(&extra.id, "direct", &msg, None)
            .unwrap();
        let kept = store
            .create_workspace_thread("/tmp/p", "@keep", Some("stay"))
            .unwrap();

        assert!(store.delete_bot("builder-2").unwrap());
        assert!(
            store
                .list_bots()
                .unwrap()
                .iter()
                .all(|b| b.handle != "@builder-2")
        );
        assert!(store.get_workspace_thread(&main.id).unwrap().is_none());
        assert!(store.get_workspace_thread(&extra.id).unwrap().is_none());
        assert!(store.list_messages(&extra.id, 10).unwrap().is_empty());
        assert!(store.get_workspace_thread(&kept.id).unwrap().is_some());

        let ghost = store
            .create_workspace_thread("/tmp/p", "@ghost", Some("old"))
            .unwrap();
        assert!(store.delete_orphan_bot_threads().unwrap() >= 1);
        assert!(store.get_workspace_thread(&ghost.id).unwrap().is_none());
        assert!(store.get_workspace_thread(&kept.id).unwrap().is_some());
    }

    #[test]
    fn chat_message_thinking_and_tool_calls_persist_in_sqlite() {
        let store = QuelStore::open_in_memory().unwrap();
        let msg = ChatMessage {
            sender: "Builder".into(),
            handle: "@builder".into(),
            timestamp: "10:00".into(),
            body: "Done auditing".into(),
            thinking: Some("Checked Cargo.toml and main.rs".into()),
            thinking_expanded: false,
            tool_calls: vec![
                ToolCallRecord {
                    name: "read_file".into(),
                    summary: "Cargo.toml".into(),
                    ok: Some(true),
                    duration_ms: Some(15),
                },
                ToolCallRecord {
                    name: "repospine".into(),
                    summary: "App".into(),
                    ok: Some(true),
                    duration_ms: Some(28),
                },
            ],
            duration_ms: Some(1820),
            ask_card: None,
            is_user: false,
        };
        store
            .append_message("direct:@builder", "direct", &msg, None)
            .unwrap();
        let loaded = store.list_messages("direct:@builder", 10).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(
            loaded[0].thinking.as_deref(),
            Some("Checked Cargo.toml and main.rs")
        );
        assert_eq!(loaded[0].tool_calls.len(), 2);
        assert_eq!(loaded[0].tool_calls[0].name, "read_file");
        assert_eq!(loaded[0].tool_calls[1].duration_ms, Some(28));
        assert_eq!(loaded[0].duration_ms, Some(1820));
    }

    #[test]
    fn workspace_threads_crud_and_backward_compat() {
        let store = QuelStore::open_in_memory().unwrap();
        // Legacy message stored without workspace thread metadata remains readable
        let legacy_msg = ChatMessage {
            sender: "You".into(),
            handle: "@you".into(),
            timestamp: "now".into(),
            body: "legacy hello".into(),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: true,
        };
        store
            .append_message("direct:@builder", "direct", &legacy_msg, None)
            .unwrap();
        assert_eq!(store.list_messages("direct:@builder", 10).unwrap().len(), 1);

        let t1 = store
            .ensure_default_workspace_thread("/tmp/proj", "@builder")
            .unwrap();
        assert_eq!(t1.title, "default");

        let t2 = store
            .create_workspace_thread("/tmp/proj", "@builder", Some("Fix bwrap"))
            .unwrap();
        assert_eq!(t2.title, "Fix bwrap");

        assert!(
            store
                .rename_workspace_thread(&t2.id, "Fix bwrap mounts")
                .unwrap()
        );
        let listed = store.list_workspace_threads("/tmp/proj").unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, t1.id);
        assert_eq!(listed[1].title, "Fix bwrap mounts");
    }

    #[test]
    fn bot_a_threads_never_return_for_bot_b_queries() {
        let store = QuelStore::open_in_memory().unwrap();
        let a_default = store
            .ensure_default_workspace_thread("/tmp/iso", "@botA")
            .unwrap();
        let a_named = store
            .create_workspace_thread("/tmp/iso", "@botA", Some("A sprint"))
            .unwrap();
        let b_default = store
            .ensure_default_workspace_thread("/tmp/iso", "@botB")
            .unwrap();
        let b_named = store
            .create_workspace_thread("/tmp/iso", "@botB", Some("B sprint"))
            .unwrap();
        assert_ne!(a_default.id, b_default.id);

        let a_msg = ChatMessage {
            sender: "You".into(),
            handle: "@you".into(),
            timestamp: "now".into(),
            body: "hello A".into(),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: true,
        };
        store
            .append_message("direct:@botA", "direct", &a_msg, None)
            .unwrap();
        store
            .append_message("direct:@botA:branch", "direct", &a_msg, None)
            .unwrap();
        store
            .append_message("direct:@botB", "direct", &a_msg, None)
            .unwrap();
        store
            .append_message("direct:@botAextra", "direct", &a_msg, None)
            .unwrap();

        let for_a = store
            .list_workspace_threads_for_bot("/tmp/iso", "@botA")
            .unwrap();
        let for_b = store
            .list_workspace_threads_for_bot("/tmp/iso", "@botB")
            .unwrap();
        let ids_a: Vec<&str> = for_a.iter().map(|t| t.id.as_str()).collect();
        let ids_b: Vec<&str> = for_b.iter().map(|t| t.id.as_str()).collect();

        assert!(ids_a.contains(&a_default.id.as_str()));
        assert!(ids_a.contains(&a_named.id.as_str()));
        assert!(ids_a.contains(&"direct:@botA"));
        assert!(ids_a.contains(&"direct:@botA:branch"));
        assert!(!ids_a.contains(&b_default.id.as_str()));
        assert!(!ids_a.contains(&b_named.id.as_str()));
        assert!(!ids_a.contains(&"direct:@botB"));
        assert!(
            !ids_a.contains(&"direct:@botAextra"),
            "direct:@botA must not match direct:@botAextra"
        );
        assert!(for_a.iter().all(|t| thread_belongs_to_bot(
            &t.id,
            &t.default_bot_handle,
            &t.default_bot_handle,
            "@botA"
        )));

        assert!(ids_b.contains(&b_default.id.as_str()));
        assert!(ids_b.contains(&b_named.id.as_str()));
        assert!(ids_b.contains(&"direct:@botB"));
        assert!(!ids_b.contains(&a_default.id.as_str()));
        assert!(!ids_b.contains(&a_named.id.as_str()));
        assert!(!ids_b.contains(&"direct:@botA"));
        assert!(!ids_b.contains(&"direct:@botA:branch"));
        assert!(for_b.iter().all(|t| thread_belongs_to_bot(
            &t.id,
            &t.default_bot_handle,
            &t.default_bot_handle,
            "@botB"
        )));
        assert_eq!(store.list_workspace_threads("/tmp/iso").unwrap().len(), 4);
    }

    #[test]
    fn thread_artifacts_persist_and_link_parent() {
        let store = QuelStore::open_in_memory().unwrap();
        let parent = ThreadArtifact {
            id: "art-1".into(),
            thread_id: "direct:@builder".into(),
            path: "/tmp/hero.png".into(),
            kind: "generated_image".into(),
            prompt: "Dark slate hero card".into(),
            style_type: "x_launch_card".into(),
            provider: "Gemini".into(),
            parent_artifact_id: None,
            created_at: 100,
        };
        store.save_thread_artifact(&parent).unwrap();

        let child = ThreadArtifact {
            id: "art-2".into(),
            thread_id: "direct:@builder".into(),
            path: "/tmp/hero-bright.png".into(),
            kind: "edited_image".into(),
            prompt: "add brightness".into(),
            style_type: "x_launch_card".into(),
            provider: "local-pixel-edit".into(),
            parent_artifact_id: Some("art-1".into()),
            created_at: 101,
        };
        store.save_thread_artifact(&child).unwrap();

        let latest = store
            .list_latest_thread_artifacts("direct:@builder", 3)
            .unwrap();
        assert_eq!(latest.len(), 2);
        assert_eq!(latest[0].id, "art-2");
        assert_eq!(latest[0].parent_artifact_id.as_deref(), Some("art-1"));
        assert_eq!(latest[1].id, "art-1");
    }

    #[test]
    fn sqlite_migrations_versioned_permissions_fk_cascade_and_index() {
        let tmp_dir = std::env::temp_dir().join(format!("quel-db-p1-{}", Uuid::new_v4()));
        let db_path = tmp_dir.join("quel.db");
        let store = QuelStore::open(&db_path).unwrap();

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&db_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "quel.db must be chmod 0600");
        }

        let version: i64 = store
            .with_conn(|c| {
                Ok(
                    c.query_row("SELECT MAX(version) FROM schema_migrations", [], |r| {
                        r.get(0)
                    })?,
                )
            })
            .unwrap();
        assert_eq!(version, 11);

        // Index on threads(project_path) and O7 covering/partial message indexes exist
        let has_idx: bool = store
            .with_conn(|c| {
                let cnt: i64 = c.query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name IN ('idx_threads_project_path','idx_messages_pinned','idx_messages_thread_hidden_seq')",
                    [],
                    |r| r.get(0),
                )?;
                Ok(cnt == 3)
            })
            .unwrap();
        assert!(has_idx);

        // Saving an artifact + deleting its parent thread cascades cleanly
        let th = store
            .ensure_default_workspace_thread("/tmp/proj-cascade", "@bot")
            .unwrap();
        let th_again = store
            .ensure_default_workspace_thread("/tmp/proj-cascade", "@bot")
            .unwrap();
        assert_eq!(th.id, th_again.id);

        store
            .save_thread_artifact(&ThreadArtifact {
                id: "art-cascade".into(),
                thread_id: th.id.clone(),
                path: "/tmp/a.png".into(),
                kind: "generated_image".into(),
                prompt: "p".into(),
                style_type: "auto".into(),
                provider: "Gemini".into(),
                parent_artifact_id: None,
                created_at: 1,
            })
            .unwrap();
        assert_eq!(
            store.list_latest_thread_artifacts(&th.id, 5).unwrap().len(),
            1
        );

        store
            .with_conn(|c| {
                c.execute("DELETE FROM threads WHERE id = ?1", params![th.id])?;
                Ok(())
            })
            .unwrap();
        assert!(
            store
                .list_latest_thread_artifacts(&th.id, 5)
                .unwrap()
                .is_empty(),
            "deleting thread must cascade-delete thread_artifacts"
        );

        // Re-opening DB skips migrations cleanly
        drop(store);
        let reopened = QuelStore::open(&db_path).unwrap();
        let v2: i64 = reopened
            .with_conn(|c| {
                Ok(
                    c.query_row("SELECT MAX(version) FROM schema_migrations", [], |r| {
                        r.get(0)
                    })?,
                )
            })
            .unwrap();
        assert_eq!(v2, 11);
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn usage_ledger_budget_policy_and_checkpoints_roundtrip() {
        let store = QuelStore::open_in_memory().unwrap();
        store
            .record_usage(&UsageLedgerEntry {
                id: "u1".into(),
                thread_id: "direct:@builder".into(),
                bot_handle: "@builder".into(),
                provider: "anthropic".into(),
                model: "claude-sonnet-4-6".into(),
                input_tokens: 1000,
                output_tokens: 500,
                cache_read_tokens: 4000,
                cache_write_tokens: 0,
                cost_usd: 0.012,
                created_at: Utc::now().timestamp(),
            })
            .unwrap();
        let (toks, usd) = store.thread_usage_totals("direct:@builder").unwrap();
        assert_eq!(toks, 5500);
        assert!((usd - 0.012).abs() < 1e-6);
        assert!(store.daily_spend_usd().unwrap() >= 0.012);

        let pol = BudgetPolicyRecord {
            scope_key: "global".into(),
            max_tokens_per_turn: 120_000,
            max_tokens_per_session: 900_000,
            max_usd_per_day: 15.0,
            auto_compact_pct: 60,
            updated_at: 0,
        };
        store.upsert_budget_policy(&pol).unwrap();
        let loaded = store.get_budget_policy("global").unwrap().unwrap();
        assert_eq!(loaded.max_tokens_per_turn, 120_000);

        let cp = MissionCheckpoint {
            id: "cp-1".into(),
            thread_id: "direct:@builder".into(),
            bot_handle: "@builder".into(),
            reason: "paused_429".into(),
            handover_note: "paused mid-edit".into(),
            resume_after_unix: 999999,
            status: "paused_429".into(),
            created_at: 100,
        };
        store.save_mission_checkpoint(&cp).unwrap();
        assert_eq!(store.list_pending_checkpoints().unwrap().len(), 1);
        store.mark_checkpoint_resumed("cp-1").unwrap();
        assert!(store.list_pending_checkpoints().unwrap().is_empty());
    }

    #[test]
    fn mcp_tool_catalog_and_remote_boxes_roundtrip() {
        let store = QuelStore::open_in_memory().unwrap();
        store
            .upsert_mcp_tool_catalog(&[CachedMcpTool {
                server_id: "github".into(),
                tool_name: "github.list_prs".into(),
                summary: "List open PRs".into(),
                input_schema_json: r#"{"type":"object","properties":{"repo":{"type":"string"}}}"#
                    .into(),
                updated_at: 100,
            }])
            .unwrap();
        let loaded = store.load_mcp_tool_catalog(Some("github")).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].tool_name, "github.list_prs");
        store.delete_mcp_tool_catalog("github").unwrap();
        assert!(
            store
                .load_mcp_tool_catalog(Some("github"))
                .unwrap()
                .is_empty()
        );

        let box_rec = RemoteBoxRecord {
            id: "oracle-arm".into(),
            name: "Oracle Free ARM".into(),
            provider_id: "oracle-oci".into(),
            kind: "vps".into(),
            ssh_target: "ubuntu@100.64.0.10".into(),
            tailscale_ip: "100.64.0.10".into(),
            ssh_key_path: "~/.config/quel/keys/quel_ed25519".into(),
            ollama_url: String::new(),
            warden_ready: true,
            last_checked_at: 200,
        };
        store.upsert_remote_box(&box_rec).unwrap();
        let boxes = store.list_remote_boxes().unwrap();
        assert_eq!(boxes.len(), 1);
        assert_eq!(boxes[0], box_rec);
        store.delete_remote_box("oracle-arm").unwrap();
        assert!(store.list_remote_boxes().unwrap().is_empty());
    }

    #[test]
    fn cli_session_ids_persist_and_clear_per_thread_bot_pair() {
        let store = QuelStore::open_in_memory().unwrap();
        store
            .save_cli_session_id("direct:@builder", "@builder", "ses_123")
            .unwrap();
        store
            .save_cli_session_id("thread:abc", "@builder", "ses_456")
            .unwrap();
        let loaded = store.list_cli_session_ids().unwrap();
        assert_eq!(
            loaded
                .get(&("direct:@builder".to_string(), "@builder".to_string()))
                .map(String::as_str),
            Some("ses_123")
        );
        assert_eq!(
            loaded
                .get(&("thread:abc".to_string(), "@builder".to_string()))
                .map(String::as_str),
            Some("ses_456")
        );
        store
            .save_cli_session_id("direct:@builder", "@builder", "ses_789")
            .unwrap();
        assert_eq!(
            store
                .list_cli_session_ids()
                .unwrap()
                .get(&("direct:@builder".to_string(), "@builder".to_string()))
                .map(String::as_str),
            Some("ses_789")
        );
        store
            .clear_cli_session_id("direct:@builder", "@builder")
            .unwrap();
        assert!(
            !store
                .list_cli_session_ids()
                .unwrap()
                .contains_key(&("direct:@builder".to_string(), "@builder".to_string()))
        );
    }
}
