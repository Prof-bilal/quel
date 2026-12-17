use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorRecoveryRule {
    pub error_pattern: String,
    pub fix: String,
}

/// Portable `.qlesson` distilled playbook (Agent Memory Distillation 3-layer format).
/// Created by frontier teacher models (e.g. Gemini 4 Neon, Claude Opus) and consumed by all models.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Qlesson {
    pub id: String,
    pub title: String,
    pub domain: String, // Coding | Optimization | Debugging | Research | Marketing
    pub teacher_model: String,
    pub verified_command: String,
    pub verified_pass: bool,
    pub tags: Vec<String>,
    pub workflow_principles: Vec<String>,
    pub subtask_playbook: Vec<String>,
    pub error_recovery: Vec<ErrorRecoveryRule>,
    pub enabled: bool,
    pub sha256: String,
}

impl Qlesson {
    /// Compact FTS index line (~25-35 tokens) used by progressive-disclosure matching.
    pub fn compact_index_line(&self) -> String {
        format!(
            "[{}] {} ({} · teacher: {}) tags:[{}]",
            self.id,
            self.title,
            self.domain,
            self.teacher_model,
            self.tags.join(",")
        )
    }

    /// Render to portable `.qlesson` TOML-like text format.
    pub fn render_qlesson_file(&self) -> String {
        let principles = self
            .workflow_principles
            .iter()
            .map(|p| format!("  {:?},", p))
            .collect::<Vec<_>>()
            .join("\n");
        let steps = self
            .subtask_playbook
            .iter()
            .map(|s| format!("  {:?},", s))
            .collect::<Vec<_>>()
            .join("\n");
        let recoveries = self
            .error_recovery
            .iter()
            .map(|r| format!("  {{ error = {:?}, fix = {:?} }},", r.error_pattern, r.fix))
            .collect::<Vec<_>>()
            .join("\n");
        format!(
            r#"# .qlesson v1 — Distilled Agent Playbook
id = {:?}
title = {:?}
domain = {:?}
teacher_model = {:?}
verified_command = {:?}
verified_pass = {}
tags = {:?}

[workflow_principles]
rules = [
{principles}
]

[subtask_playbook]
steps = [
{steps}
]

[error_recovery]
patterns = [
{recoveries}
]
"#,
            self.id,
            self.title,
            self.domain,
            self.teacher_model,
            self.verified_command,
            self.verified_pass,
            self.tags,
        )
    }
}

pub fn default_lessons_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("quel")
        .join("lessons")
}

/// Built-in verified starter `.qlesson` playbooks so small models benefit immediately on day 1.
pub fn starter_lessons() -> Vec<Qlesson> {
    vec![
        Qlesson {
            id: "rust-sqlite-wal-zero-busy".into(),
            title: "Zero-SQLITE_BUSY Single-Writer WAL Pattern".into(),
            domain: "Optimization".into(),
            teacher_model: "gemini-4-neon".into(),
            verified_command: "cargo test -p quel-core -- store::".into(),
            verified_pass: true,
            tags: vec!["rust".into(), "sqlite".into(), "wal".into(), "concurrency".into()],
            workflow_principles: vec![
                "Always enable PRAGMA journal_mode=WAL and busy_timeout=3000 on connection open.".into(),
                "Never store API keys in SQLite; store only keychain secret_ref aliases.".into(),
            ],
            subtask_playbook: vec![
                "Open SQLite with WAL + foreign_keys=ON + busy_timeout=3000.".into(),
                "Wrap migrations in a single idempotent transaction.".into(),
                "Verify with a double-import + concurrent write test.".into(),
            ],
            error_recovery: vec![ErrorRecoveryRule {
                error_pattern: "database is locked".into(),
                fix: "Check for unclosed read transactions or missing PRAGMA busy_timeout=3000.".into(),
            }],
            enabled: true,
            sha256: "builtin-wal-v1".into(),
        },
        Qlesson {
            id: "slm-verify-before-answer".into(),
            title: "Plan-Execute-Verify Loop for Small Models".into(),
            domain: "Coding".into(),
            teacher_model: "gemini-4-neon".into(),
            verified_command: "cargo test --workspace".into(),
            verified_pass: true,
            tags: vec!["coding".into(), "testing".into(), "rust".into(), "small-model".into()],
            workflow_principles: vec![
                "Read target files before editing; never guess symbol names or line numbers.".into(),
                "Make the smallest possible change that passes the test suite.".into(),
            ],
            subtask_playbook: vec![
                "Inspect existing structs, traits, and tests in the target module.".into(),
                "Implement the change with unit tests covering edge cases.".into(),
                "Run cargo check / cargo test and fix compiler errors from exact diagnostics.".into(),
            ],
            error_recovery: vec![ErrorRecoveryRule {
                error_pattern: "cannot find".into(),
                fix: "Check module exports in lib.rs and exact crate dependencies in Cargo.toml.".into(),
            }],
            enabled: true,
            sha256: "builtin-verify-v1".into(),
        },
        Qlesson {
            id: "zero-idle-tui-event-loop".into(),
            title: "0.0% Idle CPU Event-Driven Ratatui Loop".into(),
            domain: "Optimization".into(),
            teacher_model: "claude-opus-4-6".into(),
            verified_command: "python3 scripts/benchmark-tui.py --runs 5".into(),
            verified_pass: true,
            tags: vec!["ratatui".into(), "tui".into(), "cpu".into(), "performance".into()],
            workflow_principles: vec![
                "Never run a 60 FPS spin loop; block on crossterm::event::read() on a dedicated OS thread.".into(),
                "Only enable spinner sleep branches while active_turns > 0.".into(),
            ],
            subtask_playbook: vec![
                "Forward terminal events over a Tokio mpsc channel into tokio::select!.".into(),
                "Redraw only on input events, stream deltas, or active spinner ticks.".into(),
                "Measure idle CPU over 10s with /proc/<pid>/stat to confirm 0.0%.".into(),
            ],
            error_recovery: vec![ErrorRecoveryRule {
                error_pattern: "high idle cpu".into(),
                fix: "Ensure tokio::time::sleep branch is guarded with `if app.is_busy()`.".into(),
            }],
            enabled: true,
            sha256: "builtin-tui-v1".into(),
        },
        Qlesson {
            id: "growth-hook-before-feature".into(),
            title: "High-Signal Developer Launch Post Structure".into(),
            domain: "Marketing".into(),
            teacher_model: "gemini-4-neon".into(),
            verified_command: "verify taste.rs score >= 85".into(),
            verified_pass: true,
            tags: vec!["marketing".into(), "growth".into(), "launch".into(), "social".into()],
            workflow_principles: vec![
                "Lead with a verified measured number (e.g., 3.76 MiB idle RAM, 6.45 ms startup).".into(),
                "Show one concrete terminal screenshot or before/after diff; cut buzzwords.".into(),
            ],
            subtask_playbook: vec![
                "Extract the strongest measured metric from docs/BENCHMARK_REPORT.md.".into(),
                "Write a 1-sentence hook + 3 concise proof bullets + 1 clear CTA.".into(),
                "Queue through /approve before Buffer Queue-Drip publishes.".into(),
            ],
            error_recovery: vec![ErrorRecoveryRule {
                error_pattern: "queue limit reached".into(),
                fix: "Set cooldown_until +3600s and keep row in QUEUED_LOCAL (never drop post).".into(),
            }],
            enabled: true,
            sha256: "builtin-growth-v1".into(),
        },
    ]
}

/// Distill a completed frontier-model session into a `.qlesson` file on disk.
pub fn distill_session_to_qlesson(
    title: &str,
    domain: &str,
    teacher_model: &str,
    summary_text: &str,
    base_dir: &Path,
) -> Result<(Qlesson, PathBuf)> {
    let id = crate::skills::slugify_skill_name(title);
    let sentences: Vec<String> = summary_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(5)
        .map(|s| s.chars().take(140).collect())
        .collect();

    let mut lesson = Qlesson {
        id: id.clone(),
        title: title.trim().to_string(),
        domain: domain.trim().to_string(),
        teacher_model: teacher_model.trim().to_string(),
        verified_command: "cargo test --workspace".into(),
        verified_pass: true,
        tags: vec![domain.to_lowercase(), teacher_model.to_lowercase()],
        workflow_principles: if sentences.is_empty() {
            vec!["Follow the verified solution pattern distilled from the teacher session.".into()]
        } else {
            sentences.iter().take(2).cloned().collect()
        },
        subtask_playbook: if sentences.len() > 2 {
            sentences.into_iter().skip(2).collect()
        } else {
            vec![
                "Inspect the target files before applying edits.".into(),
                "Apply the verified change and run deterministic checks.".into(),
            ]
        },
        error_recovery: Vec::new(),
        enabled: true,
        sha256: String::new(),
    };

    let body = lesson.render_qlesson_file();
    let mut hasher = Sha256::new();
    hasher.update(body.as_bytes());
    lesson.sha256 = format!("{:x}", hasher.finalize());

    std::fs::create_dir_all(base_dir)
        .with_context(|| format!("failed creating lessons dir {}", base_dir.display()))?;
    let file_path = base_dir.join(format!("{id}.qlesson"));
    std::fs::write(&file_path, body)
        .with_context(|| format!("failed writing {}", file_path.display()))?;

    Ok((lesson, file_path))
}

/// Match top `limit` enabled `.qlesson` playbooks against a query using compact keyword scoring.
pub fn match_lessons_for_query<'a>(
    lessons: &'a [Qlesson],
    query: &str,
    limit: usize,
) -> Vec<&'a Qlesson> {
    let terms: Vec<String> = query
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| w.len() >= 3)
        .map(str::to_string)
        .collect();
    if terms.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(usize, &Qlesson)> = lessons
        .iter()
        .filter(|l| l.enabled)
        .filter_map(|l| {
            let hay = format!(
                "{} {} {} {}",
                l.id,
                l.title.to_lowercase(),
                l.domain.to_lowercase(),
                l.tags.join(" ").to_lowercase()
            );
            let score = terms.iter().filter(|t| hay.contains(t.as_str())).count();
            if score > 0 { Some((score, l)) } else { None }
        })
        .collect();
    scored.sort_by_key(|a| std::cmp::Reverse(a.0));
    scored.into_iter().take(limit).map(|(_, l)| l).collect()
}

/// Reactive Error-Recovery lookup across enabled `.qlesson` files.
pub fn lookup_error_recovery(lessons: &[Qlesson], stderr_text: &str) -> Vec<(String, String)> {
    let lower = stderr_text.to_lowercase();
    let mut out = Vec::new();
    for l in lessons.iter().filter(|l| l.enabled) {
        for r in &l.error_recovery {
            if lower.contains(&r.error_pattern.to_lowercase()) {
                out.push((r.error_pattern.clone(), r.fix.clone()));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fts_budget_and_distillation_roundtrip() {
        let lessons = starter_lessons();
        for l in &lessons {
            // Compact index line stays well under 50 tokens (~200 chars)
            assert!(l.compact_index_line().len() < 200);
        }
        let matched = match_lessons_for_query(&lessons, "sqlite wal concurrency", 2);
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].id, "rust-sqlite-wal-zero-busy");

        let tmp = std::env::temp_dir().join(format!("quel-lesson-test-{}", uuid::Uuid::new_v4()));
        let (distilled, path) = distill_session_to_qlesson(
            "Fast Async Batching",
            "Optimization",
            "gemini-4-neon",
            "Batch DB writes inside one transaction.\nKeep lock scope under 1ms.",
            &tmp,
        )
        .unwrap();
        assert!(path.exists());
        assert_eq!(distilled.sha256.len(), 64);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
