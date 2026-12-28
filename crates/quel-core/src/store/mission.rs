//! SQLite persistence for Phase 2B missions and mission_tasks.

use super::QuelStore;
use crate::models::{Mission, MissionTask};
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use uuid::Uuid;

impl QuelStore {
    pub fn insert_mission(&self, mission: &Mission) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let done_checks_json =
            serde_json::to_string(&mission.done_checks).unwrap_or_else(|_| "[]".into());
        let non_goals_json =
            serde_json::to_string(&mission.non_goals).unwrap_or_else(|_| "[]".into());
        conn.execute(
            "INSERT INTO missions (id, project_path, owner_bot_id, mode, goal, status, brief, repo_pulse, done_checks_json, non_goals_json, locked, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                mission.id,
                mission.project_path,
                mission.owner_bot_id,
                mission.mode,
                mission.goal,
                mission.status,
                mission.brief,
                mission.repo_pulse,
                done_checks_json,
                non_goals_json,
                if mission.locked { 1 } else { 0 },
                mission.created_at,
                mission.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn update_mission(&self, mission: &Mission) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let done_checks_json =
            serde_json::to_string(&mission.done_checks).unwrap_or_else(|_| "[]".into());
        let non_goals_json =
            serde_json::to_string(&mission.non_goals).unwrap_or_else(|_| "[]".into());
        conn.execute(
            "UPDATE missions SET mode = ?1, goal = ?2, status = ?3, brief = ?4, repo_pulse = ?5,
                done_checks_json = ?6, non_goals_json = ?7, locked = ?8, updated_at = ?9 WHERE id = ?10",
            params![
                mission.mode,
                mission.goal,
                mission.status,
                mission.brief,
                mission.repo_pulse,
                done_checks_json,
                non_goals_json,
                if mission.locked { 1 } else { 0 },
                mission.updated_at,
                mission.id,
            ],
        )?;
        Ok(())
    }

    pub fn get_mission(&self, id: &str) -> Result<Option<Mission>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, project_path, owner_bot_id, mode, goal, status, brief, repo_pulse, done_checks_json, non_goals_json, locked, created_at, updated_at
                 FROM missions WHERE id = ?1",
            )?;
            let mut rows = stmt.query(params![id])?;
            if let Some(row) = rows.next()? {
                Ok(Some(map_mission(row)?))
            } else {
                Ok(None)
            }
        })
    }

    pub fn latest_mission_for_bot(
        &self,
        project_path: &str,
        owner_bot_id: &str,
    ) -> Result<Option<Mission>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, project_path, owner_bot_id, mode, goal, status, brief, repo_pulse, done_checks_json, non_goals_json, locked, created_at, updated_at
                 FROM missions
                 WHERE project_path = ?1 AND owner_bot_id = ?2
                 ORDER BY updated_at DESC, rowid DESC LIMIT 1",
            )?;
            let mut rows = stmt.query(params![project_path, owner_bot_id])?;
            if let Some(row) = rows.next()? {
                Ok(Some(map_mission(row)?))
            } else {
                Ok(None)
            }
        })
    }

    pub fn insert_mission_task(&self, task: &MissionTask) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO mission_tasks (id, mission_id, title, bot_handle, thread_id, worktree_path, file_scope, status, race_group, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                task.id,
                task.mission_id,
                task.title,
                task.bot_handle,
                task.thread_id,
                task.worktree_path,
                task.file_scope,
                task.status,
                task.race_group,
                task.created_at,
                task.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn update_mission_task_status(&self, task_id: &str, status: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "UPDATE mission_tasks SET status = ?1, updated_at = ?2 WHERE id = ?3",
            params![status, Utc::now().timestamp(), task_id],
        )?;
        Ok(())
    }

    pub fn list_mission_tasks(&self, mission_id: &str) -> Result<Vec<MissionTask>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, mission_id, title, bot_handle, thread_id, worktree_path, file_scope, status, race_group, created_at, updated_at
                 FROM mission_tasks WHERE mission_id = ?1 ORDER BY created_at ASC, rowid ASC",
            )?;
            let rows = stmt.query_map(params![mission_id], map_task)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    pub fn list_missions_for_project(&self, project_path: &str) -> Result<Vec<Mission>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, project_path, owner_bot_id, mode, goal, status, brief, repo_pulse, done_checks_json, non_goals_json, locked, created_at, updated_at
                 FROM missions WHERE project_path = ?1 ORDER BY updated_at DESC, rowid DESC",
            )?;
            let rows = stmt.query_map(params![project_path], map_mission)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    pub fn list_mission_tasks_for_project(&self, project_path: &str) -> Result<Vec<MissionTask>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT t.id, t.mission_id, t.title, t.bot_handle, t.thread_id, t.worktree_path, t.file_scope, t.status, t.race_group, t.created_at, t.updated_at
                 FROM mission_tasks t
                 INNER JOIN missions m ON m.id = t.mission_id
                 WHERE m.project_path = ?1
                 ORDER BY t.updated_at DESC, t.rowid DESC",
            )?;
            let rows = stmt.query_map(params![project_path], map_task)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    pub fn new_mission_id() -> String {
        format!("mission:{}", Uuid::now_v7())
    }

    pub fn new_mission_task_id() -> String {
        format!("mtask:{}", Uuid::now_v7())
    }
}

fn map_mission(row: &rusqlite::Row<'_>) -> rusqlite::Result<Mission> {
    let done_raw: String = row.get(8)?;
    let non_raw: String = row.get(9)?;
    Ok(Mission {
        id: row.get(0)?,
        project_path: row.get(1)?,
        owner_bot_id: row.get(2)?,
        mode: row.get(3)?,
        goal: row.get(4)?,
        status: row.get(5)?,
        brief: row.get(6)?,
        repo_pulse: row.get(7)?,
        done_checks: serde_json::from_str(&done_raw).unwrap_or_default(),
        non_goals: serde_json::from_str(&non_raw).unwrap_or_default(),
        locked: row.get::<_, i64>(10)? != 0,
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
    })
}

fn map_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<MissionTask> {
    Ok(MissionTask {
        id: row.get(0)?,
        mission_id: row.get(1)?,
        title: row.get(2)?,
        bot_handle: row.get(3)?,
        thread_id: row.get(4)?,
        worktree_path: row.get(5)?,
        file_scope: row.get(6)?,
        status: row.get(7)?,
        race_group: row.get(8)?,
        created_at: row.get(9)?,
        updated_at: row.get(10)?,
    })
}
