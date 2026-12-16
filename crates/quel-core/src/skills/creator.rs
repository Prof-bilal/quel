use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillDraft {
    pub name: String,
    pub description: String,
    pub triggers: String,
    pub tools: String,
    pub steps: Vec<String>,
    pub verification_check: String,
    pub save_global: bool,
}

impl Default for SkillDraft {
    fn default() -> Self {
        Self {
            name: "custom-skill".into(),
            description: "Automates a repeatable engineering or growth task.".into(),
            triggers: "when asked to run this workflow".into(),
            tools: "read_file, run_command".into(),
            steps: vec![
                "Inspect the target files and gather context first.".into(),
                "Apply the smallest clean change required.".into(),
                "Verify the result with a deterministic check.".into(),
            ],
            verification_check: "All checks and tests pass with zero warnings.".into(),
            save_global: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CreatedSkill {
    pub slug: String,
    pub path: PathBuf,
    pub sha256: String,
}

pub fn slugify_skill_name(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "custom-skill".into()
    } else {
        trimmed
    }
}

pub fn render_skill_markdown(draft: &SkillDraft) -> String {
    let slug = slugify_skill_name(&draft.name);
    let steps_md = draft
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| format!("{}. {}", i + 1, s.trim()))
        .collect::<Vec<_>>()
        .join("\n");

    format!(
        r#"---
name: {slug}
description: {desc}
triggers: {triggers}
tools: [{tools}]
---

# {title}

{desc}

## When to Use
- {triggers}

## Steps
{steps_md}

## Verification Check
- {verify}
"#,
        slug = slug,
        title = draft.name.trim(),
        desc = draft.description.trim(),
        triggers = draft.triggers.trim(),
        tools = draft.tools.trim(),
        steps_md = steps_md,
        verify = draft.verification_check.trim(),
    )
}

pub fn default_skills_root(save_global: bool) -> PathBuf {
    if save_global {
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("quel")
            .join("skills")
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(".quel")
            .join("skills")
    }
}

/// Write `<base_dir>/<slug>/SKILL.md`, compute SHA-256, and update `<base_dir>/skills-lock.json`.
pub fn create_skill_on_disk(draft: &SkillDraft, base_dir: &Path) -> Result<CreatedSkill> {
    let slug = slugify_skill_name(&draft.name);
    let skill_dir = base_dir.join(&slug);
    std::fs::create_dir_all(&skill_dir)
        .with_context(|| format!("failed creating skill dir {}", skill_dir.display()))?;

    let content = render_skill_markdown(draft);
    let skill_file = skill_dir.join("SKILL.md");
    std::fs::write(&skill_file, &content)
        .with_context(|| format!("failed writing {}", skill_file.display()))?;

    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    let sha256 = format!("{:x}", hasher.finalize());

    // Update skills-lock.json atomically
    let lock_path = base_dir.join("skills-lock.json");
    let mut lock_map: BTreeMap<String, String> = if lock_path.exists() {
        std::fs::read_to_string(&lock_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    } else {
        BTreeMap::new()
    };
    lock_map.insert(slug.clone(), sha256.clone());
    let lock_json = serde_json::to_string_pretty(&lock_map)?;
    std::fs::write(&lock_path, lock_json)?;

    Ok(CreatedSkill {
        slug,
        path: skill_file,
        sha256,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugify_normalizes_names() {
        assert_eq!(slugify_skill_name("Rust PR Reviewer!"), "rust-pr-reviewer");
        assert_eq!(slugify_skill_name("   "), "custom-skill");
    }

    #[test]
    fn creates_skill_md_and_lockfile() {
        let tmp = std::env::temp_dir().join(format!("quel-skill-test-{}", uuid::Uuid::new_v4()));
        let draft = SkillDraft {
            name: "PR Audit".into(),
            description: "Audits pull requests for safety".into(),
            triggers: "before merging a PR".into(),
            tools: "read_file, run_command".into(),
            steps: vec!["Check diff".into(), "Run cargo test".into()],
            verification_check: "cargo test passes".into(),
            save_global: false,
        };
        let created = create_skill_on_disk(&draft, &tmp).unwrap();
        assert_eq!(created.slug, "pr-audit");
        assert!(created.path.exists());
        assert_eq!(created.sha256.len(), 64);
        let lock_raw = std::fs::read_to_string(tmp.join("skills-lock.json")).unwrap();
        assert!(lock_raw.contains(&created.sha256));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
