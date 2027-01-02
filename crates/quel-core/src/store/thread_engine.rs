//! Phase 2A thread engine: fork, btw, pins, lossless compact, rewind, export.

use super::{
    QuelStore, WORKSPACE_THREAD_SELECT, map_workspace_thread, normalize_bot_handle,
    thread_belongs_to_bot,
};
use crate::context::prompt_compiler::{
    ThreadPreludeInput, compile_thread_prelude, summarize_messages_deterministic,
};
use crate::models::{ChatMessage, ToolCallRecord, WorkspaceThread};
use anyhow::{Result, anyhow, bail};
use chrono::Utc;
use rusqlite::{Connection, params};
use uuid::Uuid;

const DEFAULT_COMPACT_KEEP: usize = 8;
const SUMMARY_MAX_LINES: usize = 12;
const PRELUDE_PIN_CHARS: usize = 400;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadExport {
    pub thread_id: String,
    pub markdown: String,
}

#[derive(Debug, Clone)]
struct StoredRow {
    id: String,
    seq: i64,
    pinned: bool,
    compacted: bool,
    hidden: bool,
    message: ChatMessage,
}

impl QuelStore {
    pub fn get_workspace_thread(&self, thread_id: &str) -> Result<Option<WorkspaceThread>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(&format!("{WORKSPACE_THREAD_SELECT} WHERE id = ?1"))?;
            let mut rows = stmt.query(params![thread_id])?;
            if let Some(row) = rows.next()? {
                Ok(Some(map_workspace_thread(row)?))
            } else {
                Ok(None)
            }
        })
    }

    pub fn set_thread_mission_task_id(
        &self,
        thread_id: &str,
        mission_task_id: &str,
    ) -> Result<bool> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let now = Utc::now().timestamp();
        let rows = conn.execute(
            "UPDATE threads SET mission_task_id = ?1, updated_at = ?2 WHERE id = ?3",
            params![mission_task_id.trim(), now, thread_id],
        )?;
        Ok(rows > 0)
    }

    /// Copy visible history into a new thread owned by the same bot.
    pub fn fork_workspace_thread(
        &self,
        source_id: &str,
        bot_handle: &str,
        title: Option<&str>,
    ) -> Result<WorkspaceThread> {
        self.fork_workspace_thread_in_project(source_id, bot_handle, title, None)
    }

    pub fn fork_workspace_thread_in_project(
        &self,
        source_id: &str,
        bot_handle: &str,
        title: Option<&str>,
        project_path_override: Option<&str>,
    ) -> Result<WorkspaceThread> {
        self.spawn_child_thread(
            source_id,
            bot_handle,
            title,
            "fork",
            CopyMode::All,
            project_path_override,
        )
    }

    /// Fork a thread for a worker/mission track, inheriting ONLY pinned messages (never unrelated chat).
    pub fn fork_workspace_thread_pins_only_in_project(
        &self,
        source_id: &str,
        bot_handle: &str,
        title: Option<&str>,
        project_path_override: Option<&str>,
    ) -> Result<WorkspaceThread> {
        self.spawn_child_thread(
            source_id,
            bot_handle,
            title,
            "fork",
            CopyMode::PinsOnly,
            project_path_override,
        )
    }

    /// Side thread that keeps parent context in the prelude and starts with an empty buffer.
    pub fn create_btw_thread(
        &self,
        source_id: &str,
        bot_handle: &str,
        title: Option<&str>,
    ) -> Result<WorkspaceThread> {
        self.create_btw_thread_in_project(source_id, bot_handle, title, None)
    }

    pub fn create_btw_thread_in_project(
        &self,
        source_id: &str,
        bot_handle: &str,
        title: Option<&str>,
        project_path_override: Option<&str>,
    ) -> Result<WorkspaceThread> {
        self.spawn_child_thread(
            source_id,
            bot_handle,
            title,
            "btw",
            CopyMode::None,
            project_path_override,
        )
    }

    fn spawn_child_thread(
        &self,
        source_id: &str,
        bot_handle: &str,
        title: Option<&str>,
        thread_kind: &str,
        copy_mode: CopyMode,
        project_path_override: Option<&str>,
    ) -> Result<WorkspaceThread> {
        let source = self
            .get_workspace_thread(source_id)?
            .ok_or_else(|| anyhow!("thread not found: {source_id}"))?;
        let bot = normalize_bot_handle(bot_handle);
        if !thread_belongs_to_bot(
            &source.id,
            &source.owner_bot_id,
            &source.default_bot_handle,
            &bot,
        ) {
            bail!("thread {source_id} does not belong to {bot}");
        }
        let owner = if source.owner_bot_id.trim().is_empty() {
            bot.clone()
        } else {
            normalize_bot_handle(&source.owner_bot_id)
        };
        let override_path = project_path_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let project_path = if let Some(path) = override_path {
            path
        } else if !source.project_path.trim().is_empty() {
            source.project_path.clone()
        } else {
            self.with_conn(|conn| {
                let found: Option<String> = conn
                    .query_row(
                        "SELECT project_path FROM threads
                         WHERE owner_bot_id = ?1 AND project_path != ''
                         ORDER BY updated_at DESC LIMIT 1",
                        params![owner],
                        |r| r.get(0),
                    )
                    .ok();
                Ok(found.unwrap_or_default())
            })?
        };
        if source.project_path.trim().is_empty() && !project_path.is_empty() {
            let _ = self.with_conn(|conn| {
                conn.execute(
                    "UPDATE threads SET project_path = ?1 WHERE id = ?2 AND project_path = ''",
                    params![project_path, source.id],
                )?;
                Ok(())
            });
        }
        let now = Utc::now().timestamp();
        let id = format!("thread:{}", Uuid::now_v7());
        let clean_title = title
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                if thread_kind == "btw" {
                    format!("btw · {}", source.title)
                } else {
                    format!("fork · {}", source.title)
                }
            });
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO threads (id, kind, project_path, default_bot_handle, owner_bot_id, title,
                created_at, updated_at, parent_thread_id, mission_task_id, compacted_summary,
                compacted_through_seq, rewind_seq, thread_kind)
             VALUES (?1, 'direct', ?2, ?3, ?3, ?4, ?5, ?5, ?6, ?7, ?8, ?9, 0, ?10)",
            params![
                id,
                project_path,
                owner,
                clean_title,
                now,
                source.id,
                source.mission_task_id,
                if copy_mode == CopyMode::All {
                    source.compacted_summary.clone()
                } else {
                    String::new()
                },
                if copy_mode == CopyMode::All {
                    source.compacted_through_seq
                } else {
                    0
                },
                thread_kind,
            ],
        )?;
        match copy_mode {
            CopyMode::All => copy_visible_messages(&tx, source_id, &id, false)?,
            CopyMode::PinsOnly => copy_visible_messages(&tx, source_id, &id, true)?,
            CopyMode::None => {}
        }
        tx.commit()?;
        drop(conn);
        self.get_workspace_thread(&id)?
            .ok_or_else(|| anyhow!("forked thread missing after insert"))
    }

    pub fn pin_thread_message(&self, thread_id: &str, seq: i64, pinned: bool) -> Result<bool> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let rows = conn.execute(
            "UPDATE messages SET pinned = ?1 WHERE thread_id = ?2 AND seq = ?3 AND hidden = 0",
            params![if pinned { 1 } else { 0 }, thread_id, seq],
        )?;
        Ok(rows > 0)
    }

    pub fn pin_visible_index(
        &self,
        thread_id: &str,
        index_1based: usize,
        pinned: bool,
    ) -> Result<i64> {
        let rows = self.load_message_rows(thread_id, false)?;
        let visible: Vec<&StoredRow> = rows.iter().filter(|r| !r.hidden).collect();
        let idx = if index_1based == 0 {
            visible.len()
        } else {
            index_1based
        };
        let row = visible
            .get(idx.saturating_sub(1))
            .ok_or_else(|| anyhow!("no message #{idx} in thread"))?;
        let seq = row.seq;
        if !self.pin_thread_message(thread_id, seq, pinned)? {
            bail!("failed to pin message #{idx}");
        }
        Ok(seq)
    }

    /// Pin a free-text constraint onto the thread (creates a pinned user message).
    pub fn pin_thread_text(&self, thread_id: &str, text: &str) -> Result<i64> {
        let clean = text.trim();
        if clean.is_empty() {
            bail!("pin text is empty");
        }
        let msg = ChatMessage {
            sender: "You".into(),
            handle: "@you".into(),
            timestamp: "now".into(),
            body: clean.to_string(),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: true,
        };
        self.append_message(thread_id, "direct", &msg, None)?;
        // O7: Query MAX(seq) directly instead of loading and deserializing the entire thread.
        let seq: i64 = {
            let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
            conn.query_row(
                "SELECT MAX(seq) FROM messages WHERE thread_id = ?1 AND hidden = 0",
                params![thread_id],
                |r| r.get::<_, Option<i64>>(0),
            )?
            .ok_or_else(|| anyhow!("pinned message missing after insert"))?
        };
        if !self.pin_thread_message(thread_id, seq, true)? {
            bail!("failed to pin constraint text");
        }
        Ok(seq)
    }

    pub fn list_pinned_messages(&self, thread_id: &str) -> Result<Vec<ChatMessage>> {
        Ok(self
            .load_message_rows(thread_id, false)?
            .into_iter()
            .filter(|r| r.pinned && !r.hidden)
            .map(|r| r.message)
            .collect())
    }

    /// Clear previously auto-pinned mission `Non-Goal: ...` entries on `thread_id`
    /// while preserving all user-authored pins.
    pub fn unpin_mission_non_goals(&self, thread_id: &str) -> Result<usize> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let rows = conn.execute(
            "UPDATE messages SET pinned = 0, hidden = 1
             WHERE thread_id = ?1 AND pinned = 1 AND body LIKE 'Non-Goal: %'",
            params![thread_id],
        )?;
        Ok(rows)
    }

    /// Transactionally delete a non-main thread plus its messages, pins, artifacts,
    /// and cached CLI session IDs. Refuses to delete root `direct:<bot>` threads.
    pub fn delete_workspace_thread(&self, thread_id: &str) -> Result<bool> {
        let trimmed = thread_id.trim();
        if let Some(rest) = trimmed.strip_prefix("direct:")
            && !rest.is_empty()
            && !rest.contains(':')
        {
            anyhow::bail!("Cannot delete #1 main — use /thread reset to clear it");
        }
        let deleted = {
            let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            tx.execute(
                "DELETE FROM messages WHERE thread_id = ?1",
                params![trimmed],
            )?;
            tx.execute(
                "DELETE FROM thread_artifacts WHERE thread_id = ?1",
                params![trimmed],
            )?;
            tx.execute(
                "DELETE FROM cli_session_ids WHERE thread_id = ?1",
                params![trimmed],
            )?;
            let rows = tx.execute("DELETE FROM threads WHERE id = ?1", params![trimmed])?;
            tx.commit()?;
            rows > 0
        };
        if deleted {
            let _ = self.clear_thread_approval_allowlist(trimmed);
        }
        Ok(deleted)
    }

    /// Mark older unpinned messages compacted. Bodies stay in SQLite.
    pub fn compact_thread_lossless(&self, thread_id: &str, keep_recent: usize) -> Result<String> {
        let keep = if keep_recent == 0 {
            DEFAULT_COMPACT_KEEP
        } else {
            keep_recent
        };
        let rows = self.load_message_rows(thread_id, false)?;
        let visible: Vec<&StoredRow> = rows.iter().filter(|r| !r.hidden).collect();
        if visible.len() <= keep {
            return Ok(self
                .get_workspace_thread(thread_id)?
                .map(|t| t.compacted_summary)
                .unwrap_or_default());
        }
        let cutoff_idx = visible.len() - keep;
        let to_compact: Vec<&StoredRow> = visible[..cutoff_idx]
            .iter()
            .copied()
            .filter(|r| !r.pinned)
            .collect();
        if to_compact.is_empty() {
            return Ok(String::new());
        }
        let summary_src: Vec<(String, String)> = to_compact
            .iter()
            .map(|r| {
                let role = if r.message.is_user {
                    "User".to_string()
                } else {
                    r.message.handle.clone()
                };
                (role, r.message.body.clone())
            })
            .collect();
        let summary = summarize_messages_deterministic(&summary_src, SUMMARY_MAX_LINES);
        let through = to_compact.last().map(|r| r.seq).unwrap_or(0);
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction()?;
        for row in &to_compact {
            tx.execute(
                "UPDATE messages SET compacted = 1 WHERE id = ?1",
                params![row.id],
            )?;
        }
        let now = Utc::now().timestamp();
        tx.execute(
            "UPDATE threads SET compacted_summary = ?1, compacted_through_seq = ?2, updated_at = ?3 WHERE id = ?4",
            params![summary, through, now, thread_id],
        )?;
        tx.commit()?;
        Ok(summary)
    }

    /// Hide messages after `keep_through_seq` without deleting bodies. `0` keeps only seq 0 (none).
    pub fn rewind_thread(&self, thread_id: &str, keep_through_seq: i64) -> Result<usize> {
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction()?;
        let hidden = tx.execute(
            "UPDATE messages SET hidden = 1 WHERE thread_id = ?1 AND seq > ?2 AND hidden = 0",
            params![thread_id, keep_through_seq],
        )?;
        let now = Utc::now().timestamp();
        tx.execute(
            "UPDATE threads SET rewind_seq = ?1, updated_at = ?2 WHERE id = ?3",
            params![keep_through_seq, now, thread_id],
        )?;
        tx.commit()?;
        Ok(hidden)
    }

    pub fn rewind_visible_index(&self, thread_id: &str, index_1based: usize) -> Result<usize> {
        let rows = self.load_message_rows(thread_id, false)?;
        let visible: Vec<&StoredRow> = rows.iter().filter(|r| !r.hidden).collect();
        if visible.is_empty() {
            return Ok(0);
        }
        let keep_seq = if index_1based == 0 {
            visible[visible.len().saturating_sub(2)].seq.max(0)
        } else {
            visible
                .get(index_1based.saturating_sub(1))
                .map(|r| r.seq)
                .ok_or_else(|| anyhow!("no message #{index_1based} in thread"))?
        };
        self.rewind_thread(thread_id, keep_seq)
    }

    /// Active model context: unhidden pins + uncompacted tail. Compacted bodies stay stored.
    pub fn list_active_context_messages(
        &self,
        thread_id: &str,
        limit: usize,
    ) -> Result<Vec<ChatMessage>> {
        let rows = self.load_message_rows(thread_id, false)?;
        let mut active: Vec<ChatMessage> = rows
            .into_iter()
            .filter(|r| !r.hidden && (r.pinned || !r.compacted))
            .map(|r| r.message)
            .collect();
        if limit > 0 && active.len() > limit {
            let skip = active.len() - limit;
            active = active.split_off(skip);
        }
        Ok(active)
    }

    pub fn list_lossless_messages(&self, thread_id: &str) -> Result<Vec<ChatMessage>> {
        Ok(self
            .load_message_rows(thread_id, true)?
            .into_iter()
            .map(|r| r.message)
            .collect())
    }

    pub fn export_thread_markdown(&self, thread_id: &str) -> Result<ThreadExport> {
        let thread = self
            .get_workspace_thread(thread_id)?
            .ok_or_else(|| anyhow!("thread not found: {thread_id}"))?;
        let rows = self.load_message_rows(thread_id, true)?;
        let mut md = String::new();
        md.push_str(&format!("# {}\n\n", thread.title));
        md.push_str(&format!("- id: `{}`\n", thread.id));
        md.push_str(&format!("- owner: `{}`\n", thread.owner_bot_id));
        md.push_str(&format!("- kind: `{}`\n", thread.thread_kind));
        if !thread.parent_thread_id.is_empty() {
            md.push_str(&format!("- parent: `{}`\n", thread.parent_thread_id));
        }
        if !thread.mission_task_id.is_empty() {
            md.push_str(&format!(
                "- mission_task_id: `{}`\n",
                thread.mission_task_id
            ));
        }
        if !thread.compacted_summary.is_empty() {
            md.push_str("\n## Compacted summary\n\n");
            md.push_str(&thread.compacted_summary);
            md.push('\n');
        }
        md.push_str("\n## Messages\n\n");
        for row in rows {
            let flags = {
                let mut f = Vec::new();
                if row.pinned {
                    f.push("pin");
                }
                if row.compacted {
                    f.push("compacted");
                }
                if row.hidden {
                    f.push("rewound");
                }
                if f.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", f.join(", "))
                }
            };
            let role = if row.message.is_user {
                "User"
            } else {
                row.message.handle.as_str()
            };
            md.push_str(&format!(
                "### #{} {}{}\n\n{}\n\n",
                row.seq, role, flags, row.message.body
            ));
        }
        Ok(ThreadExport {
            thread_id: thread_id.to_string(),
            markdown: md,
        })
    }

    pub fn compile_thread_prelude_text(&self, thread_id: &str) -> Result<String> {
        let Some(thread) = self.get_workspace_thread(thread_id)? else {
            return Ok(String::new());
        };
        let pins = self.list_pinned_messages(thread_id)?;
        let mut parent_summary = String::new();
        let mut parent_pins = Vec::new();
        if !thread.parent_thread_id.is_empty()
            && let Some(parent) = self.get_workspace_thread(&thread.parent_thread_id)?
        {
            parent_summary = parent.compacted_summary;
            if parent_summary.is_empty() {
                let parent_active = self.list_active_context_messages(&parent.id, 6)?;
                let src: Vec<(String, String)> = parent_active
                    .iter()
                    .map(|m| {
                        let role = if m.is_user {
                            "User".into()
                        } else {
                            m.handle.clone()
                        };
                        (role, m.body.clone())
                    })
                    .collect();
                parent_summary = summarize_messages_deterministic(&src, 6);
            }
            parent_pins = self
                .list_pinned_messages(&parent.id)?
                .into_iter()
                .map(|m| {
                    let role = if m.is_user {
                        "User".into()
                    } else {
                        m.handle.clone()
                    };
                    (role, clip_chars(&m.body, PRELUDE_PIN_CHARS))
                })
                .collect();
        }
        let pin_pairs: Vec<(String, String)> = pins
            .into_iter()
            .map(|m| {
                let role = if m.is_user {
                    "User".into()
                } else {
                    m.handle.clone()
                };
                (role, clip_chars(&m.body, PRELUDE_PIN_CHARS))
            })
            .collect();
        Ok(compile_thread_prelude(&ThreadPreludeInput {
            thread_id: thread.id,
            title: thread.title,
            owner_bot_id: thread.owner_bot_id,
            parent_thread_id: thread.parent_thread_id,
            mission_task_id: thread.mission_task_id,
            thread_kind: thread.thread_kind,
            compacted_summary: thread.compacted_summary,
            pins: pin_pairs,
            parent_summary,
            parent_pins,
        }))
    }

    fn load_message_rows(&self, thread_id: &str, include_hidden: bool) -> Result<Vec<StoredRow>> {
        self.with_conn(|conn| load_message_rows_on(conn, thread_id, include_hidden))
    }
}

fn clip_chars(s: &str, max: usize) -> String {
    let mut out: String = s.chars().take(max).collect();
    if s.chars().count() > max {
        out.push('…');
    }
    out
}

fn load_message_rows_on(
    conn: &Connection,
    thread_id: &str,
    include_hidden: bool,
) -> Result<Vec<StoredRow>> {
    let sql = if include_hidden {
        "SELECT id, seq, pinned, compacted, hidden, sender_name, sender_handle, is_user, body,
                thinking_text, tool_calls_json, duration_ms, created_at
         FROM messages WHERE thread_id = ?1 ORDER BY seq ASC, created_at ASC, rowid ASC"
    } else {
        "SELECT id, seq, pinned, compacted, hidden, sender_name, sender_handle, is_user, body,
                thinking_text, tool_calls_json, duration_ms, created_at
         FROM messages WHERE thread_id = ?1 AND hidden = 0 ORDER BY seq ASC, created_at ASC, rowid ASC"
    };
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params![thread_id], |row| {
        let ts: i64 = row.get(12)?;
        let time_str = chrono::DateTime::from_timestamp(ts, 0)
            .map(|dt| dt.format("%H:%M").to_string())
            .unwrap_or_else(|| "now".into());
        let tool_calls_s: String = row.get(10).unwrap_or_else(|_| "[]".into());
        let tool_calls: Vec<ToolCallRecord> =
            serde_json::from_str(&tool_calls_s).unwrap_or_default();
        let duration_ms: Option<u64> = row
            .get::<_, Option<i64>>(11)
            .ok()
            .flatten()
            .map(|v| v.max(0) as u64);
        Ok(StoredRow {
            id: row.get(0)?,
            seq: row.get(1)?,
            pinned: row.get::<_, i64>(2)? != 0,
            compacted: row.get::<_, i64>(3)? != 0,
            hidden: row.get::<_, i64>(4)? != 0,
            message: ChatMessage {
                sender: row.get(5)?,
                handle: row.get(6)?,
                timestamp: time_str,
                body: row.get(8)?,
                thinking: row.get(9)?,
                thinking_expanded: false,
                tool_calls,
                duration_ms,
                ask_card: None,
                is_user: row.get::<_, i64>(7)? != 0,
            },
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CopyMode {
    All,
    PinsOnly,
    None,
}

fn copy_visible_messages(
    tx: &rusqlite::Transaction<'_>,
    source_id: &str,
    dest_id: &str,
    pins_only: bool,
) -> Result<()> {
    let rows = load_message_rows_on(tx, source_id, false)?;
    for row in rows {
        if pins_only && !row.pinned {
            continue;
        }
        let new_id = Uuid::now_v7().to_string();
        let tool_calls_json =
            serde_json::to_string(&row.message.tool_calls).unwrap_or_else(|_| "[]".into());
        tx.execute(
            "INSERT INTO messages (id, thread_id, sender_name, sender_handle, is_user, body, thinking_text,
                tool_calls_json, duration_ms, created_at, seq, pinned, compacted, hidden)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 0)",
            params![
                new_id,
                dest_id,
                row.message.sender,
                row.message.handle,
                if row.message.is_user { 1 } else { 0 },
                row.message.body,
                row.message.thinking,
                tool_calls_json,
                row.message.duration_ms.map(|d| d as i64),
                Utc::now().timestamp(),
                row.seq,
                if row.pinned { 1 } else { 0 },
                if row.compacted { 1 } else { 0 },
            ],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ChatMessage;

    fn msg(body: &str, is_user: bool) -> ChatMessage {
        ChatMessage {
            sender: if is_user { "You".into() } else { "Bot".into() },
            handle: if is_user {
                "@you".into()
            } else {
                "@botA".into()
            },
            timestamp: "now".into(),
            body: body.into(),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user,
        }
    }

    fn seed(store: &QuelStore, thread_id: &str, n: usize) {
        store
            .ensure_default_workspace_thread("/tmp/p2a", "@botA")
            .unwrap();
        for i in 1..=n {
            store
                .append_message(
                    thread_id,
                    "direct",
                    &msg(&format!("m{i}"), i % 2 == 1),
                    None,
                )
                .unwrap();
        }
    }

    #[test]
    fn pin_thread_text_saves_constraint_and_lists_it() {
        let store = QuelStore::open_in_memory().unwrap();
        let src = store
            .create_workspace_thread("/tmp/p2a", "@botA", Some("pins"))
            .unwrap();
        let seq = store
            .pin_thread_text(&src.id, "Never add new Cargo dependencies.")
            .unwrap();
        assert!(seq >= 1);
        let pins = store.list_pinned_messages(&src.id).unwrap();
        assert_eq!(pins.len(), 1);
        assert!(pins[0].body.contains("Never add new Cargo dependencies."));
    }

    #[test]
    fn fork_copies_history_and_stays_on_owner_bot() {
        let store = QuelStore::open_in_memory().unwrap();
        let src = store
            .create_workspace_thread("/tmp/p2a", "@botA", Some("source"))
            .unwrap();
        seed(&store, &src.id, 3);
        store.pin_visible_index(&src.id, 1, true).unwrap();
        let forked = store
            .fork_workspace_thread(&src.id, "@botA", Some("forked"))
            .unwrap();
        assert_eq!(forked.parent_thread_id, src.id);
        assert_eq!(forked.thread_kind, "fork");
        assert_eq!(forked.owner_bot_id, "@botA");
        assert_eq!(store.list_messages(&forked.id, 10).unwrap().len(), 3);
        assert_eq!(store.list_pinned_messages(&forked.id).unwrap().len(), 1);
        let err = store
            .fork_workspace_thread(&src.id, "@botB", None)
            .unwrap_err();
        assert!(err.to_string().contains("does not belong"));
        let for_b = store
            .list_workspace_threads_for_bot("/tmp/p2a", "@botB")
            .unwrap();
        assert!(for_b.iter().all(|t| t.id != forked.id && t.id != src.id));
    }

    #[test]
    fn fork_from_direct_thread_uses_active_project_path() {
        let store = QuelStore::open_in_memory().unwrap();
        let msg = ChatMessage {
            sender: "You".into(),
            handle: "@you".into(),
            timestamp: "now".into(),
            body: "seed direct".into(),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: true,
        };
        store
            .append_message("direct:@botA", "direct", &msg, None)
            .unwrap();
        store
            .with_conn(|conn| {
                conn.execute(
                    "UPDATE threads SET project_path = ?1, owner_bot_id = ?2, default_bot_handle = ?2
                     WHERE id = ?3",
                    params!["/tmp/stale-project", "@botA", "direct:@botA"],
                )?;
                Ok(())
            })
            .unwrap();
        let forked = store
            .fork_workspace_thread_in_project(
                "direct:@botA",
                "@botA",
                Some("e2e-branch"),
                Some("/tmp/active-project"),
            )
            .unwrap();
        assert_eq!(forked.parent_thread_id, "direct:@botA");
        assert_eq!(forked.project_path, "/tmp/active-project");
        let listed = store
            .list_workspace_threads_for_bot("/tmp/active-project", "@botA")
            .unwrap();
        assert!(
            listed
                .iter()
                .any(|t| t.id == forked.id && t.parent_thread_id == "direct:@botA"),
            "forked thread must appear in the active project sidebar list"
        );
        let source = store.get_workspace_thread("direct:@botA").unwrap().unwrap();
        assert_eq!(source.project_path, "/tmp/stale-project");
    }

    #[test]
    fn btw_thread_starts_empty_and_keeps_parent() {
        let store = QuelStore::open_in_memory().unwrap();
        let src = store
            .create_workspace_thread("/tmp/p2a", "@botA", Some("main"))
            .unwrap();
        seed(&store, &src.id, 2);
        let btw = store
            .create_btw_thread(&src.id, "@botA", Some("side question"))
            .unwrap();
        assert_eq!(btw.thread_kind, "btw");
        assert_eq!(btw.parent_thread_id, src.id);
        assert!(store.list_messages(&btw.id, 10).unwrap().is_empty());
        assert_eq!(store.list_messages(&src.id, 10).unwrap().len(), 2);
        let prelude = store.compile_thread_prelude_text(&btw.id).unwrap();
        assert!(prelude.contains("[THREAD_PRELUDE]"));
        assert!(prelude.contains("side question") || prelude.contains("btw"));
        let listed = store
            .list_workspace_threads_for_bot("/tmp/p2a", "@botA")
            .unwrap();
        assert!(
            listed
                .iter()
                .all(|t| t.thread_kind != "btw" && t.id != btw.id),
            "BTW threads stay off the THREADS sidebar list"
        );
    }

    #[test]
    fn compact_is_lossless_and_pins_stay_in_active_context() {
        let store = QuelStore::open_in_memory().unwrap();
        let src = store
            .create_workspace_thread("/tmp/p2a", "@botA", Some("compact"))
            .unwrap();
        seed(&store, &src.id, 12);
        store.pin_visible_index(&src.id, 1, true).unwrap();
        let summary = store.compact_thread_lossless(&src.id, 4).unwrap();
        assert!(!summary.is_empty());
        let lossless = store.list_lossless_messages(&src.id).unwrap();
        assert_eq!(lossless.len(), 12);
        assert_eq!(lossless[0].body, "m1");
        let visible = store.list_messages(&src.id, 50).unwrap();
        assert_eq!(visible.len(), 12);
        let active = store.list_active_context_messages(&src.id, 50).unwrap();
        assert!(
            active.iter().any(|m| m.body == "m1"),
            "pinned message stays active"
        );
        assert!(active.len() < 12);
        assert!(active.iter().any(|m| m.body == "m12"));
        let again = store.compact_thread_lossless(&src.id, 4).unwrap();
        assert_eq!(
            again,
            store
                .get_workspace_thread(&src.id)
                .unwrap()
                .unwrap()
                .compacted_summary
        );
    }

    #[test]
    fn rewind_hides_later_messages_without_deleting_export() {
        let store = QuelStore::open_in_memory().unwrap();
        let src = store
            .create_workspace_thread("/tmp/p2a", "@botA", Some("rewind"))
            .unwrap();
        seed(&store, &src.id, 5);
        let hidden = store.rewind_visible_index(&src.id, 3).unwrap();
        assert_eq!(hidden, 2);
        let visible = store.list_messages(&src.id, 20).unwrap();
        assert_eq!(visible.len(), 3);
        assert_eq!(visible.last().unwrap().body, "m3");
        let lossless = store.list_lossless_messages(&src.id).unwrap();
        assert_eq!(lossless.len(), 5);
        let export = store.export_thread_markdown(&src.id).unwrap();
        assert!(export.markdown.contains("m5"));
        assert!(export.markdown.contains("rewound"));
        let active = store.list_active_context_messages(&src.id, 20).unwrap();
        assert_eq!(active.len(), 3);
    }

    #[test]
    fn mission_task_id_round_trips_on_workspace_thread() {
        let store = QuelStore::open_in_memory().unwrap();
        let src = store
            .create_workspace_thread("/tmp/p2a", "@botA", Some("mission"))
            .unwrap();
        assert!(
            store
                .set_thread_mission_task_id(&src.id, "task-42")
                .unwrap()
        );
        let loaded = store.get_workspace_thread(&src.id).unwrap().unwrap();
        assert_eq!(loaded.mission_task_id, "task-42");
        let listed = store
            .list_workspace_threads_for_bot("/tmp/p2a", "@botA")
            .unwrap();
        assert!(listed.iter().any(|t| t.mission_task_id == "task-42"));
    }

    #[test]
    fn delete_workspace_thread_removes_messages_pins_and_protects_main() {
        let store = QuelStore::open_in_memory().unwrap();
        let main = store
            .ensure_direct_bot_thread("/tmp/p1-del", "@botA")
            .unwrap();
        let err = store.delete_workspace_thread(&main.id).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Cannot delete #1 main — use /thread reset to clear it"
        );
        assert!(store.get_workspace_thread(&main.id).unwrap().is_some());

        let fork = store
            .fork_workspace_thread_in_project(
                &main.id,
                "@botA",
                Some("temp-branch"),
                Some("/tmp/p1-del"),
            )
            .unwrap();
        seed(&store, &fork.id, 2);
        store.pin_thread_text(&fork.id, "must keep").unwrap();
        assert_eq!(store.list_pinned_messages(&fork.id).unwrap().len(), 1);
        assert!(!store.list_messages(&fork.id, 10).unwrap().is_empty());

        assert!(store.delete_workspace_thread(&fork.id).unwrap());
        assert!(!store.delete_workspace_thread(&fork.id).unwrap());
        assert!(store.get_workspace_thread(&fork.id).unwrap().is_none());
        assert!(store.list_messages(&fork.id, 10).unwrap().is_empty());
        assert!(store.list_pinned_messages(&fork.id).unwrap().is_empty());
        assert!(store.get_workspace_thread(&main.id).unwrap().is_some());
    }
}
