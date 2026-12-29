//! Isolated git-backed history manager for ability bundles.
//! NEVER commits into the user's application git repository.

use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealCommit {
    pub hash: String,
    pub subject: String,
}

#[derive(Debug, Clone)]
pub struct AbilityHistory {
    pub abilities_dir: PathBuf,
    pub app_repo_root: Option<PathBuf>,
}

impl AbilityHistory {
    pub fn new(abilities_dir: PathBuf, app_repo_root: Option<PathBuf>) -> Self {
        Self {
            abilities_dir,
            app_repo_root,
        }
    }

    fn ensure_isolated_repo(&self) -> Result<()> {
        fs::create_dir_all(&self.abilities_dir)?;
        if let Some(repo_root) = &self.app_repo_root {
            ensure_info_exclude(repo_root, ".quel/abilities/")?;
        }
        if !self.abilities_dir.join(".git").exists() {
            let status = crate::security::safe_git_command()
                .arg("-C")
                .arg(&self.abilities_dir)
                .args(["init", "-q"])
                .status()
                .context("git init inside isolated abilities dir")?;
            if !status.success() {
                anyhow::bail!("git init failed in {}", self.abilities_dir.display());
            }
            let _ = crate::security::safe_git_command()
                .arg("-C")
                .arg(&self.abilities_dir)
                .args(["config", "user.name", "Quel Ability Engine"])
                .status();
            let _ = crate::security::safe_git_command()
                .arg("-C")
                .arg(&self.abilities_dir)
                .args(["config", "user.email", "abilities@quel.local"])
                .status();
        }
        Ok(())
    }

    fn git_out(&self, args: &[&str]) -> Result<String> {
        let out = crate::security::safe_git_command()
            .arg("-C")
            .arg(&self.abilities_dir)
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

    pub fn commit_heal(
        &self,
        ability: &str,
        rel_file: &str,
        trigger_tag: &str,
        summary: &str,
    ) -> Result<String> {
        self.ensure_isolated_repo()?;
        let target = format!("{}/{}", ability.trim(), rel_file.trim());
        self.git_out(&["add", "--", &target])?;
        let msg = format!("heal({ability}/{rel_file}) [{trigger_tag}]: {summary}");
        self.git_out(&["commit", "-q", "-m", &msg])?;
        Ok(self
            .git_out(&["rev-parse", "--short", "HEAD"])?
            .trim()
            .to_string())
    }

    pub fn log(&self, ability: &str, limit: usize) -> Result<Vec<HealCommit>> {
        if !self.abilities_dir.join(".git").exists() {
            return Ok(Vec::new());
        }
        let n = format!("-n{}", limit.max(1));
        let pathspec = ability.trim().to_string();
        let out = self.git_out(&["log", &n, "--pretty=format:%h\t%s", "--", &pathspec])?;
        Ok(out
            .lines()
            .filter_map(|line| {
                let (hash, subject) = line.split_once('\t')?;
                Some(HealCommit {
                    hash: hash.to_string(),
                    subject: subject.to_string(),
                })
            })
            .collect())
    }

    pub fn diff_last(&self, ability: &str) -> Result<String> {
        if !self.abilities_dir.join(".git").exists() {
            return Ok(String::new());
        }
        let pathspec = validate_ability_pathspec(ability)?;
        let latest = self.git_out(&["log", "-n", "1", "--format=%H", "--", &pathspec])?;
        let commit = latest.trim();
        if commit.is_empty() {
            return Ok(String::new());
        }
        self.git_out(&["show", "--stat", "-p", commit, "--", &pathspec])
    }

    pub fn undo_last(&self, ability: &str) -> Result<String> {
        self.ensure_isolated_repo()?;
        let pathspec = validate_ability_pathspec(ability)?;
        let log_out = self.git_out(&["log", "-n", "2", "--format=%H", "--", &pathspec])?;
        let commits: Vec<&str> = log_out
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        if commits.len() < 2 {
            anyhow::bail!(
                "Cannot undo `{pathspec}`: no previous heal commit exists for this ability"
            );
        }
        let prev_commit = commits[1];
        self.git_out(&["checkout", prev_commit, "--", &pathspec])?;
        self.git_out(&["add", "--", &pathspec])?;
        let msg = format!("revert({pathspec}): undo last heal");
        self.git_out(&["commit", "-q", "-m", &msg])?;
        Ok(self
            .git_out(&["rev-parse", "--short", "HEAD"])?
            .trim()
            .to_string())
    }
}

fn validate_ability_pathspec(ability: &str) -> Result<String> {
    let trimmed = ability.trim();
    if trimmed.is_empty() || trimmed.starts_with('-') || trimmed.contains("..") {
        anyhow::bail!("Invalid ability name `{ability}`");
    }
    Ok(trimmed.to_string())
}

/// Add `entry` to `<repo>/.git/info/exclude` without ever touching the user's `.gitignore`.
fn ensure_info_exclude(repo_root: &Path, entry: &str) -> Result<()> {
    let exclude = repo_root.join(".git").join("info").join("exclude");
    if !repo_root.join(".git").is_dir() {
        return Ok(());
    }
    if let Some(parent) = exclude.parent() {
        fs::create_dir_all(parent)?;
    }
    let existing = fs::read_to_string(&exclude).unwrap_or_default();
    if existing.lines().any(|l| l.trim() == entry) {
        return Ok(());
    }
    let mut updated = existing;
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated.push_str(entry);
    updated.push('\n');
    fs::write(&exclude, updated)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("quel-history-{}", uuid::Uuid::now_v7()));
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn undo_first_heal_returns_clean_error_and_never_reverts_other_ability() {
        let dir = TempDir::new();
        let abilities_dir = dir.0.join(".quel").join("abilities");
        let hist = AbilityHistory::new(abilities_dir.clone(), None);

        // First heal on `review` -> only 1 commit exists; undo must return clean error.
        let review_dir = abilities_dir.join("review");
        fs::create_dir_all(&review_dir).unwrap();
        let review_file = review_dir.join("lessons.md");
        fs::write(&review_file, "# Lessons\n- review v1\n").unwrap();
        hist.commit_heal("review", "lessons.md", "seed", "v1")
            .unwrap();

        let err = hist.undo_last("review").unwrap_err();
        assert!(err.to_string().contains("no previous heal commit"), "{err}");

        // Second heal on `review`.
        fs::write(&review_file, "# Lessons\n- review v1\n- review v2\n").unwrap();
        hist.commit_heal("review", "lessons.md", "friction", "v2")
            .unwrap();

        // Interleaved heal on a DIFFERENT ability (`vibe-coder`).
        let vibe_dir = abilities_dir.join("vibe-coder");
        fs::create_dir_all(&vibe_dir).unwrap();
        let vibe_file = vibe_dir.join("lessons.md");
        fs::write(&vibe_file, "# Lessons\n- vibe v1\n").unwrap();
        hist.commit_heal("vibe-coder", "lessons.md", "seed", "vibe v1")
            .unwrap();

        // Undoing `review` must restore `review` to v1 without touching `vibe-coder`.
        hist.undo_last("review").unwrap();
        assert_eq!(
            fs::read_to_string(&review_file).unwrap(),
            "# Lessons\n- review v1\n"
        );
        assert_eq!(
            fs::read_to_string(&vibe_file).unwrap(),
            "# Lessons\n- vibe v1\n"
        );

        // Undoing `vibe-coder` (only 1 commit) must still fail cleanly instead of touching `review`.
        let err_vibe = hist.undo_last("vibe-coder").unwrap_err();
        assert!(
            err_vibe.to_string().contains("no previous heal commit"),
            "{err_vibe}"
        );
    }
}
