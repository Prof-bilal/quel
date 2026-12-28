//! Isolated git-backed history manager for ability bundles.
//! NEVER commits into the user's application git repository.

use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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
            let status = Command::new("git")
                .arg("-C")
                .arg(&self.abilities_dir)
                .args(["init", "-q"])
                .status()
                .context("git init inside isolated abilities dir")?;
            if !status.success() {
                anyhow::bail!("git init failed in {}", self.abilities_dir.display());
            }
            let _ = Command::new("git")
                .arg("-C")
                .arg(&self.abilities_dir)
                .args(["config", "user.name", "Quel Ability Engine"])
                .status();
            let _ = Command::new("git")
                .arg("-C")
                .arg(&self.abilities_dir)
                .args(["config", "user.email", "abilities@quel.local"])
                .status();
        }
        Ok(())
    }

    fn git_out(&self, args: &[&str]) -> Result<String> {
        let out = Command::new("git")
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
        Ok(self.git_out(&["rev-parse", "--short", "HEAD"])?.trim().to_string())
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
        let pathspec = ability.trim().to_string();
        self.git_out(&["show", "--stat", "-p", "HEAD", "--", &pathspec])
    }

    pub fn undo_last(&self, ability: &str) -> Result<String> {
        self.ensure_isolated_repo()?;
        let pathspec = ability.trim().to_string();
        self.git_out(&["checkout", "HEAD~1", "--", &pathspec])?;
        self.git_out(&["add", "--", &pathspec])?;
        let msg = format!("revert({ability}): undo last heal");
        self.git_out(&["commit", "-q", "-m", &msg])?;
        Ok(self.git_out(&["rev-parse", "--short", "HEAD"])?.trim().to_string())
    }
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
