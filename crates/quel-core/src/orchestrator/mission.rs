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
        ensure!(mission.project_path == self.project_path, "wrong project");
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
            let worktree = self.prepare(mission_id, &task_id)?;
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
        ensure!(mission.project_path == self.project_path, "wrong project");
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
            let worktree = self.prepare(mission_id, &task_id)?;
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
        self.cancel(mission_id, true)
    }

    pub fn cancel(&self, mission_id: &str, cleanup: bool) -> Result<()> {
        let mut mission = self
            .store
            .get_mission(mission_id)?
            .ok_or_else(|| anyhow!("mission not found"))?;
        ensure!(mission.project_path == self.project_path, "wrong project");
        for task in self.store.list_mission_tasks(mission_id)? {
            self.store.update_mission_task_status(&task.id, "aborted")?;
            if cleanup {
                let _ = self.cleanup(&task);
            }
        }
        mission.status = "aborted".into();
        mission.updated_at = Utc::now().timestamp();
        self.store.update_mission(&mission)?;
        Ok(())
    }

    pub fn preview_race(&self, mission: &str, pick: &str) -> Result<RacePreview> {
        let root = Path::new(&self.project_path);
        let record = self
            .store
            .get_mission(mission)?
            .context("missing mission")?;
        ensure!(
            record.project_path == self.project_path
                && !matches!(record.status.as_str(), "aborted" | "done"),
            "inactive mission or wrong project"
        );
        let tasks = self.store.list_mission_tasks(mission)?;
        let task = if let Some(task) = tasks.iter().find(|t| t.id == pick) {
            task
        } else {
            let mut matching = tasks.iter().filter(|t| t.title == pick);
            let task = matching.next().context("unknown task")?;
            ensure!(matching.next().is_none(), "ambiguous task");
            task
        };
        ensure!(
            matches!(task.status.as_str(), "review" | "done"),
            "unfinished task"
        );
        let owner = self.owner(task)?;
        let head = detached(root, Path::new(&task.worktree_path))?;
        crate::security::WardenRunner::scan_worktree_for_secrets_with_refresh(
            Path::new(&task.worktree_path),
            true,
        )?;
        let patch = run(
            root,
            false,
            r#"
test "$(git symbolic-ref HEAD)" = "$2"
test "$(git rev-parse HEAD)" = "$3"
cd "$1"
test "$(git rev-parse HEAD)" = "$4"
git merge-base --is-ancestor "$3" "$4"
export GIT_INDEX_FILE=/tmp/index GIT_OBJECT_DIRECTORY=/tmp/objects GIT_ALTERNATE_OBJECT_DIRECTORIES="$root/.git/objects"
mkdir /tmp/objects
git read-tree "$3"
git add -N -- .
git diff --binary --no-ext-diff --no-textconv --no-color --src-prefix=a/ --dst-prefix=b/ "$3" --
"#,
            &[&task.worktree_path, &owner.branch, &owner.base, &head],
            None,
        )?;
        ensure!(patch.starts_with("diff --git "), "no valid patch");
        Ok(RacePreview {
            task_id: task.id.clone(),
            head,
            mission: mission.into(),
            owner,
            patch,
        })
    }

    pub fn merge_race(&self, mission: &str, pick: &str) -> Result<MissionTask> {
        let p = self.preview_race(mission, pick)?;
        self.apply_race(p)
    }

    pub fn apply_race(&self, p: RacePreview) -> Result<MissionTask> {
        let mission_id = &p.mission;
        let tasks = self.store.list_mission_tasks(mission_id)?;
        let winner = tasks
            .iter()
            .find(|t| t.id == p.task_id)
            .context("missing winner")?
            .clone();
        ensure!(
            self.preview_race(mission_id, &winner.id)? == p,
            "stale preview"
        );
        ensure!(self.owner(&winner)? == p.owner);
        run(
            Path::new(&self.project_path),
            true,
            r#"
git diff --no-ext-diff --no-textconv --quiet "$2" --
git diff --cached --no-ext-diff --no-textconv --quiet "$2" --
git apply --check --index -- "$6"
verify_link "$3" "$4" "$5"
test "$(git -C "$3" rev-parse HEAD)" = "$4"
test "$(git symbolic-ref HEAD)" = "$1"
test "$(git rev-parse HEAD)" = "$2"
git apply -- "$6"
"#,
            &[
                &p.owner.branch,
                &p.owner.base,
                &winner.worktree_path,
                &p.head,
                &p.owner.link_ids(),
            ],
            Some(&p.patch),
        )?;
        for task in &tasks {
            let status = if task.id == winner.id {
                "done"
            } else {
                "aborted"
            };
            self.store.update_mission_task_status(&task.id, status)?;
            if task.id != winner.id {
                let _ = self.cleanup(task);
            }
        }
        if let Some(mut mission) = self.store.get_mission(mission_id)? {
            mission.status = "done".into();
            mission.updated_at = Utc::now().timestamp();
            self.store.update_mission(&mission)?;
        }
        let _ = self.cleanup(&winner);
        Ok(winner)
    }
    fn prepare(&self, mission: &str, id: &str) -> Result<String> {
        let root = Path::new(&self.project_path);
        if !root.try_exists()? {
            std::fs::create_dir(root)?;
        }
        identity(root)?;
        let path = destination(root, id)?;
        let wt = path.to_str().context("invalid path")?;
        if root
            .join(".git")
            .symlink_metadata()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            for dir in [root.join(".quel"), root.join(".quel/race"), path.clone()] {
                if !dir.try_exists()? {
                    std::fs::create_dir(&dir)?;
                }
                identity(&dir)?;
            }
            return Ok(wt.into());
        }
        let repository = repo(root)?;
        let out = run(
            root,
            true,
            r#"
test ! -e "$1" && test ! -L "$1" || exit 1
branch=$(git symbolic-ref HEAD)
base=$(git rev-parse HEAD)
git worktree add --quiet --detach "$1" "$base"
printf '%s\n%s\n' "$branch" "$base"
"#,
            &[wt],
            None,
        )?;
        let (branch, base) = out
            .trim_end()
            .split_once('\n')
            .context("invalid worktree result")?;
        let mut owner = Owner {
            mission: mission.into(),
            root: self.project_path.clone(),
            repository,
            branch: branch.into(),
            base: base.into(),
            links: vec![],
            digest: String::new(),
        };
        ensure!(detached(root, &path)? == base);
        owner.links = links(root, &path)?;
        owner.digest = digest(root, wt)?;
        self.store
            .set_setting(&format!("race-owner:{id}"), &serde_json::to_string(&owner)?)?;
        Ok(wt.into())
    }

    fn owner(&self, t: &MissionTask) -> Result<Owner> {
        let owner: Owner = serde_json::from_str(
            &self
                .store
                .get_setting(&format!("race-owner:{}", t.id))?
                .context("unowned worktree")?,
        )?;
        let root = Path::new(&self.project_path);
        ensure!(
            owner.root == self.project_path
                && owner.mission == t.mission_id
                && owner.repository == repo(root)?
        );
        let path = destination(root, &t.id)?;
        ensure!(
            path.to_str() == Some(&t.worktree_path) && links(root, &path)? == owner.links,
            "worktree changed"
        );
        Ok(owner)
    }

    fn cleanup(&self, t: &MissionTask) -> Result<()> {
        let root = Path::new(&self.project_path);
        ensure!(
            matches!(t.status.as_str(), "done" | "review" | "queued"),
            "worker may still be active"
        );
        let owner = self.owner(t)?;
        ensure!(detached(root, Path::new(&t.worktree_path))? == owner.base);
        run(
            root,
            true,
            r#"
git merge-base --is-ancestor "$2" HEAD
cd "$1"
test "$(git rev-parse HEAD)" = "$2"
status=$(git status --porcelain --ignored --untracked-files=all --ignore-submodules=none)
test -z "$status"
cd "$root"
admin="$root/.git/worktrees/$(basename "$1")"
verify_link "$1" "$2" "$3"
set -o pipefail
registrations=$(git worktree list --porcelain | grep -Fxc "worktree $1")
test "$registrations" = 1
current=$(tar -cf - --sort=name -- "$1" "$admin" | sha256sum)
test "$current" = "$4"
git worktree remove -- "$1"
"#,
            &[
                &t.worktree_path,
                &owner.base,
                &owner.link_ids(),
                owner.digest.trim_end(),
            ],
            None,
        )?;
        Ok(())
    }
}

use super::contained_git::{identity, repo, run};
use anyhow::{Context, ensure};

#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Owner {
    mission: String,
    root: String,
    repository: [(u64, u64); 2],
    branch: String,
    base: String,
    links: Vec<(u64, u64)>,
    digest: String,
}

impl Owner {
    fn link_ids(&self) -> String {
        self.links
            .iter()
            .map(|(dev, ino)| format!("{dev}:{ino}"))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct RacePreview {
    head: String,
    task_id: String,
    mission: String,
    owner: Owner,
    patch: String,
}
impl RacePreview {
    pub fn task_id(&self) -> &str {
        &self.task_id
    }
    pub fn patch(&self) -> &str {
        &self.patch
    }
}

fn destination(root: &Path, id: &str) -> Result<PathBuf> {
    let uuid = id
        .strip_prefix("mtask:")
        .context("invalid task")?
        .parse::<uuid::Uuid>()?;
    let path = root.join(format!(".quel/race/mtask-{uuid}"));
    for dir in [
        root.join(".quel"),
        root.join(".quel/race"),
        root.join(".git/worktrees"),
    ] {
        match dir.symlink_metadata() {
            Ok(m) => {
                ensure!(m.is_dir());
                identity(&dir)?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(path)
}

fn detached(root: &Path, path: &Path) -> Result<String> {
    let head = root
        .join(".git/worktrees")
        .join(path.file_name().context("no name")?)
        .join("HEAD");
    identity(&head)?;
    ensure!(head.is_file() && head.metadata()?.len() <= 65);
    let raw = std::fs::read_to_string(head)?;
    let oid = raw.strip_suffix('\n').context("invalid HEAD")?;
    ensure!(
        matches!(oid.len(), 40 | 64) && oid.bytes().all(|b| b.is_ascii_hexdigit()),
        "not detached"
    );
    Ok(oid.into())
}

fn links(root: &Path, path: &Path) -> Result<Vec<(u64, u64)>> {
    let admin = root
        .join(".git/worktrees")
        .join(path.file_name().context("no name")?);
    let dot = path.join(".git");
    let mut ids = vec![identity(path)?, identity(&admin)?];
    for (p, value) in [
        (dot.clone(), format!("gitdir: {}", admin.display())),
        (admin.join("gitdir"), dot.display().to_string()),
        (admin.join("commondir"), "../..".into()),
    ] {
        ids.push(identity(&p)?);
        ensure!(
            p.is_file()
                && std::fs::metadata(&p)?.len() < 8192
                && std::fs::read_to_string(p)? == format!("{value}\n"),
            "unexpected Git metadata"
        );
    }
    Ok(ids)
}

// Include ignored files, index flags and the detached reflog. Any uncertainty
// (including an interrupted creation without a stored digest) retains the tree.
fn digest(root: &Path, wt: &str) -> Result<String> {
    let value = run(
        root,
        false,
        r#"
set -o pipefail
tar -cf - --sort=name -- "$1" "$root/.git/worktrees/$(basename "$1")" | sha256sum
"#,
        &[wt],
        None,
    )?;
    ensure!(value.len() == 68 && value.ends_with("  -\n"));
    Ok(value)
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
    #[test]
    fn owned_race_restart_cancel_and_patch() {
        use std::fs;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let git = |cwd: &Path, args: &[&str]| {
            assert!(
                crate::security::safe_git_command()
                    .current_dir(cwd)
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        };
        git(root, &["init", "-q"]);
        git(root, &["config", "user.name", "Test"]);
        git(root, &["config", "user.email", "test@example.org"]);
        fs::write(root.join("tracked"), "base").unwrap();
        git(root, &["add", "."]);
        git(root, &["commit", "-qm", "base"]);
        let store = QuelStore::open_in_memory().unwrap();
        let start = || MissionRunner::new(store.clone(), root.to_str().unwrap(), "@bot");
        let runner = start();
        let mission = runner.start(MissionMode::Race, "fixture").unwrap();
        let create = || {
            let id = QuelStore::new_mission_task_id();
            let worktree_path = runner.prepare(&mission.id, &id).unwrap();
            let t = MissionTask {
                id,
                worktree_path,
                mission_id: mission.id.clone(),
                title: "fixture".into(),
                bot_handle: "@bot".into(),
                thread_id: String::new(),
                file_scope: String::new(),
                status: "review".into(),
                race_group: String::new(),
                created_at: 0,
                updated_at: 0,
            };
            store.insert_mission_task(&t).unwrap();
            t
        };
        let clean = create();
        let pending = create();
        let wt = Path::new(&pending.worktree_path);
        let original = fs::read(wt.join(".git")).unwrap();
        fs::write(wt.join(".git"), "gitdir: /invalid").unwrap();
        assert!(runner.cleanup(&pending).is_err());
        fs::write(wt.join(".git"), original).unwrap();
        fs::write(wt.join("new"), "first").unwrap();
        assert!(runner.cleanup(&pending).is_err());
        let preview = runner.preview_race(&mission.id, &pending.id).unwrap();
        fs::write(wt.join("new"), "second").unwrap();
        assert!(runner.apply_race(preview).is_err());
        assert!(!root.join("new").exists());
        assert!(runner.preview_race(&mission.id, "fixture").is_err());
        fs::write(root.join("tracked"), "dirty").unwrap();
        assert!(start().merge_race(&mission.id, &pending.id).is_err());
        assert_eq!(fs::read(root.join("tracked")).unwrap(), b"dirty");
        fs::write(root.join("tracked"), "base").unwrap();
        git(wt, &["add", "new"]);
        git(wt, &["commit", "-qm", "unpublished"]);
        start().merge_race(&mission.id, &pending.id).unwrap();
        assert_eq!(fs::read(root.join("new")).unwrap(), b"second");
        assert!(wt.exists());
        assert!(!Path::new(&clean.worktree_path).exists());
        start().abort(&mission.id).unwrap();
        assert!(wt.join("new").exists());
        let outside = tempfile::tempdir().unwrap();
        fs::rename(root.join(".quel/race"), root.join(".quel/saved")).unwrap();
        std::os::unix::fs::symlink(outside.path(), root.join(".quel/race")).unwrap();
        assert!(
            runner
                .prepare(&mission.id, &QuelStore::new_mission_task_id())
                .is_err()
        );
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    }
}
