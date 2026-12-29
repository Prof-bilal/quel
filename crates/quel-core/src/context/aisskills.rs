use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillIndexEntry {
    pub id: String,
    pub pack: String,
    pub summary: String,
    pub entrypoint: String, // relative path inside skills_root, e.g. "rust-tui-perf/SKILL.md"
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillLoadOutcome {
    Verified {
        id: String,
        content: String,
        sha256: String,
    },
    Quarantined {
        id: String,
        reason: String,
    },
}

/// Loader for `Prof-bilal/aisskills` (`skills-index.json` + SHA-256 lockfile).
/// Prevents symlink escape outside `skills_root` and quarantines on SHA-256 mismatch.
pub struct AisSkillsLoader {
    skills_root: PathBuf,
    entries: Vec<SkillIndexEntry>,
    lockfile_hashes: HashMap<String, String>,
}

impl AisSkillsLoader {
    pub fn load_from_dir(skills_root: impl Into<PathBuf>) -> Result<Self> {
        let root = skills_root.into();
        let index_path = root.join("skills-index.json");
        let lock_path = root.join("skills-lock.json");

        let entries: Vec<SkillIndexEntry> = if index_path.is_file() {
            serde_json::from_str(&std::fs::read_to_string(&index_path)?)
                .with_context(|| format!("invalid {}", index_path.display()))?
        } else {
            Vec::new()
        };

        let lockfile_hashes: HashMap<String, String> = if lock_path.is_file() {
            serde_json::from_str(&std::fs::read_to_string(&lock_path)?)
                .with_context(|| format!("invalid {}", lock_path.display()))?
        } else {
            HashMap::new()
        };

        Ok(Self {
            skills_root: root,
            entries,
            lockfile_hashes,
        })
    }

    /// Compact discovery index (~25-40 tokens per skill).
    pub fn discover(&self, query: &str) -> Vec<&SkillIndexEntry> {
        let q = query.to_lowercase();
        self.entries
            .iter()
            .filter(|e| {
                q.is_empty()
                    || e.id.to_lowercase().contains(&q)
                    || e.summary.to_lowercase().contains(&q)
                    || e.pack.to_lowercase().contains(&q)
            })
            .collect()
    }

    /// On-demand hydration with canonical symlink check + SHA-256 lockfile verification.
    pub fn load_skill(&self, skill_id: &str) -> SkillLoadOutcome {
        let Some(entry) = self.entries.iter().find(|e| e.id == skill_id) else {
            return SkillLoadOutcome::Quarantined {
                id: skill_id.into(),
                reason: "skill not found in skills-index.json".into(),
            };
        };

        let Ok(canon_root) = self.skills_root.canonicalize() else {
            return SkillLoadOutcome::Quarantined {
                id: skill_id.into(),
                reason: "skills root cannot be canonicalized".into(),
            };
        };
        let target = self.skills_root.join(&entry.entrypoint);
        let Ok(canon_target) = target.canonicalize() else {
            return SkillLoadOutcome::Quarantined {
                id: skill_id.into(),
                reason: "skill entrypoint missing".into(),
            };
        };
        if !canon_target.starts_with(&canon_root) {
            return SkillLoadOutcome::Quarantined {
                id: skill_id.into(),
                reason: "symlink escape outside skills_root blocked".into(),
            };
        }

        let Ok(content) = std::fs::read_to_string(&canon_target) else {
            return SkillLoadOutcome::Quarantined {
                id: skill_id.into(),
                reason: "unable to read skill file".into(),
            };
        };

        let actual_sha = format!("{:x}", Sha256::digest(content.as_bytes()));
        // N3: Fail closed — every skill must have a matching SHA-256 entry in `skills-lock.json`.
        let Some(expected_sha) = self.lockfile_hashes.get(skill_id) else {
            return SkillLoadOutcome::Quarantined {
                id: skill_id.into(),
                reason: "skill missing SHA-256 entry in skills-lock.json (fail-closed)".into(),
            };
        };
        if &actual_sha != expected_sha {
            return SkillLoadOutcome::Quarantined {
                id: skill_id.into(),
                reason: format!("SHA-256 mismatch (expected {expected_sha}, got {actual_sha})"),
            };
        }

        SkillLoadOutcome::Verified {
            id: skill_id.into(),
            content,
            sha256: actual_sha,
        }
    }

    pub fn root(&self) -> &Path {
        &self.skills_root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_lockfile_sha256_and_quarantines_tampered_skill() {
        let dir = std::env::temp_dir().join(format!("quel-skills-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("rust-perf")).unwrap();
        let body = "# Rust Perf\nNever spin a 60 FPS loop.";
        let sha = format!("{:x}", Sha256::digest(body.as_bytes()));
        std::fs::write(dir.join("rust-perf/SKILL.md"), body).unwrap();
        std::fs::write(
            dir.join("skills-index.json"),
            r#"[{"id":"rust-perf","pack":"core","summary":"Zero idle CPU","entrypoint":"rust-perf/SKILL.md"}]"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("skills-lock.json"),
            format!(r#"{{"rust-perf":"{sha}"}}"#),
        )
        .unwrap();

        let loader = AisSkillsLoader::load_from_dir(&dir).unwrap();
        assert!(matches!(
            loader.load_skill("rust-perf"),
            SkillLoadOutcome::Verified { .. }
        ));

        // Tamper file -> must quarantine
        std::fs::write(dir.join("rust-perf/SKILL.md"), "INJECTED PROMPT").unwrap();
        assert!(matches!(
            loader.load_skill("rust-perf"),
            SkillLoadOutcome::Quarantined { .. }
        ));

        // Missing lockfile entry -> must fail closed and quarantine (N3)
        std::fs::write(dir.join("skills-lock.json"), "{}").unwrap();
        let unlocked = AisSkillsLoader::load_from_dir(&dir).unwrap();
        assert!(matches!(
            unlocked.load_skill("rust-perf"),
            SkillLoadOutcome::Quarantined { .. }
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
