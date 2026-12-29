//! Phase 2B mission modes, repo pulse, file-scope overlap, and split/race runner.

use crate::models::{Mission, MissionTask};
use crate::orchestrator::scan_project_readonly_light;
use crate::store::{QuelStore, normalize_bot_handle};
use anyhow::{Result, anyhow, bail};
use chrono::Utc;
use std::path::{Path, PathBuf};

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
            "build" | "implement" | "ship" | "goal" | "refactor" => Some(Self::Build),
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

    pub fn ability(self) -> crate::abilities::AbilityKind {
        crate::abilities::AbilityKind::from_mode(self)
    }

    pub fn is_read_only(self) -> bool {
        self.ability().is_read_only()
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

pub fn default_done_checks(mode: MissionMode, goal: &str) -> Vec<String> {
    let g = goal.to_ascii_lowercase();
    match mode {
        MissionMode::Fix => vec![
            "Reproduce the bug with a focused regression test".into(),
            "Fix passes all existing and new tests with zero warnings".into(),
        ],
        MissionMode::Review => vec![
            "Inspect target files for panics, edge cases, and unsafe assumptions".into(),
            "Report concrete findings with file:line citations (read-only)".into(),
        ],
        MissionMode::Plan => vec![
            "Produce a step-by-step plan with affected files and risks".into(),
            "Confirm scope before editing code".into(),
        ],
        MissionMode::Race => vec![
            "Two isolated worktrees complete the same goal independently".into(),
            "Compare diffs and merge the winning implementation cleanly".into(),
        ],
        MissionMode::Unsure => vec![
            "Answer clarifying questions to lock a concrete goal".into(),
            "Confirm measurable acceptance criteria before /split".into(),
        ],
        MissionMode::Build => {
            if g.contains("refactor") || g.contains("clean up") {
                vec![
                    "CLI output and public behavior remain identical".into(),
                    "All tests pass with zero compiler warnings".into(),
                ]
            } else if g.contains("release") || g.contains("ship") {
                vec![
                    "cargo test passes cleanly".into(),
                    "Zero compiler or clippy warnings".into(),
                ]
            } else {
                vec![
                    "Requested behavior implemented and covered by unit tests".into(),
                    "Build and test suite pass with zero warnings".into(),
                ]
            }
        }
    }
}

pub fn default_non_goals(mode: MissionMode, goal: &str) -> Vec<String> {
    let g = goal.to_ascii_lowercase();
    match mode {
        MissionMode::Fix => vec![
            "Do not refactor unrelated modules outside the bug scope".into(),
            "Do not add unnecessary external dependencies".into(),
        ],
        MissionMode::Review => vec!["Do not modify production files during audit/review".into()],
        MissionMode::Plan => vec!["Do not apply code edits until the plan is locked".into()],
        MissionMode::Unsure => vec!["Do not start coding before clarifying requirements".into()],
        MissionMode::Race | MissionMode::Build => {
            if g.contains("refactor") || g.contains("without changing") {
                vec![
                    "Do not change CLI output format or external behavior".into(),
                    "Do not add new dependencies".into(),
                ]
            } else {
                vec![
                    "Do not break existing CLI flags or tests".into(),
                    "Do not touch unrelated files outside mission scope".into(),
                ]
            }
        }
    }
}

pub fn clarifying_questions_for_mission(mission: &Mission) -> Vec<String> {
    let target = if mission.goal.trim().is_empty() {
        "this project".to_string()
    } else {
        mission.goal.trim().to_string()
    };
    vec![
        format!("Which concrete metric or behavior defines success for '{target}'?"),
        "Which files or modules are in scope, and which must stay untouched?".into(),
        "Should this preserve exact CLI/output compatibility and zero new dependencies?".into(),
    ]
}

pub fn format_mission_brief(mission: &Mission, tasks: &[MissionTask]) -> String {
    let mut out = format!(
        "[MISSION_BRIEF]\nmode: {}\ngoal: {}\nstatus: {}\nlocked: {}\n",
        mission.mode, mission.goal, mission.status, mission.locked
    );
    if !mission.done_checks.is_empty() {
        out.push_str("[DONE_CHECKS]\n");
        for c in &mission.done_checks {
            out.push_str(&format!("- {c}\n"));
        }
    }
    if !mission.non_goals.is_empty() {
        out.push_str("[NON_GOALS]\n");
        for ng in &mission.non_goals {
            out.push_str(&format!("- {ng}\n"));
        }
    }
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
        let status = if mode == MissionMode::Unsure {
            "clarifying"
        } else {
            "draft"
        };
        let done_checks = default_done_checks(mode, goal);
        let non_goals = default_non_goals(mode, goal);
        let mut mission = Mission {
            id: QuelStore::new_mission_id(),
            project_path: self.project_path.clone(),
            owner_bot_id: self.owner_bot.clone(),
            mode: mode.as_str().into(),
            goal: goal.trim().to_string(),
            status: status.into(),
            brief: String::new(),
            repo_pulse: pulse,
            done_checks,
            non_goals,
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
            let forked = self.store.fork_workspace_thread_pins_only_in_project(
                source_thread_id,
                &self.owner_bot,
                Some(&format!("split · {title}")),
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
                title: title.clone(),
                bot_handle: normalize_bot_handle(bot),
                thread_id: forked.id,
                worktree_path: worktree,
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
            let forked = self.store.fork_workspace_thread_pins_only_in_project(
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
        if winner.status != "review" && winner.status != "done" {
            bail!(
                "cannot merge '{}': track has not finished (status: {})",
                winner.title,
                winner.status
            );
        }
        let root = Path::new(&self.project_path);
        let wt = Path::new(&winner.worktree_path);
        if root.join(".git").exists()
            && !winner.worktree_path.trim().is_empty()
            && wt != root
            && wt.exists()
        {
            let patch = extract_worktree_patch(root, wt)?;
            if patch.trim().is_empty() {
                bail!(
                    "cannot merge '{}': no commit or diff produced in worktree",
                    winner.title
                );
            }
            apply_worktree_patch(root, &patch)?;
        } else if root.join(".git").exists() {
            bail!(
                "cannot merge '{}': no isolated worktree diff available",
                winner.title
            );
        }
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

fn extract_worktree_patch(project_root: &Path, worktree: &Path) -> Result<String> {
    let base_head = crate::security::safe_git_command()
        .args(["rev-parse", "HEAD"])
        .current_dir(project_root)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "HEAD".into());
    // Stage untracked files intent-to-add in the throwaway worktree so `git diff` captures them too.
    let _ = crate::security::safe_git_command()
        .args(["add", "-N", "."])
        .current_dir(worktree)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    let diff = crate::security::safe_git_command()
        .args(["diff", &base_head])
        .current_dir(worktree)
        .output()?;
    Ok(String::from_utf8_lossy(&diff.stdout).into_owned())
}

fn apply_worktree_patch(project_root: &Path, patch: &str) -> Result<()> {
    use std::io::Write;
    let mut child = crate::security::safe_git_command()
        .args(["apply", "--3way", "-"])
        .current_dir(project_root)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(patch.as_bytes())?;
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!("git apply failed: {}", stderr.trim());
    }
    Ok(())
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
        let _ = crate::security::safe_git_command()
            .args(["worktree", "remove", "--force", worktree_path])
            .current_dir(root)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        let _ = crate::security::safe_git_command()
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
        let status = crate::security::safe_git_command()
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
        assert_eq!(MissionMode::parse("goal"), Some(MissionMode::Build));
        assert_eq!(MissionMode::parse("refactor"), Some(MissionMode::Build));
        assert_eq!(MissionMode::parse("ship"), Some(MissionMode::Build));
        assert_eq!(MissionMode::parse("review"), Some(MissionMode::Review));
        assert_eq!(MissionMode::parse("audit"), Some(MissionMode::Review));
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
    fn split_forks_inherit_pins_only_and_race_caps_workers() {
        let store = QuelStore::open_in_memory().unwrap();
        let src = store
            .create_workspace_thread("/tmp/p2b", "@botA", Some("main"))
            .unwrap();
        store
            .append_message(&src.id, "direct", &msg("unrelated main chat"), None)
            .unwrap();
        store
            .pin_thread_text(&src.id, "Never add external crates")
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
        assert!(
            inherited
                .iter()
                .any(|m| m.body.contains("Never add external crates")),
            "worker thread must inherit pinned constraints"
        );
        assert!(
            inherited.iter().all(|m| m.body != "unrelated main chat"),
            "worker thread must not copy unrelated main chat"
        );
        assert!(
            runner.merge_race(&mission.id, &tasks[0].id).is_err(),
            "merge must refuse queued/unfinished tracks"
        );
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
