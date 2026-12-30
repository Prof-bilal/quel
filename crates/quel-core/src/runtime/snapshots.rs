//! Invisible Auto-WIP Git Snapshots (`refs/quel/snapshots/<thread>/<turn>`), deterministic
//! end-of-turn `Files Changed` stats (`git diff --numstat`), Right Diff Side Panel hunk loader,
//! cross-worktree Conflict Radar, and Denial-Loop Circuit Breaker.

use crate::security::safe_git_command;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// Maximum consecutive identical tool/Warden denials before tripping the circuit breaker.
pub const MAX_CONSECUTIVE_DENIALS: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangedFileKind {
    Added,
    Modified,
    Deleted,
    Renamed,
}

impl ChangedFileKind {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Added => "[A]",
            Self::Modified => "[M]",
            Self::Deleted => "[D]",
            Self::Renamed => "[R]",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedFileStat {
    pub path: String,
    pub kind: ChangedFileKind,
    pub added: u32,
    pub removed: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnFilesSummary {
    pub snapshot_ref: String,
    pub worktree: String,
    pub files: Vec<ChangedFileStat>,
    pub total_added: u32,
    pub total_removed: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffHunk {
    pub header: String,
    pub lines: Vec<String>,
}

/// Cross-worktree file collision detected by the Conflict Radar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeConflict {
    pub file_path: String,
    pub bots: Vec<String>,
}

/// Trips after 3 consecutive identical tool/Warden denials in a turn so agents never spin
/// burning tokens on a blocked operation (fixes Codex #50767 / infinite retry loops).
#[derive(Debug, Default, Clone)]
pub struct DenialLoopBreaker {
    last_signature: String,
    consecutive: u32,
}

impl DenialLoopBreaker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a denial signature; returns `Some(reason)` when the breaker trips (`>= 3`).
    pub fn record_denial(&mut self, tool: &str, reason: &str) -> Option<String> {
        let sig = format!("{}:{}", tool.trim().to_ascii_lowercase(), reason.trim());
        if sig == self.last_signature {
            self.consecutive += 1;
        } else {
            self.last_signature = sig;
            self.consecutive = 1;
        }
        if self.consecutive >= MAX_CONSECUTIVE_DENIALS {
            Some(format!(
                "Denial-loop circuit breaker tripped: `{tool}` denied {} consecutive times ({reason}). Pausing turn to prevent token burn.",
                self.consecutive
            ))
        } else {
            None
        }
    }

    /// Reset counter whenever a non-denied tool call succeeds.
    pub fn record_success(&mut self) {
        self.last_signature.clear();
        self.consecutive = 0;
    }
}

fn sanitize_ref_segment(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() {
        "main".into()
    } else {
        clean.chars().take(48).collect()
    }
}

/// Capture an invisible pre-turn WIP snapshot without touching the working tree or index.
/// Stores `git stash create` (or `HEAD` when clean) under `refs/quel/snapshots/<thread>/<turn>`.
pub fn capture_pre_turn_snapshot(worktree: &Path, thread_id: &str, turn_id: u64) -> Option<String> {
    let inside = safe_git_command()
        .args(["rev-parse", "--is-inside-work-tree"])
        .current_dir(worktree)
        .output()
        .ok()?;
    if !inside.status.success() {
        return None;
    }
    let stash = safe_git_command()
        .args(["stash", "create"])
        .current_dir(worktree)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let commit = if !stash.is_empty() {
        stash
    } else {
        safe_git_command()
            .args(["rev-parse", "HEAD"])
            .current_dir(worktree)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())?
    };
    let ref_name = format!(
        "refs/quel/snapshots/{}/turn-{}",
        sanitize_ref_segment(thread_id),
        turn_id
    );
    let updated = safe_git_command()
        .args(["update-ref", &ref_name, &commit])
        .current_dir(worktree)
        .output()
        .ok()?;
    if updated.status.success() {
        Some(ref_name)
    } else {
        Some(commit)
    }
}

/// Deterministically compute all files added, modified, or deleted since `base_ref`
/// using `git diff --numstat` + `git status --porcelain` (never trusting LLM self-reports).
pub fn compute_files_changed_since(worktree: &Path, base_ref: &str) -> TurnFilesSummary {
    let mut map: BTreeMap<String, ChangedFileStat> = BTreeMap::new();

    if let Ok(out) = safe_git_command()
        .args(["diff", "--numstat", base_ref])
        .current_dir(worktree)
        .output()
        && out.status.success()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let mut parts = line.split('\t');
            let Some(a_str) = parts.next() else { continue };
            let Some(r_str) = parts.next() else { continue };
            let Some(path) = parts.next() else { continue };
            let added = a_str.parse::<u32>().unwrap_or(0);
            let removed = r_str.parse::<u32>().unwrap_or(0);
            let kind = if removed > 0 && added == 0 && !worktree.join(path).exists() {
                ChangedFileKind::Deleted
            } else {
                ChangedFileKind::Modified
            };
            map.insert(
                path.to_string(),
                ChangedFileStat {
                    path: path.to_string(),
                    kind,
                    added,
                    removed,
                },
            );
        }
    }

    // Include newly created untracked files (`?? path`) so `[A]` shows accurate line counts.
    if let Ok(out) = safe_git_command()
        .args(["status", "--porcelain"])
        .current_dir(worktree)
        .output()
        && out.status.success()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if let Some(rel) = line.strip_prefix("?? ") {
                let rel = rel.trim().trim_matches('"');
                if rel.is_empty() || map.contains_key(rel) {
                    continue;
                }
                let added = std::fs::read_to_string(worktree.join(rel))
                    .map(|s| s.lines().count() as u32)
                    .unwrap_or(0);
                map.insert(
                    rel.to_string(),
                    ChangedFileStat {
                        path: rel.to_string(),
                        kind: ChangedFileKind::Added,
                        added,
                        removed: 0,
                    },
                );
            }
        }
    }

    let files: Vec<ChangedFileStat> = map.into_values().collect();
    let total_added = files.iter().map(|f| f.added).sum();
    let total_removed = files.iter().map(|f| f.removed).sum();
    TurnFilesSummary {
        snapshot_ref: base_ref.to_string(),
        worktree: worktree.to_string_lossy().into_owned(),
        files,
        total_added,
        total_removed,
    }
}

/// Load structured unified diff hunks for a single file (including newly created untracked files)
/// for the Right Diff Side Panel.
pub fn load_file_diff_hunks(worktree: &Path, base_ref: &str, file_path: &str) -> Vec<DiffHunk> {
    let diff_text = safe_git_command()
        .args(["diff", "-U3", base_ref, "--", file_path])
        .current_dir(worktree)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();

    let mut hunks = parse_unified_diff_hunks(&diff_text);
    if hunks.is_empty() {
        let full = worktree.join(file_path);
        if full.is_file()
            && let Ok(content) = std::fs::read_to_string(&full)
        {
            let added_lines: Vec<String> =
                content.lines().take(200).map(|l| format!("+{l}")).collect();
            let count = added_lines.len();
            hunks.push(DiffHunk {
                header: format!("@@ -0,0 +1,{count} @@ (new file)"),
                lines: added_lines,
            });
        }
    }
    hunks
}

pub fn parse_unified_diff_hunks(diff: &str) -> Vec<DiffHunk> {
    let mut hunks = Vec::new();
    let mut cur: Option<DiffHunk> = None;
    for line in diff.lines() {
        if line.starts_with("@@") {
            if let Some(h) = cur.take() {
                hunks.push(h);
            }
            cur = Some(DiffHunk {
                header: line.to_string(),
                lines: Vec::new(),
            });
        } else if let Some(h) = cur.as_mut() {
            if line.starts_with("diff --git ") {
                if let Some(done) = cur.take() {
                    hunks.push(done);
                }
            } else {
                h.lines.push(line.to_string());
            }
        }
    }
    if let Some(h) = cur {
        hunks.push(h);
    }
    hunks
}

/// Atomically restore tracked files in `worktree` back to `base_ref` (`[u] Undo turn`).
pub fn undo_turn_snapshot(worktree: &Path, base_ref: &str) -> Result<String> {
    let out = safe_git_command()
        .args(["checkout", base_ref, "--", "."])
        .current_dir(worktree)
        .output()
        .context("failed to execute git checkout for turn undo")?;
    if !out.status.success() {
        anyhow::bail!(
            "undo failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(format!("Restored worktree files to snapshot `{base_ref}`"))
}

/// Revert a single file back to `base_ref` (`[r] Revert File` in Right Diff Side Panel).
pub fn revert_single_file(worktree: &Path, base_ref: &str, file_path: &str) -> Result<()> {
    let out = safe_git_command()
        .args(["checkout", base_ref, "--", file_path])
        .current_dir(worktree)
        .output()
        .context("failed to execute git checkout for single file revert")?;
    if !out.status.success() {
        // If file didn't exist in base_ref (newly added), remove it safely inside worktree.
        let target = worktree.join(file_path);
        if target.is_file() {
            let root_canon = std::fs::canonicalize(worktree)?;
            let target_canon = std::fs::canonicalize(&target)?;
            if target_canon.starts_with(&root_canon) {
                std::fs::remove_file(&target_canon)?;
                return Ok(());
            }
        }
        anyhow::bail!(
            "revert failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

/// Cross-worktree Conflict Radar: detects files modified by 2+ parallel bots in separate worktrees.
pub fn detect_cross_worktree_conflicts(worktrees: &[(&str, &Path)]) -> Vec<WorktreeConflict> {
    let mut file_to_bots: HashMap<String, Vec<String>> = HashMap::new();
    for (bot, wt) in worktrees {
        if let Ok(out) = safe_git_command()
            .args(["status", "--porcelain"])
            .current_dir(wt)
            .output()
            && out.status.success()
        {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let path = line.get(3..).unwrap_or("").trim().trim_matches('"');
                if !path.is_empty() {
                    let entry = file_to_bots.entry(path.to_string()).or_default();
                    let b = (*bot).to_string();
                    if !entry.contains(&b) {
                        entry.push(b);
                    }
                }
            }
        }
    }
    let mut conflicts: Vec<WorktreeConflict> = file_to_bots
        .into_iter()
        .filter(|(_, bots)| bots.len() >= 2)
        .map(|(file_path, bots)| WorktreeConflict { file_path, bots })
        .collect();
    conflicts.sort_by(|a, b| a.file_path.cmp(&b.file_path));
    conflicts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denial_loop_breaker_trips_at_three_and_resets_on_success() {
        let mut breaker = DenialLoopBreaker::new();
        assert!(
            breaker
                .record_denial("run_shell", "outside worktree")
                .is_none()
        );
        assert!(
            breaker
                .record_denial("run_shell", "outside worktree")
                .is_none()
        );
        let tripped = breaker.record_denial("run_shell", "outside worktree");
        assert!(tripped.is_some());
        breaker.record_success();
        assert!(
            breaker
                .record_denial("run_shell", "outside worktree")
                .is_none()
        );
    }

    #[test]
    fn snapshot_diff_and_undo_roundtrip_in_temp_git_repo() {
        let dir = std::env::temp_dir().join(format!("quel-snap-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let _ = safe_git_command()
            .args(["init", "-q"])
            .current_dir(&dir)
            .status();
        let _ = safe_git_command()
            .args(["config", "user.email", "test@quel.sh"])
            .current_dir(&dir)
            .status();
        let _ = safe_git_command()
            .args(["config", "user.name", "Quel Test"])
            .current_dir(&dir)
            .status();
        std::fs::write(dir.join("app.rs"), "fn main() {}\n").unwrap();
        let _ = safe_git_command()
            .args(["add", "app.rs"])
            .current_dir(&dir)
            .status();
        let _ = safe_git_command()
            .args(["commit", "-q", "-m", "init"])
            .current_dir(&dir)
            .status();

        let snap = capture_pre_turn_snapshot(&dir, "direct:@builder", 42).unwrap();
        assert!(snap.starts_with("refs/quel/snapshots/"));

        std::fs::write(
            dir.join("app.rs"),
            "fn main() {\n    println!(\"hi\");\n}\n",
        )
        .unwrap();
        std::fs::write(dir.join("new_file.rs"), "pub fn helper() {}\n").unwrap();

        let summary = compute_files_changed_since(&dir, &snap);
        assert_eq!(summary.files.len(), 2);
        assert!(
            summary
                .files
                .iter()
                .any(|f| f.path == "app.rs" && f.kind == ChangedFileKind::Modified)
        );
        assert!(
            summary
                .files
                .iter()
                .any(|f| f.path == "new_file.rs" && f.kind == ChangedFileKind::Added)
        );

        let hunks = load_file_diff_hunks(&dir, &snap, "app.rs");
        assert_eq!(hunks.len(), 1);
        assert!(hunks[0].lines.iter().any(|l| l.contains("println!")));

        undo_turn_snapshot(&dir, &snap).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("app.rs")).unwrap(),
            "fn main() {}\n"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
