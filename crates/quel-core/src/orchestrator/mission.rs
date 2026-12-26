//! Phase 2B mission modes, repo pulse, file-scope overlap, and split/race runner.

use crate::models::{Mission, MissionTask};
use crate::orchestrator::scan_project_readonly_light;
use crate::store::{QuelStore, normalize_bot_handle};
use anyhow::{Result, anyhow, bail};
use chrono::Utc;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const MAX_PARALLEL_BOTS_ENV: &str = "QUEL_MAX_PARALLEL_BOTS";
pub const DEFAULT_MAX_PARALLEL_BOTS: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissionMode {
    Plan,
    Build,
    Review,
    Fix,
    Race,
    Unsure,
}

impl MissionMode {
    pub const ALL: [MissionMode; 6] = [
        MissionMode::Plan,
        MissionMode::Build,
        MissionMode::Review,
        MissionMode::Fix,
        MissionMode::Race,
        MissionMode::Unsure,
    ];

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "plan" | "planning" => Some(Self::Plan),
            "build" | "implement" | "ship" => Some(Self::Build),
            "review" | "audit" => Some(Self::Review),
            "fix" | "debug" | "repair" => Some(Self::Fix),
            "race" => Some(Self::Race),
            "unsure" | "brainstorm" | "?" => Some(Self::Unsure),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::Build => "build",
            Self::Review => "review",
            Self::Fix => "fix",
            Self::Race => "race",
            Self::Unsure => "unsure",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Plan => "Plan — read-only approach",
            Self::Build => "Build — implement the goal",
            Self::Review => "Review — inspect existing work",
            Self::Fix => "Fix — debug and repair",
            Self::Race => "Race — two workers, pick a winner",
            Self::Unsure => "Unsure — brainstorm, then clarify",
        }
    }
}

pub fn max_parallel_bots() -> usize {
    std::env::var(MAX_PARALLEL_BOTS_ENV)
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(DEFAULT_MAX_PARALLEL_BOTS)
        .min(DEFAULT_MAX_PARALLEL_BOTS)
}

/// Compact, deterministic repo snapshot used in the Mission Brief.
pub fn build_repo_pulse(project_path: &str) -> String {
    let scan = scan_project_readonly_light(project_path);
    let stack = if scan.detected_stack.is_empty() {
        "unknown".into()
    } else {
        scan.detected_stack.join("+")
    };
    let entries = scan
        .top_entries
        .iter()
        .take(8)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    let readme = scan.readme_excerpt.unwrap_or_default();
    format!(
        "project={} stack={} entries=[{}] readme={}",
        scan.project_name, stack, entries, readme
    )
}

fn scope_tokens(scope: &str) -> Vec<String> {
    scope
        .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn paths_overlap(a: &str, b: &str) -> bool {
    a == b || a.starts_with(&format!("{b}/")) || b.starts_with(&format!("{a}/"))
}

/// True when two file-scope strings share a path or prefix.
pub fn detect_file_scope_overlap(a: &str, b: &str) -> bool {
    let left = scope_tokens(a);
    let right = scope_tokens(b);
    if left.is_empty() || right.is_empty() {
        return false;
    }
    left.iter()
        .any(|l| right.iter().any(|r| paths_overlap(l, r)))
}

pub fn format_mission_brief(mission: &Mission, tasks: &[MissionTask]) -> String {
    let mut out = format!(
        "[MISSION_BRIEF]\nmode: {}\ngoal: {}\nstatus: {}\nlocked: {}\n",
        mission.mode, mission.goal, mission.status, mission.locked
    );
    if !mission.repo_pulse.is_empty() {
        out.push_str("[REPO_PULSE]\n");
        out.push_str(&mission.repo_pulse);
        out.push('\n');
    }
    if !tasks.is_empty() {
        out.push_str("[TASKS]\n");
        for t in tasks {
            out.push_str(&format!(
                "- {} · {} · {} · {}\n",
                t.id, t.title, t.bot_handle, t.status
            ));
        }
    }
    out
}

pub struct MissionRunner {
    pub store: QuelStore,
    pub project_path: String,
    pub owner_bot: String,
}

impl MissionRunner {
    pub fn new(store: QuelStore, project_path: impl Into<String>, owner_bot: &str) -> Self {
        Self {
            store,
            project_path: project_path.into(),
            owner_bot: normalize_bot_handle(owner_bot),
        }
    }

    pub fn start(&self, mode: MissionMode, goal: &str) -> Result<Mission> {
        let now = Utc::now().timestamp();
        let pulse = build_repo_pulse(&self.project_path);
        let status = if mode == MissionMode::Unsure && goal.trim().is_empty() {
            "clarifying"
        } else {
            "draft"
        };
        let mut mission = Mission {
            id: QuelStore::new_mission_id(),
            project_path: self.project_path.clone(),
            owner_bot_id: self.owner_bot.clone(),
            mode: mode.as_str().into(),
            goal: goal.trim().to_string(),
            status: status.into(),
            brief: String::new(),
            repo_pulse: pulse,
            locked: false,
            created_at: now,
            updated_at: now,
        };
        mission.brief = format_mission_brief(&mission, &[]);
        self.store.insert_mission(&mission)?;
        Ok(mission)
    }

    pub fn clarify(&self, mission_id: &str, answer: &str) -> Result<Mission> {
        let mut mission = self
            .store
            .get_mission(mission_id)?
            .ok_or_else(|| anyhow!("mission not found"))?;
        mission.goal = answer.trim().to_string();
        mission.status = "draft".into();
        mission.updated_at = Utc::now().timestamp();
        let tasks = self.store.list_mission_tasks(mission_id)?;
        mission.brief = format_mission_brief(&mission, &tasks);
        self.store.update_mission(&mission)?;
        Ok(mission)
    }

    pub fn lock(&self, mission_id: &str) -> Result<Mission> {
        let mut mission = self
            .store
            .get_mission(mission_id)?
            .ok_or_else(|| anyhow!("mission not found"))?;
        if mission.goal.trim().is_empty() {
            bail!("lock requires a clarified goal");
        }
        mission.locked = true;
        mission.status = "locked".into();
        mission.updated_at = Utc::now().timestamp();
        let tasks = self.store.list_mission_tasks(mission_id)?;
        mission.brief = format_mission_brief(&mission, &tasks);
        self.store.update_mission(&mission)?;
        Ok(mission)
    }

    /// Fork the source thread for each task (history inheritance) and attach mission_task_id.
    pub fn split_with_forks(
        &self,
        mission_id: &str,
        source_thread_id: &str,
        tracks: &[(String, String, String)],
    ) -> Result<Vec<MissionTask>> {
        let mission = self
            .store
            .get_mission(mission_id)?
            .ok_or_else(|| anyhow!("mission not found"))?;
        if !mission.locked {
            bail!("lock the mission before /split");
        }
        if tracks.len() > max_parallel_bots() {
            bail!(
                "8 GB safety: at most {} parallel worker bots",
                max_parallel_bots()
            );
        }
        for i in 0..tracks.len() {
            for j in (i + 1)..tracks.len() {
                if detect_file_scope_overlap(&tracks[i].2, &tracks[j].2) {
                    bail!(
                        "file-scope overlap between '{}' and '{}'",
                        tracks[i].0,
                        tracks[j].0
                    );
                }
            }
        }
        let mut created = Vec::new();
        for (title, bot, scope) in tracks {
            let forked = self.store.fork_workspace_thread_in_project(
                source_thread_id,
                &self.owner_bot,
                Some(&format!("split · {title}")),
                Some(self.project_path.as_str()),
            )?;
            let task_id = QuelStore::new_mission_task_id();
            self.store
                .set_thread_mission_task_id(&forked.id, &task_id)?;
            let now = Utc::now().timestamp();
            let task = MissionTask {
                id: task_id,
                mission_id: mission_id.to_string(),
                title: title.clone(),
                bot_handle: normalize_bot_handle(bot),
                thread_id: forked.id,
                worktree_path: self.project_path.clone(),
                file_scope: scope.clone(),
                status: "queued".into(),
                race_group: String::new(),
                created_at: now,
                updated_at: now,
            };
            self.store.insert_mission_task(&task)?;
            created.push(task);
        }
        Ok(created)
    }

    /// Two isolated worktrees racing the same goal. Caps at max_parallel_bots.
    pub fn start_race(
        &self,
        mission_id: &str,
        source_thread_id: &str,
        bots: &[String],
    ) -> Result<Vec<MissionTask>> {
        let mission = self
            .store
            .get_mission(mission_id)?
            .ok_or_else(|| anyhow!("mission not found"))?;
        if !mission.locked {
            bail!("lock the mission before /split race");
        }
        let mut workers: Vec<String> = bots
            .iter()
            .map(|b| normalize_bot_handle(b))
            .filter(|b| !b.is_empty())
            .take(max_parallel_bots())
            .collect();
        if workers.is_empty() {
            bail!("race needs at least one worker bot");
        }
        // One bot can still race two isolated worktrees on an 8 GB laptop.
        while workers.len() < 2 && workers.len() < max_parallel_bots() {
            workers.push(workers[0].clone());
        }
        if workers.len() < 2 {
            bail!("race needs two worker slots");
        }
        let race_group = format!("race:{}", mission_id);
        let mut created = Vec::new();
        for (idx, bot) in workers.iter().enumerate() {
            let title = format!("race-{}", idx + 1);
            let forked = self.store.fork_workspace_thread_in_project(
                source_thread_id,
                &self.owner_bot,
                Some(&format!("race · {bot}")),
                Some(self.project_path.as_str()),
            )?;
            let task_id = QuelStore::new_mission_task_id();
            self.store
                .set_thread_mission_task_id(&forked.id, &task_id)?;
            let worktree = prepare_race_worktree(&self.project_path, &task_id)?;
            let now = Utc::now().timestamp();
            let task = MissionTask {
                id: task_id,
                mission_id: mission_id.to_string(),
                title,
                bot_handle: bot.clone(),
                thread_id: forked.id,
                worktree_path: worktree,
                file_scope: String::new(),
                status: "running".into(),
                race_group: race_group.clone(),
                created_at: now,
                updated_at: now,
            };
            self.store.insert_mission_task(&task)?;
            created.push(task);
        }
        let mut mission = mission;
        mission.status = "running".into();
        mission.updated_at = Utc::now().timestamp();
        self.store.update_mission(&mission)?;
        Ok(created)
    }

    pub fn abort(&self, mission_id: &str) -> Result<()> {
        let mut mission = self
            .store
            .get_mission(mission_id)?
            .ok_or_else(|| anyhow!("mission not found"))?;
        for task in self.store.list_mission_tasks(mission_id)? {
            self.store.update_mission_task_status(&task.id, "aborted")?;
            cleanup_race_worktree(&self.project_path, &task.worktree_path);
        }
        mission.status = "aborted".into();
        mission.updated_at = Utc::now().timestamp();
        self.store.update_mission(&mission)?;
        Ok(())
    }

    pub fn merge_race(&self, mission_id: &str, winner_task_id: &str) -> Result<MissionTask> {
        let tasks = self.store.list_mission_tasks(mission_id)?;
        let winner = tasks
            .iter()
            .find(|t| t.id == winner_task_id || t.title == winner_task_id)
            .cloned()
            .ok_or_else(|| anyhow!("winner task not found"))?;
        for task in &tasks {
            let status = if task.id == winner.id {
                "done"
            } else {
                "aborted"
            };
            self.store.update_mission_task_status(&task.id, status)?;
            if task.id != winner.id {
                cleanup_race_worktree(&self.project_path, &task.worktree_path);
            }
        }
        if let Some(mut mission) = self.store.get_mission(mission_id)? {
            mission.status = "done".into();
            mission.updated_at = Utc::now().timestamp();
            self.store.update_mission(&mission)?;
        }
        cleanup_race_worktree(&self.project_path, &winner.worktree_path);
        Ok(winner)
    }
}

fn cleanup_race_worktree(project_path: &str, worktree_path: &str) {
    let root = Path::new(project_path);
    let dest = Path::new(worktree_path);
    if worktree_path.trim().is_empty() || dest == root {
        return;
    }
    let race_root = root.join(".quel").join("race");
    if !dest.starts_with(&race_root) {
        return;
    }
    if root.join(".git").exists() {
        let _ = Command::new("git")
            .args(["worktree", "remove", "--force", worktree_path])
            .current_dir(root)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        let _ = Command::new("git")
            .args(["worktree", "prune"])
            .current_dir(root)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    if dest.exists() {
        let _ = std::fs::remove_dir_all(dest);
    }
}

fn prepare_race_worktree(project_path: &str, task_id: &str) -> Result<String> {
    let root = Path::new(project_path);
    let dest = root
        .join(".quel")
        .join("race")
        .join(task_id.replace(':', "-"));
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if root.join(".git").exists() {
        let status = Command::new("git")
            .args([
                "worktree",
                "add",
                "--detach",
                dest.to_str().unwrap_or("."),
                "HEAD",
            ])
            .current_dir(root)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        if status.map(|s| s.success()).unwrap_or(false) {
            return Ok(dest.to_string_lossy().into_owned());
        }
    }
    std::fs::create_dir_all(&dest)?;
    Ok(dest.to_string_lossy().into_owned())
}

#[allow(dead_code)]
fn _path_buf(p: &str) -> PathBuf {
    PathBuf::from(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ChatMessage;

    fn msg(body: &str) -> ChatMessage {
        ChatMessage {
            sender: "You".into(),
            handle: "@you".into(),
            timestamp: "now".into(),
            body: body.into(),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: true,
        }
    }

    #[test]
    fn mission_mode_parse_covers_six_modes_and_brainstorm() {
        assert_eq!(MissionMode::parse("plan"), Some(MissionMode::Plan));
        assert_eq!(MissionMode::parse("BUILD"), Some(MissionMode::Build));
        assert_eq!(MissionMode::parse("review"), Some(MissionMode::Review));
        assert_eq!(MissionMode::parse("fix"), Some(MissionMode::Fix));
        assert_eq!(MissionMode::parse("race"), Some(MissionMode::Race));
        assert_eq!(MissionMode::parse("unsure"), Some(MissionMode::Unsure));
        assert_eq!(MissionMode::parse("brainstorm"), Some(MissionMode::Unsure));
        assert_eq!(MissionMode::ALL.len(), 6);
        assert!(MissionMode::parse("nope").is_none());
    }

    #[test]
    fn file_scope_overlap_detects_prefix_and_allows_disjoint() {
        assert!(detect_file_scope_overlap("src/app", "src/app/mod.rs"));
        assert!(detect_file_scope_overlap(
            "crates/a, docs",
            "docs/readme.md"
        ));
        assert!(!detect_file_scope_overlap("crates/core", "crates/tui"));
        assert!(!detect_file_scope_overlap("", "src"));
    }

    #[test]
    fn repo_pulse_is_deterministic_for_same_tree() {
        let dir = std::env::temp_dir().join(format!("quel-pulse-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname='x'\n").unwrap();
        std::fs::write(dir.join("README.md"), "Quel pulse\nsecond").unwrap();
        let a = build_repo_pulse(dir.to_str().unwrap());
        let b = build_repo_pulse(dir.to_str().unwrap());
        assert_eq!(a, b);
        assert!(a.contains("Rust"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn split_forks_inherit_history_and_race_caps_workers() {
        let store = QuelStore::open_in_memory().unwrap();
        let src = store
            .create_workspace_thread("/tmp/p2b", "@botA", Some("main"))
            .unwrap();
        store
            .append_message(&src.id, "direct", &msg("inherit me"), None)
            .unwrap();
        let runner = MissionRunner::new(store.clone(), "/tmp/p2b", "@botA");
        let mission = runner.start(MissionMode::Build, "ship split").unwrap();
        runner.lock(&mission.id).unwrap();
        let tasks = runner
            .split_with_forks(
                &mission.id,
                &src.id,
                &[
                    ("core".into(), "@botA".into(), "crates/quel-core".into()),
                    ("tui".into(), "@botA".into(), "crates/quel-tui".into()),
                ],
            )
            .unwrap();
        assert_eq!(tasks.len(), 2);
        let inherited = store.list_messages(&tasks[0].thread_id, 10).unwrap();
        assert!(inherited.iter().any(|m| m.body == "inherit me"));
        let overlap = runner.split_with_forks(
            &mission.id,
            &src.id,
            &[
                ("a".into(), "@botA".into(), "src".into()),
                ("b".into(), "@botA".into(), "src/lib.rs".into()),
            ],
        );
        assert!(overlap.is_err());
        assert_eq!(max_parallel_bots(), 2);
    }

    #[test]
    fn unsure_mission_starts_clarifying_then_locks() {
        let store = QuelStore::open_in_memory().unwrap();
        let runner = MissionRunner::new(store, "/tmp/p2b", "@botA");
        let m = runner.start(MissionMode::Unsure, "").unwrap();
        assert_eq!(m.status, "clarifying");
        let m = runner.clarify(&m.id, "add /mission picker").unwrap();
        assert_eq!(m.goal, "add /mission picker");
        let locked = runner.lock(&m.id).unwrap();
        assert!(locked.locked);
        assert!(locked.brief.contains("[MISSION_BRIEF]"));
    }
}
