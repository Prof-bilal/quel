//! Universal Dynamic `/split` Sub-Agent Engine (`SplitPlan`).
//!
//! - Builds `.quel/context-pack.md` once for byte-identical cached prefixes across workers.
//! - Enforces Rust safety invariants: anti-over-split (`Solo` when `< 2` orthogonal steps),
//!   path-overlap forcing `SharedSeq`, and 8 GB RAM concurrency caps (max 3 RO / max 2 Write).
//! - Keeps sub-agents strictly out of the right-side `THREADS` sidebar.
//! - Emits compact `<= 8`-line receipts to `.quel/split/<run_id>/step_<n>.md` and `.quel/progress.md`.

use crate::abilities::{AbilityEngine, AbilityScope, RouteDecision};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const MAX_READ_ONLY_WORKERS: usize = 3;
pub const MAX_WRITE_WORKTREE_WORKERS: usize = 2;
pub const MAX_RECEIPT_LINES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SplitMode {
    Solo,
    #[default]
    Split,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SplitKind {
    ReadOnlyParallel,
    #[default]
    WriteSequential,
    Hybrid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ConvergenceMode {
    #[default]
    SynthesizeReceipts,
    BlackBoxVerify,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SubAgentIsolation {
    #[default]
    SharedSeq,
    Worktree,
}

impl SubAgentIsolation {
    pub fn tag(self) -> &'static str {
        match self {
            Self::SharedSeq => "seq",
            Self::Worktree => "worktree",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitStep {
    pub title: String,
    pub ability: String,
    pub bot_name: String,
    pub task_prompt: String,
    #[serde(default)]
    pub angle: Option<String>,
    #[serde(default)]
    pub exclude_overlap: Option<String>,
    #[serde(default)]
    pub read_only: bool,
    #[serde(default)]
    pub owned_paths: Vec<String>,
    #[serde(default)]
    pub isolation: SubAgentIsolation,
    #[serde(default = "default_max_turns")]
    pub max_turns: u8,
}

fn default_max_turns() -> u8 {
    6
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitPlan {
    #[serde(default)]
    pub mode: SplitMode,
    #[serde(default)]
    pub kind: SplitKind,
    #[serde(default)]
    pub context_pack_path: String,
    #[serde(default)]
    pub steps: Vec<SplitStep>,
    #[serde(default)]
    pub convergence: ConvergenceMode,
}

impl SplitPlan {
    pub fn parse_json(raw: &str) -> Result<Self> {
        let trimmed = raw
            .trim()
            .strip_prefix("```json")
            .or_else(|| raw.trim().strip_prefix("```"))
            .and_then(|s| s.strip_suffix("```"))
            .unwrap_or(raw)
            .trim();
        let parsed: Self = serde_json::from_str(trimmed)?;
        Ok(validate_and_normalize_plan(parsed))
    }

    pub fn should_skip_dock(&self) -> bool {
        self.mode == SplitMode::Solo || self.steps.len() < 2
    }
}

/// Apply all Rust safety invariants to a planned `SplitPlan`:
/// 1. Anti-over-split gate: `< 2` steps forces `SplitMode::Solo`.
/// 2. Overlapping `owned_paths` across writable steps forces `SubAgentIsolation::SharedSeq`.
/// 3. 8 GB RAM caps: max 3 `ReadOnly` workers (never worktrees); max 2 `Write` worktrees.
pub fn validate_and_normalize_plan(mut plan: SplitPlan) -> SplitPlan {
    if plan.mode == SplitMode::Solo || plan.steps.len() < 2 {
        plan.mode = SplitMode::Solo;
        return plan;
    }

    // Read-only workers never allocate git worktrees.
    for step in &mut plan.steps {
        if step.read_only {
            step.isolation = SubAgentIsolation::SharedSeq;
        }
        if step.max_turns == 0 {
            step.max_turns = default_max_turns();
        }
    }

    // Enforce 8 GB RAM concurrency caps (max 3 RO, max 2 Write worktrees; keep order).
    let mut ro_count = 0usize;
    let mut write_count = 0usize;
    plan.steps.retain(|s| {
        if s.read_only {
            if ro_count < MAX_READ_ONLY_WORKERS {
                ro_count += 1;
                true
            } else {
                false
            }
        } else {
            write_count += 1;
            true
        }
    });

    // If any two writable steps have overlapping owned_paths, force SharedSeq on all writable steps.
    let mut has_overlap = false;
    let write_indices: Vec<usize> = plan
        .steps
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.read_only)
        .map(|(i, _)| i)
        .collect();
    'outer: for i in 0..write_indices.len() {
        for j in (i + 1)..write_indices.len() {
            let a = &plan.steps[write_indices[i]].owned_paths;
            let b = &plan.steps[write_indices[j]].owned_paths;
            if paths_overlap(a, b) {
                has_overlap = true;
                break 'outer;
            }
        }
    }

    if has_overlap {
        for &idx in &write_indices {
            plan.steps[idx].isolation = SubAgentIsolation::SharedSeq;
        }
    } else {
        // Cap simultaneous worktrees at MAX_WRITE_WORKTREE_WORKERS (2).
        let mut wt_used = 0usize;
        for &idx in &write_indices {
            if plan.steps[idx].isolation == SubAgentIsolation::Worktree {
                if wt_used < MAX_WRITE_WORKTREE_WORKERS {
                    wt_used += 1;
                } else {
                    plan.steps[idx].isolation = SubAgentIsolation::SharedSeq;
                }
            }
        }
    }

    plan.kind = if write_count == 0 {
        SplitKind::ReadOnlyParallel
    } else if ro_count == 0 {
        SplitKind::WriteSequential
    } else {
        SplitKind::Hybrid
    };

    if plan.steps.len() < 2 {
        plan.mode = SplitMode::Solo;
    }

    plan
}

fn paths_overlap(a: &[String], b: &[String]) -> bool {
    if a.is_empty() || b.is_empty() {
        return true;
    }
    let norm_a: Vec<String> = a.iter().map(|p| normalize_rel_path(p)).collect();
    let norm_b: Vec<String> = b.iter().map(|p| normalize_rel_path(p)).collect();
    if norm_a.iter().any(|p| p.is_empty()) || norm_b.iter().any(|p| p.is_empty()) {
        return true;
    }
    for pa in &norm_a {
        for pb in &norm_b {
            if single_path_overlaps(pa, pb) {
                return true;
            }
        }
    }
    false
}

fn single_path_overlaps(a: &str, b: &str) -> bool {
    let (a_prefix, a_has_glob) = split_glob_prefix(a);
    let (b_prefix, b_has_glob) = split_glob_prefix(b);

    // A root-level glob like `*`, `**`, `*.rs` overlaps with everything.
    if (a_has_glob && a_prefix.is_empty()) || (b_has_glob && b_prefix.is_empty()) {
        return true;
    }

    if !a_has_glob && !b_has_glob {
        return a == b || is_dir_prefix(a, b) || is_dir_prefix(b, a);
    }

    // At least one side is a glob pattern. Compare conservatively using the
    // static prefix before the first glob metacharacter.
    glob_prefix_overlaps(a_prefix, a_has_glob, b_prefix, b_has_glob)
}

fn split_glob_prefix(p: &str) -> (&str, bool) {
    match p.find(['*', '?', '[']) {
        Some(idx) => (&p[..idx], true),
        None => (p, false),
    }
}

fn is_dir_prefix(parent: &str, child: &str) -> bool {
    let parent = parent.trim_end_matches('/');
    !parent.is_empty()
        && child
            .strip_prefix(parent)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn glob_prefix_overlaps(a: &str, a_glob: bool, b: &str, b_glob: bool) -> bool {
    let a_dir = a.trim_end_matches('/');
    let b_dir = b.trim_end_matches('/');

    if a_dir == b_dir || is_dir_prefix(a_dir, b_dir) || is_dir_prefix(b_dir, a_dir) {
        return true;
    }

    // If a glob prefix does not end on a `/` boundary (e.g. `src/db*` -> `src/db`),
    // it can match any sibling path starting with that raw prefix (e.g. `src/db2/mod.rs`).
    if a_glob && !a.ends_with('/') && b.starts_with(a) {
        return true;
    }
    if b_glob && !b.ends_with('/') && a.starts_with(b) {
        return true;
    }

    false
}

fn normalize_rel_path(p: &str) -> String {
    let mut s = p.trim().replace('\\', "/");
    while let Some(rest) = s.strip_prefix("./") {
        s = rest.to_string();
    }
    while let Some(rest) = s.strip_prefix('/') {
        s = rest.to_string();
    }
    while let Some(rest) = s.strip_suffix('/') {
        s = rest.to_string();
    }
    if s == "." {
        return String::new();
    }
    s.to_lowercase()
}

/// Detect imperative natural-language sub-agent delegation while ignoring descriptive mentions
/// (e.g., `"I want to build an app that uses agents"` or `"I am building an app with AI agents"`).
pub fn detect_natural_language_split_intent(prompt: &str) -> Option<String> {
    let trimmed = prompt.trim();
    let lower = trimmed.to_lowercase();

    // Ignore descriptive phrases mentioning building/making apps with agents.
    for descriptive in [
        "build an app that uses agents",
        "building an app with ai agents",
        "app that uses agents",
        "app with ai agents",
        "about agents",
        "explain agents",
    ] {
        if lower.contains(descriptive) {
            return None;
        }
    }

    for prefix in [
        "use agents to ",
        "use subagents to ",
        "use sub-agents to ",
        "split this across agents",
        "split across agents",
        "run parallel agents to ",
        "delegate to agents ",
    ] {
        if lower.starts_with(prefix) || lower.contains(&format!(" {prefix}")) {
            return Some(trimmed.to_string());
        }
    }
    None
}

/// Build `.quel/context-pack.md` once before planning/running workers so every worker shares a
/// byte-identical cached prefix slot.
pub fn build_context_pack(
    project_root: &Path,
    intent: &str,
    repo_skeleton: &str,
) -> Result<PathBuf> {
    let quel_dir = project_root.join(".quel");
    fs::create_dir_all(&quel_dir)?;
    let path = quel_dir.join("context-pack.md");

    let mission_section = fs::read_to_string(quel_dir.join("mission.md"))
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!("\n## Mission\n{}\n", s.trim()))
        .unwrap_or_default();

    let content = format!(
        "# Quel Context Pack\n\n## Intent\n{}\n\n## Repo Skeleton\n{}\n{}\n",
        intent.trim(),
        repo_skeleton.trim(),
        mission_section
    );
    // Keep compact (~1,200 tokens / ~4,800 chars cap)
    let capped: String = content.chars().take(4_800).collect();
    fs::write(&path, capped)?;
    Ok(path)
}

/// Bind each `SplitStep`'s ability through `AbilityEngine` into Slot 2 (after the shared Slot 1 prefix).
pub fn resolve_worker_prompt_slots(
    engine: &mut AbilityEngine,
    plan: &SplitPlan,
) -> Vec<(String, String)> {
    let always_names: Vec<String> = engine
        .list()
        .into_iter()
        .filter(|b| b.manifest.scope == AbilityScope::Always)
        .map(|b| b.manifest.name)
        .collect();
    let base_decision = RouteDecision {
        always_loaded: always_names.clone(),
        turn_loaded: Vec::new(),
        reason: "split-prefix".into(),
    };
    let shared_prefix = engine.render_cached_prefix_slot(&base_decision);

    plan.steps
        .iter()
        .map(|step| {
            let worker_decision = RouteDecision {
                always_loaded: always_names.clone(),
                turn_loaded: vec![step.ability.clone()],
                reason: format!("split-step:{}", step.title),
            };
            let suffix = engine.render_turn_suffix_slot(&worker_decision);
            (shared_prefix.clone(), suffix)
        })
        .collect()
}

/// Write a `<= 8`-line structured step receipt to `.quel/split/<run_id>/step_<n>.md`
/// and append a 1-line summary to `.quel/progress.md`.
pub fn write_step_receipt(
    project_root: &Path,
    run_id: &str,
    step_index: usize,
    title: &str,
    lines: &[String],
) -> Result<(PathBuf, Vec<String>)> {
    let run_dir = project_root.join(".quel").join("split").join(run_id);
    fs::create_dir_all(&run_dir)?;
    let receipt_path = run_dir.join(format!("step_{step_index}.md"));
    let capped: Vec<String> = lines.iter().take(MAX_RECEIPT_LINES).cloned().collect();
    fs::write(&receipt_path, format!("{}\n", capped.join("\n")))?;

    let progress_path = project_root.join(".quel").join("progress.md");
    let mut progress = fs::read_to_string(&progress_path).unwrap_or_default();
    let summary_line = capped.first().map(String::as_str).unwrap_or("completed");
    progress.push_str(&format!(
        "- [{run_id} #{step_index}] {title}: {summary_line}\n"
    ));
    fs::write(&progress_path, progress)?;

    Ok((receipt_path, capped))
}

/// Combine step receipts into one compact synthesis message for `#1 main`.
pub fn synthesize_receipts(receipts: &[(usize, String, Vec<String>)]) -> String {
    let mut out = format!("Split run complete ({} steps):\n", receipts.len());
    for (idx, title, lines) in receipts {
        let preview = lines
            .iter()
            .take(MAX_RECEIPT_LINES)
            .cloned()
            .collect::<Vec<_>>()
            .join(" | ");
        out.push_str(&format!("- #{idx} {title}: {preview}\n"));
    }
    out
}

/// Clean Phase 6 hook for `ConvergenceMode::BlackBoxVerify`.
pub fn black_box_verify_step(bot_name: &str) -> SplitStep {
    SplitStep {
        title: "Black-box verify".into(),
        ability: "review".into(),
        bot_name: bot_name.to_string(),
        task_prompt: "Run read-only black-box verification against the merged diff.".into(),
        angle: Some("qa-verify".into()),
        exclude_overlap: None,
        read_only: true,
        owned_paths: Vec::new(),
        isolation: SubAgentIsolation::SharedSeq,
        max_turns: 4,
    }
}

/// Build a sensible default 2–3 step editable roster when no planner JSON is provided yet.
pub fn build_default_roster(intent: &str, bots: &[String], context_pack_path: String) -> SplitPlan {
    let b0 = bots
        .first()
        .cloned()
        .unwrap_or_else(|| "@builder".to_string());
    let b1 = bots.get(1).cloned().unwrap_or_else(|| b0.clone());
    let lower = intent.to_lowercase();
    let is_research =
        lower.contains("research") || lower.contains("compare") || lower.contains("audit");
    if is_research {
        let b2 = bots.get(2).cloned().unwrap_or_else(|| b0.clone());
        validate_and_normalize_plan(SplitPlan {
            mode: SplitMode::Split,
            kind: SplitKind::ReadOnlyParallel,
            context_pack_path,
            convergence: ConvergenceMode::SynthesizeReceipts,
            steps: vec![
                SplitStep {
                    title: "Docs & specs".into(),
                    ability: "deep-research".into(),
                    bot_name: b0,
                    task_prompt: intent.to_string(),
                    angle: Some("official-docs".into()),
                    exclude_overlap: Some("skip opinion blogs".into()),
                    read_only: true,
                    owned_paths: Vec::new(),
                    isolation: SubAgentIsolation::SharedSeq,
                    max_turns: 4,
                },
                SplitStep {
                    title: "Failure modes".into(),
                    ability: "deep-research".into(),
                    bot_name: b1,
                    task_prompt: intent.to_string(),
                    angle: Some("contrarian-risks".into()),
                    exclude_overlap: Some("skip marketing summaries".into()),
                    read_only: true,
                    owned_paths: Vec::new(),
                    isolation: SubAgentIsolation::SharedSeq,
                    max_turns: 4,
                },
                SplitStep {
                    title: "Practical reality".into(),
                    ability: "deep-research".into(),
                    bot_name: b2,
                    task_prompt: intent.to_string(),
                    angle: Some("benchmarks-usage".into()),
                    exclude_overlap: None,
                    read_only: true,
                    owned_paths: Vec::new(),
                    isolation: SubAgentIsolation::SharedSeq,
                    max_turns: 4,
                },
            ],
        })
    } else {
        validate_and_normalize_plan(SplitPlan {
            mode: SplitMode::Split,
            kind: SplitKind::WriteSequential,
            context_pack_path,
            convergence: ConvergenceMode::BlackBoxVerify,
            steps: vec![
                SplitStep {
                    title: "Implement core".into(),
                    ability: "vibe-coder".into(),
                    bot_name: b0,
                    task_prompt: intent.to_string(),
                    angle: None,
                    exclude_overlap: None,
                    read_only: false,
                    owned_paths: vec!["src/".into()],
                    isolation: SubAgentIsolation::SharedSeq,
                    max_turns: 6,
                },
                SplitStep {
                    title: "Verify & review".into(),
                    ability: "review".into(),
                    bot_name: b1,
                    task_prompt: format!("Review changes for: {intent}"),
                    angle: Some("qa".into()),
                    exclude_overlap: None,
                    read_only: true,
                    owned_paths: Vec::new(),
                    isolation: SubAgentIsolation::SharedSeq,
                    max_turns: 4,
                },
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> PathBuf {
        let p = std::env::temp_dir().join(format!("quel-split-{}", uuid::Uuid::now_v7()));
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn validator_forces_shared_seq_on_overlap_and_caps_concurrency() {
        let plan = SplitPlan {
            mode: SplitMode::Split,
            kind: SplitKind::WriteSequential,
            context_pack_path: ".quel/context-pack.md".into(),
            convergence: ConvergenceMode::SynthesizeReceipts,
            steps: vec![
                SplitStep {
                    title: "a".into(),
                    ability: "vibe-coder".into(),
                    bot_name: "@b1".into(),
                    task_prompt: "a".into(),
                    angle: None,
                    exclude_overlap: None,
                    read_only: false,
                    owned_paths: vec!["src/auth".into()],
                    isolation: SubAgentIsolation::Worktree,
                    max_turns: 4,
                },
                SplitStep {
                    title: "b".into(),
                    ability: "vibe-coder".into(),
                    bot_name: "@b2".into(),
                    task_prompt: "b".into(),
                    angle: None,
                    exclude_overlap: None,
                    read_only: false,
                    owned_paths: vec!["src/auth/jwt.rs".into()],
                    isolation: SubAgentIsolation::Worktree,
                    max_turns: 4,
                },
                // 4 read-only steps -> capped at 3
                SplitStep {
                    title: "ro1".into(),
                    ability: "review".into(),
                    bot_name: "@r".into(),
                    task_prompt: "1".into(),
                    angle: None,
                    exclude_overlap: None,
                    read_only: true,
                    owned_paths: Vec::new(),
                    isolation: SubAgentIsolation::Worktree,
                    max_turns: 3,
                },
                SplitStep {
                    title: "ro2".into(),
                    ability: "review".into(),
                    bot_name: "@r".into(),
                    task_prompt: "2".into(),
                    angle: None,
                    exclude_overlap: None,
                    read_only: true,
                    owned_paths: Vec::new(),
                    isolation: SubAgentIsolation::SharedSeq,
                    max_turns: 3,
                },
                SplitStep {
                    title: "ro3".into(),
                    ability: "review".into(),
                    bot_name: "@r".into(),
                    task_prompt: "3".into(),
                    angle: None,
                    exclude_overlap: None,
                    read_only: true,
                    owned_paths: Vec::new(),
                    isolation: SubAgentIsolation::SharedSeq,
                    max_turns: 3,
                },
                SplitStep {
                    title: "ro4".into(),
                    ability: "review".into(),
                    bot_name: "@r".into(),
                    task_prompt: "4".into(),
                    angle: None,
                    exclude_overlap: None,
                    read_only: true,
                    owned_paths: Vec::new(),
                    isolation: SubAgentIsolation::SharedSeq,
                    max_turns: 3,
                },
            ],
        };

        let validated = validate_and_normalize_plan(plan);
        assert_eq!(
            validated.steps.iter().filter(|s| s.read_only).count(),
            MAX_READ_ONLY_WORKERS
        );
        for s in &validated.steps {
            assert_eq!(
                s.isolation,
                SubAgentIsolation::SharedSeq,
                "overlap or read_only must force SharedSeq"
            );
        }

        // Disjoint 3 write worktrees cap at 2 worktrees + 1 SharedSeq
        let disjoint = SplitPlan {
            mode: SplitMode::Split,
            kind: SplitKind::WriteSequential,
            context_pack_path: ".quel/context-pack.md".into(),
            convergence: ConvergenceMode::BlackBoxVerify,
            steps: ["src/a", "src/b", "src/c"]
                .iter()
                .map(|p| SplitStep {
                    title: p.to_string(),
                    ability: "vibe-coder".into(),
                    bot_name: "@b".into(),
                    task_prompt: p.to_string(),
                    angle: None,
                    exclude_overlap: None,
                    read_only: false,
                    owned_paths: vec![p.to_string()],
                    isolation: SubAgentIsolation::Worktree,
                    max_turns: 4,
                })
                .collect(),
        };
        let dv = validate_and_normalize_plan(disjoint);
        assert_eq!(
            dv.steps
                .iter()
                .filter(|s| s.isolation == SubAgentIsolation::Worktree)
                .count(),
            MAX_WRITE_WORKTREE_WORKERS
        );

        // Solo mode / < 2 steps skips dock
        let solo = validate_and_normalize_plan(SplitPlan {
            mode: SplitMode::Split,
            kind: SplitKind::ReadOnlyParallel,
            context_pack_path: String::new(),
            convergence: ConvergenceMode::SynthesizeReceipts,
            steps: vec![dv.steps[0].clone()],
        });
        assert!(solo.should_skip_dock());
    }

    #[test]
    fn natural_language_trigger_matches_imperative_and_ignores_descriptive() {
        assert!(
            detect_natural_language_split_intent("use agents to deep research Rust DBs").is_some()
        );
        assert!(detect_natural_language_split_intent("split this across agents for QA").is_some());
        assert!(
            detect_natural_language_split_intent("I am building an app with AI agents").is_none()
        );
        assert!(
            detect_natural_language_split_intent("I want to build an app that uses agents")
                .is_none()
        );
    }

    #[test]
    fn mock_readonly_parallel_receipts_cap_at_eight_lines_and_synthesize() {
        let dir = temp_dir();
        let mut receipts = Vec::new();
        for idx in 1..=3 {
            let lines: Vec<String> = (1..=12).map(|i| format!("finding {idx}.{i}")).collect();
            let (path, capped) =
                write_step_receipt(&dir, "run-1", idx, &format!("Angle {idx}"), &lines).unwrap();
            assert!(path.exists());
            assert_eq!(capped.len(), MAX_RECEIPT_LINES);
            receipts.push((idx, format!("Angle {idx}"), capped));
        }
        let synthesis = synthesize_receipts(&receipts);
        assert!(synthesis.contains("Split run complete (3 steps)"));
        assert!(synthesis.contains("Angle 1"));
        assert!(synthesis.contains("Angle 3"));
        let progress = fs::read_to_string(dir.join(".quel").join("progress.md")).unwrap();
        assert_eq!(progress.lines().count(), 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn paths_overlap_handles_globs_and_empty_owned_paths_conservatively() {
        // Empty owned_paths is treated as full-repo overlap.
        assert!(paths_overlap(&[], &["src/a.rs".into()]));
        assert!(paths_overlap(&["src/a.rs".into()], &[]));
        assert!(paths_overlap(&[], &[]));
        assert!(paths_overlap(&[".".into()], &["src/a.rs".into()]));

        // Glob patterns overlap with matching concrete paths and broader globs.
        assert!(paths_overlap(
            &["src/db/*".into()],
            &["src/db/mod.rs".into()]
        ));
        assert!(paths_overlap(&["src/**".into()], &["src/db/mod.rs".into()]));
        assert!(paths_overlap(&["src/db/mod.rs".into()], &["src/**".into()]));
        assert!(paths_overlap(&["*.rs".into()], &["src/lib.rs".into()]));
        assert!(paths_overlap(
            &["src/db*".into()],
            &["src/db2/mod.rs".into()]
        ));
        assert!(paths_overlap(
            &["./src/db/*".into()],
            &["src\\db\\mod.rs".into()]
        ));

        // Disjoint concrete paths and disjoint globs do NOT overlap.
        assert!(!paths_overlap(
            &["src/db/*".into()],
            &["src/db2/mod.rs".into()]
        ));
        assert!(!paths_overlap(
            &["src/auth/*".into()],
            &["src/billing/*".into()]
        ));
        assert!(!paths_overlap(&["crates/a".into()], &["crates/b".into()]));
    }
}
