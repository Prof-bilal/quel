//! Real diff-verified `/merge` helper.
//! Refuses fake merges when 0 commits or empty diffs exist.

use anyhow::{Context, Result};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergePreview {
    pub branch: String,
    pub commit_count: usize,
    pub diff_stat: String,
    pub touched_files: Vec<String>,
    pub has_conflicts: bool,
}

fn git(repo_root: &Path, args: &[&str]) -> Result<String> {
    let out = crate::security::safe_git_command()
        .arg("-C")
        .arg(repo_root)
        .args(args)
        .output()
        .with_context(|| format!("git {args:?}"))?;
    if !out.status.success() {
        anyhow::bail!(
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Validate and verify a git ref/branch name before passing it to git commands.
/// Rejects empty refs, leading `-` (option injection), `..` (range injection), whitespace/control chars,
/// and refs that fail `git rev-parse --verify --end-of-options <ref>`.
fn validate_and_verify_ref(repo_root: &Path, branch: &str) -> Result<String> {
    let target = branch.trim();
    if target.is_empty() {
        anyhow::bail!("Usage: /merge <branch|worktree>");
    }
    if target.starts_with('-')
        || target.contains("..")
        || target.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        anyhow::bail!("Invalid git ref `{target}`: unsafe characters or option prefix");
    }
    git(
        repo_root,
        &["rev-parse", "--verify", "--end-of-options", target],
    )
    .with_context(|| format!("Unknown or invalid git ref `{target}`"))?;
    Ok(target.to_string())
}

/// Preview a branch merge using real git counts, diff stat, touched files, and conflict detection.
pub fn preview_merge(repo_root: &Path, branch: &str) -> Result<MergePreview> {
    let target = validate_and_verify_ref(repo_root, branch)?;
    let range = format!("HEAD..{target}");
    let count_raw = git(
        repo_root,
        &["rev-list", "--count", "--end-of-options", &range, "--"],
    )?;
    let commit_count = count_raw.trim().parse::<usize>().unwrap_or(0);
    if commit_count == 0 {
        anyhow::bail!("Cannot merge `{target}`: 0 new commits relative to HEAD");
    }
    let diff_stat = git(
        repo_root,
        &["diff", "--stat", "--end-of-options", &range, "--"],
    )?;
    let files_raw = git(
        repo_root,
        &["diff", "--name-only", "--end-of-options", &range, "--"],
    )?;
    let touched_files: Vec<String> = files_raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    if touched_files.is_empty() {
        anyhow::bail!("Cannot merge `{target}`: empty diff relative to HEAD");
    }

    // Dry-run conflict check using `git merge-tree --write-tree` (non-destructive).
    let merge_tree = crate::security::safe_git_command()
        .arg("-C")
        .arg(repo_root)
        .args(["merge-tree", "--write-tree", "--", "HEAD", &target])
        .output();
    let has_conflicts = merge_tree.ok().is_some_and(|o| !o.status.success());

    Ok(MergePreview {
        branch: target,
        commit_count,
        diff_stat: diff_stat.trim().to_string(),
        touched_files,
        has_conflicts,
    })
}

/// Verify commits, diffs, and conflict-free status, then merge `branch` into current HEAD.
pub fn execute_merge(repo_root: &Path, branch: &str) -> Result<MergePreview> {
    let status = git(repo_root, &["status", "--porcelain"])?;
    if !status.trim().is_empty() {
        anyhow::bail!("Working tree is dirty; commit or stash changes before /merge");
    }
    let preview = preview_merge(repo_root, branch)?;
    if preview.has_conflicts {
        anyhow::bail!(
            "Merge conflicts detected with `{}`; resolve conflicts manually before merging",
            preview.branch
        );
    }
    git(
        repo_root,
        &["merge", "--no-ff", "--no-edit", "--", &preview.branch],
    )?;
    Ok(preview)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn init_temp_repo() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("quel-merge-{}", uuid::Uuid::now_v7()));
        fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q"]).unwrap();
        git(&dir, &["config", "user.name", "Quel Test"]).unwrap();
        git(&dir, &["config", "user.email", "test@quel.local"]).unwrap();
        fs::write(dir.join("README.md"), "# base\n").unwrap();
        git(&dir, &["add", "README.md"]).unwrap();
        git(&dir, &["commit", "-q", "-m", "initial"]).unwrap();
        dir
    }

    #[test]
    fn merge_rejects_zero_commit_branch_and_merges_real_branch() {
        let repo = init_temp_repo();

        // 0-commit branch must be refused cleanly.
        git(&repo, &["branch", "empty-branch"]).unwrap();
        let err = execute_merge(&repo, "empty-branch").unwrap_err();
        assert!(err.to_string().contains("0 new commits"), "{err}");

        // Real 1-commit branch previews diff and merges cleanly.
        git(&repo, &["checkout", "-q", "-b", "feat/add-note"]).unwrap();
        fs::write(repo.join("note.txt"), "hello merge\n").unwrap();
        git(&repo, &["add", "note.txt"]).unwrap();
        git(&repo, &["commit", "-q", "-m", "add note"]).unwrap();
        let main_branch = git(&repo, &["rev-parse", "--abbrev-ref", "HEAD~1"])
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "master".into());
        let _ = main_branch;
        git(&repo, &["checkout", "-q", "-"]).unwrap();

        let preview = execute_merge(&repo, "feat/add-note").unwrap();
        assert_eq!(preview.commit_count, 1);
        assert_eq!(preview.touched_files, vec!["note.txt".to_string()]);
        assert!(!preview.has_conflicts);
        assert!(repo.join("note.txt").exists());

        let _ = fs::remove_dir_all(&repo);
    }

    #[test]
    fn merge_rejects_flag_injection_ranges_whitespace_and_unknown_refs() {
        let repo = init_temp_repo();
        for bad in [
            "",
            "   ",
            "--allow-unrelated-histories",
            "-s",
            "main..HEAD",
            "feat/a feat/b",
            "feat/a\n--exec=evil",
            "nonexistent-branch-xyz",
        ] {
            assert!(
                preview_merge(&repo, bad).is_err(),
                "expected preview_merge to reject `{bad}`"
            );
            assert!(
                execute_merge(&repo, bad).is_err(),
                "expected execute_merge to reject `{bad}`"
            );
        }
        let _ = fs::remove_dir_all(&repo);
    }
}
