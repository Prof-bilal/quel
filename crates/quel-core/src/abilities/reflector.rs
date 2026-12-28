//! Friction-Triggered Auto-Healer (`reflector.rs`).
//!
//! - ZERO LLM calls on happy paths — fires ONLY on explicit `FrictionEvent` signals.
//! - Enforces anti-bloat & deduplication gates in Rust (`15..=180` chars, token overlap `< 0.75`,
//!   FIFO eviction at `manifest.max_lessons`).
//! - Commits all auto-healed lessons exclusively into the isolated `.quel/abilities/.git` repo
//!   via `AbilityHistory`.

use super::{AbilityHistory, AbilityManifest, HealMode};
use anyhow::Result;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

pub const MIN_BULLET_CHARS: usize = 15;
pub const MAX_BULLET_CHARS: usize = 180;
pub const DEDUP_OVERLAP_THRESHOLD: f32 = 0.75;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrictionEvent {
    VerifierFailed {
        ability: String,
        journey: String,
        repro: String,
        fix_diff_summary: String,
    },
    UserCorrection {
        active_abilities: Vec<String>,
        user_msg: String,
        prior_turn_summary: String,
    },
    RepeatedToolError {
        command: String,
        failed_stderr: String,
        working_command: String,
    },
}

impl FrictionEvent {
    pub fn trigger_tag(&self) -> &'static str {
        match self {
            Self::VerifierFailed { .. } => "verifier-failed",
            Self::UserCorrection { .. } => "user-correction",
            Self::RepeatedToolError { .. } => "repeated-tool-error",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchTarget {
    Lessons,
    Guardrails,
}

impl PatchTarget {
    pub fn rel_file(self) -> &'static str {
        match self {
            Self::Lessons => "lessons.md",
            Self::Guardrails => "guardrails.md",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LessonPatch {
    pub ability: String,
    pub target: PatchTarget,
    pub bullet: String,
    pub replaces_line: Option<usize>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HealOutcome {
    Applied {
        ability: String,
        commit_hash: String,
        toast: String,
    },
    NeedsConfirmation {
        patch: LessonPatch,
        prompt: String,
    },
    Skipped {
        reason: String,
    },
}

const VAGUE_PLATITUDES: &[&str] = &[
    "be careful",
    "do better",
    "write good code",
    "pay attention",
    "double check everything",
    "follow best practices",
    "be thorough",
];

/// Validate a candidate lesson bullet against length, vagueness, and quality gates.
pub fn validate_lesson_bullet(raw: &str) -> Result<String, &'static str> {
    let cleaned = raw
        .trim()
        .trim_start_matches("- ")
        .trim_start_matches("* ")
        .trim();
    let len = cleaned.chars().count();
    if len < MIN_BULLET_CHARS {
        return Err("lesson bullet too short or vague (< 15 chars)");
    }
    if len > MAX_BULLET_CHARS {
        return Err("lesson bullet exceeds 180 character cap");
    }
    let lower = cleaned.to_lowercase();
    if VAGUE_PLATITUDES.iter().any(|p| lower == *p || lower == format!("{p}.")) {
        return Err("lesson bullet is a non-actionable platitude");
    }
    Ok(cleaned.to_string())
}

/// Compute Jaccard token overlap in `[0.0, 1.0]` for deduplication.
pub fn token_overlap(a: &str, b: &str) -> f32 {
    let ta: HashSet<String> = a
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| t.len() >= 2)
        .map(str::to_string)
        .collect();
    let tb: HashSet<String> = b
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| t.len() >= 2)
        .map(str::to_string)
        .collect();
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let inter = ta.intersection(&tb).count() as f32;
    let union = ta.union(&tb).count() as f32;
    inter / union
}

/// Apply a `LessonPatch` under the ability's `HealMode` trust tier and commit atomically
/// to the isolated git repository via `AbilityHistory`.
pub fn apply_lesson_patch(
    manifest: &AbilityManifest,
    history: &AbilityHistory,
    patch: &LessonPatch,
    trigger_tag: &str,
    confirmed: bool,
) -> Result<HealOutcome> {
    if manifest.heal_mode == HealMode::Off {
        return Ok(HealOutcome::Skipped {
            reason: format!("heal_mode=off for {}", manifest.name),
        });
    }

    let bullet = match validate_lesson_bullet(&patch.bullet) {
        Ok(b) => b,
        Err(reason) => {
            return Ok(HealOutcome::Skipped {
                reason: reason.to_string(),
            });
        }
    };

    // Trust-tier gate: Guardrails or HealMode::Ask require explicit inline confirmation.
    let requires_confirm =
        patch.target == PatchTarget::Guardrails || manifest.heal_mode == HealMode::Ask;
    if requires_confirm && !confirmed {
        return Ok(HealOutcome::NeedsConfirmation {
            patch: patch.clone(),
            prompt: format!("[Heal] Save to {}? [y/n]", patch.ability),
        });
    }

    let ability_dir = history.abilities_dir.join(patch.ability.trim());
    fs::create_dir_all(&ability_dir)?;
    let rel_file = patch.target.rel_file();
    let file_path = ability_dir.join(rel_file);

    let existing = fs::read_to_string(&file_path).unwrap_or_else(|_| {
        format!(
            "# Learned {} · {}\n",
            if patch.target == PatchTarget::Lessons {
                "Lessons"
            } else {
                "Guardrails"
            },
            patch.ability
        )
    });

    let updated = match patch.target {
        PatchTarget::Lessons => {
            match merge_lesson_bullet(&existing, &bullet, manifest.max_lessons.max(1)) {
                Some(text) => text,
                None => {
                    return Ok(HealOutcome::Skipped {
                        reason: "duplicate lesson (token overlap >= 0.75)".into(),
                    });
                }
            }
        }
        PatchTarget::Guardrails => {
            let mut out = existing;
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&format!("- {bullet}\n"));
            out
        }
    };

    write_atomic(&file_path, &updated)?;
    let commit_hash = history.commit_heal(&patch.ability, rel_file, trigger_tag, &bullet)?;
    let toast = format!(
        "Healed {}: +1 lesson · /abilities undo {}",
        patch.ability, patch.ability
    );
    Ok(HealOutcome::Applied {
        ability: patch.ability.clone(),
        commit_hash,
        toast,
    })
}

/// Merge `bullet` into `lessons_md`, returning `None` if duplicate (`>= 0.75` token overlap).
/// FIFO-prunes oldest bullets when exceeding `max_lessons`.
fn merge_lesson_bullet(existing: &str, bullet: &str, max_lessons: usize) -> Option<String> {
    let mut header_lines: Vec<String> = Vec::new();
    let mut bullets: Vec<String> = Vec::new();

    for line in existing.lines() {
        let trimmed = line.trim_start();
        if let Some(body) = trimmed.strip_prefix("- ") {
            bullets.push(body.trim().to_string());
        } else if bullets.is_empty() {
            header_lines.push(line.to_string());
        }
    }

    if bullets
        .iter()
        .any(|b| token_overlap(b, bullet) >= DEDUP_OVERLAP_THRESHOLD)
    {
        return None;
    }

    bullets.push(bullet.to_string());
    while bullets.len() > max_lessons {
        bullets.remove(0);
    }

    let mut out = if header_lines.is_empty() {
        String::from("# Learned Lessons\n")
    } else {
        format!("{}\n", header_lines.join("\n"))
    };
    for b in bullets {
        out.push_str(&format!("- {b}\n"));
    }
    Some(out)
}

fn write_atomic(path: &Path, content: &str) -> Result<()> {
    let tmp = path.with_extension("md.tmp");
    fs::write(&tmp, content)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abilities::AbilityScope;
    use std::path::PathBuf;
    use std::process::Command;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("quel-reflector-{}", uuid::Uuid::now_v7()));
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn manifest(name: &str, heal_mode: HealMode, max_lessons: usize) -> AbilityManifest {
        AbilityManifest {
            name: name.into(),
            summary: "test ability".into(),
            scope: AbilityScope::OnDemand,
            triggers: Vec::new(),
            file_globs: Vec::new(),
            max_lessons,
            heal_mode,
        }
    }

    #[test]
    fn rejects_vague_overlong_and_deduplicates_lessons() {
        assert!(validate_lesson_bullet("too short").is_err());
        assert!(validate_lesson_bullet("Be careful.").is_err());
        let overlong = "a".repeat(MAX_BULLET_CHARS + 1);
        assert!(validate_lesson_bullet(&overlong).is_err());

        let existing = "# Lessons\n- Always verify auth cookie expiry before booking writes\n";
        let dup = "Always verify auth cookie expiry before booking writes";
        assert!(merge_lesson_bullet(existing, dup, 15).is_none());

        let unique = "Run cargo clippy with --all-targets after refactoring modules";
        let merged = merge_lesson_bullet(existing, unique, 15).unwrap();
        assert!(merged.contains(unique));
    }

    #[test]
    fn enforces_max_lessons_fifo_eviction() {
        let mut md = String::from("# Lessons\n");
        let topics = [
            "alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india",
            "juliet", "kilo", "lima", "mike", "november", "oscar",
        ];
        for (i, word) in topics.iter().enumerate() {
            md = merge_lesson_bullet(&md, &format!("Lesson {word} constraint check #{i}"), 15)
                .unwrap();
        }
        assert_eq!(md.lines().filter(|l| l.starts_with("- ")).count(), 15);
        let after = merge_lesson_bullet(
            &md,
            "Verify papa eviction replaces oldest alpha entry cleanly",
            15,
        )
        .unwrap();
        let bullets: Vec<&str> = after.lines().filter(|l| l.starts_with("- ")).collect();
        assert_eq!(bullets.len(), 15);
        assert!(!after.contains("Lesson alpha"));
        assert!(after.contains("papa eviction"));
    }

    #[test]
    fn verifier_failed_auto_lessons_commits_and_undoes_without_touching_app_repo() {
        let app_repo = TempDir::new();
        assert!(
            Command::new("git")
                .args(["init", "-q"])
                .current_dir(&app_repo.0)
                .status()
                .unwrap()
                .success()
        );
        let abilities_dir = app_repo.0.join(".quel").join("abilities");
        let review_dir = abilities_dir.join("review");
        fs::create_dir_all(&review_dir).unwrap();
        let lessons_path = review_dir.join("lessons.md");
        let initial = "# Learned Lessons · review\n- Initial baseline check\n";
        fs::write(&lessons_path, initial).unwrap();

        let history = AbilityHistory::new(abilities_dir, Some(app_repo.0.clone()));
        history
            .commit_heal("review", "lessons.md", "seed", "seed lessons")
            .unwrap();

        let event = FrictionEvent::VerifierFailed {
            ability: "review".into(),
            journey: "booking API".into(),
            repro: "POST /api/bookings without token".into(),
            fix_diff_summary: "added auth guard".into(),
        };
        let patch = LessonPatch {
            ability: "review".into(),
            target: PatchTarget::Lessons,
            bullet: "Always test unauthenticated POST /api/bookings returns 401".into(),
            replaces_line: None,
            reason: "verifier caught missing auth check".into(),
        };
        let outcome = apply_lesson_patch(
            &manifest("review", HealMode::AutoLessons, 15),
            &history,
            &patch,
            event.trigger_tag(),
            false,
        )
        .unwrap();
        assert!(matches!(outcome, HealOutcome::Applied { .. }));
        assert!(fs::read_to_string(&lessons_path).unwrap().contains("returns 401"));

        // Undo restores exact prior lessons.md.
        history.undo_last("review").unwrap();
        assert_eq!(fs::read_to_string(&lessons_path).unwrap(), initial);

        // Parent app repo remains completely clean.
        let status = Command::new("git")
            .args(["status", "--porcelain"])
            .current_dir(&app_repo.0)
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&status.stdout).trim().is_empty());
    }

    #[test]
    fn ask_mode_and_guardrails_require_confirmation() {
        let dir = TempDir::new();
        let history = AbilityHistory::new(dir.0.join(".quel").join("abilities"), None);

        let p_ask = LessonPatch {
            ability: "working-style".into(),
            target: PatchTarget::Lessons,
            bullet: "Keep replies concise and link modified file paths directly".into(),
            replaces_line: None,
            reason: "user preference".into(),
        };
        let o1 = apply_lesson_patch(
            &manifest("working-style", HealMode::Ask, 15),
            &history,
            &p_ask,
            "user-correction",
            false,
        )
        .unwrap();
        assert!(matches!(o1, HealOutcome::NeedsConfirmation { .. }));

        let p_guard = LessonPatch {
            ability: "review".into(),
            target: PatchTarget::Guardrails,
            bullet: "Never accept mocked /api/ routes in Playwright checks".into(),
            replaces_line: None,
            reason: "anti-cheat".into(),
        };
        let o2 = apply_lesson_patch(
            &manifest("review", HealMode::AutoLessons, 15),
            &history,
            &p_guard,
            "verifier-failed",
            false,
        )
        .unwrap();
        assert!(matches!(o2, HealOutcome::NeedsConfirmation { .. }));
    }
}
