pub mod migrator;

use crate::models::{ApprovalItem, ApprovalStatus, Bot, BotPowers, BotRole, ChatMessage, PoolState};
use crate::traits::ScheduledJob;
use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

const INIT_SQL: &str = include_str!("../../migrations/0001_init.sql");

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
        let conn = Connection::open(&db_path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 3000;",
        )?;
        conn.execute_batch(INIT_SQL)?;
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (1, ?1)",
            params![now],
        )?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            db_path,
        })
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        conn.execute_batch(INIT_SQL)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            db_path: PathBuf::from(":memory:"),
        })
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    pub fn save_bot(&self, bot: &Bot, warden_yaml: &str) -> Result<String> {
        let conn = self.conn.lock().expect("sqlite lock");
        let now = Utc::now().timestamp();
        let id = Uuid::now_v7().to_string();
        let role_str = serde_json::to_string(&bot.role)?;
        let pool_str = serde_json::to_string(&bot.pool)?;
        let powers_json = serde_json::to_string(&bot.powers)?;
        let persisted_id: String = conn.query_row(
            "INSERT INTO bots (id, name, handle, role, pool_state, runtime, worktree_path, instructions, powers_json, warden_yaml, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)
             ON CONFLICT(handle) DO UPDATE SET
                name = excluded.name,
                role = excluded.role,
                pool_state = excluded.pool_state,
                runtime = excluded.runtime,
                worktree_path = excluded.worktree_path,
                instructions = excluded.instructions,
                powers_json = excluded.powers_json,
                warden_yaml = excluded.warden_yaml,
                updated_at = excluded.updated_at
             RETURNING id",
            params![
                id,
                bot.name,
                bot.handle,
                role_str,
                pool_str,
                bot.runtime,
                bot.worktree,
                bot.instructions,
                powers_json,
                warden_yaml,
                now
            ],
            |row| row.get(0),
        )?;
        Ok(persisted_id)
    }

    pub fn list_bots(&self) -> Result<Vec<Bot>> {
        let conn = self.conn.lock().expect("sqlite lock");
        let mut stmt = conn.prepare(
            "SELECT name, handle, role, pool_state, runtime, worktree_path, instructions, powers_json
             FROM bots ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let role_s: String = row.get(2)?;
            let pool_s: String = row.get(3)?;
            let powers_s: String = row.get(7)?;
            let role: BotRole = serde_json::from_str(&role_s).unwrap_or(BotRole::Custom);
            let pool: PoolState = serde_json::from_str(&pool_s).unwrap_or(PoolState::Cold);
            let powers: BotPowers = serde_json::from_str(&powers_s).unwrap_or_default();
            Ok(Bot {
                name: row.get(0)?,
                handle: row.get(1)?,
                role,
                pool,
                runtime: row.get(4)?,
                worktree: row.get(5)?,
                rss_mib: if pool == PoolState::Tier1 { 4.0 } else { 0.0 },
                status_text: "Loaded from quel.db".into(),
                instructions: row.get(6)?,
                powers,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn delete_bot(&self, handle: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite lock");
        let normalized = if handle.starts_with('@') {
            handle.to_string()
        } else {
            format!("@{handle}")
        };
        let rows = conn.execute("DELETE FROM bots WHERE handle = ?1", params![&normalized])?;
        let dm_thread = format!("dm:{normalized}");
        let _ = conn.execute("DELETE FROM threads WHERE id = ?1", params![dm_thread]);
        Ok(rows > 0)
    }

    pub fn append_message(
        &self,
        thread_id: &str,
        kind: &str,
        msg: &ChatMessage,
        submission_key: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite lock");
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO threads (id, kind, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET updated_at = excluded.updated_at",
            params![thread_id, kind, now],
        )?;
        let id = Uuid::now_v7().to_string();
        conn.execute(
            "INSERT OR IGNORE INTO messages (id, thread_id, sender_name, sender_handle, is_user, body, thinking_text, submission_key, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id,
                thread_id,
                msg.sender,
                msg.handle,
                if msg.is_user { 1 } else { 0 },
                msg.body,
                msg.thinking,
                submission_key,
                now
            ],
        )?;
        Ok(())
    }

    pub fn list_messages(&self, thread_id: &str, limit: usize) -> Result<Vec<ChatMessage>> {
        let conn = self.conn.lock().expect("sqlite lock");
        let mut stmt = conn.prepare(
            "SELECT sender_name, sender_handle, is_user, body, thinking_text, created_at
             FROM messages WHERE thread_id = ?1 ORDER BY created_at DESC, rowid DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![thread_id, limit as i64], |row| {
            let ts: i64 = row.get(5)?;
            let time_str = chrono::DateTime::from_timestamp(ts, 0)
                .map(|dt| dt.format("%H:%M").to_string())
                .unwrap_or_else(|| "now".into());
            Ok(ChatMessage {
                sender: row.get(0)?,
                handle: row.get(1)?,
                timestamp: time_str,
                body: row.get(3)?,
                thinking: row.get(4)?,
                thinking_expanded: false,
                ask_card: None,
                is_user: row.get::<_, i64>(2)? != 0,
            })
        })?;
        let mut msgs: Vec<ChatMessage> = rows.filter_map(|r| r.ok()).collect();
        msgs.reverse();
        Ok(msgs)
    }

    pub fn decide_approval(&self, approval_id: &str, status: ApprovalStatus) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite lock");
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
        let conn = self.conn.lock().expect("sqlite lock");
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
        let conn = self.conn.lock().expect("sqlite lock");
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
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn upsert_scheduled_job(&self, job: &ScheduledJob) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite lock");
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
        let conn = self.conn.lock().expect("sqlite lock");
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
        Ok(rows.filter_map(|r| r.ok()).collect())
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
        let conn = self.conn.lock().expect("sqlite lock");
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
        let conn = self.conn.lock().expect("sqlite lock");
        let mut stmt = conn.prepare("SELECT id FROM mcp_servers WHERE enabled = 1 ORDER BY id ASC")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub(crate) fn with_conn<T>(&self, f: impl FnOnce(&mut Connection) -> Result<T>) -> Result<T> {
        let mut conn = self.conn.lock().expect("sqlite lock");
        f(&mut conn)
    }
}
