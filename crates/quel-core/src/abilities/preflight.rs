//! Native Quel Mission Abilities — zero-bloat deterministic preflight + compact AI contracts.
//!
//! Replaces multi-thousand-token external skills with fast Rust-side preflight scans and
//! tight, mode-specific execution contracts that run directly on the active thread.

use crate::models::Mission;
use crate::orchestrator::mission::{MissionMode, build_repo_pulse};
use std::path::{Path, PathBuf};

const MAX_SCAN_FILES: usize = 40;
const MAX_SCAN_BYTES: usize = 256 * 1024;
const MAX_STATIC_FINDINGS: usize = 16;
const MAX_TEST_GAPS: usize = 10;
const MAX_CHECK_CHARS: usize = 700;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbilityKind {
    Brainstorm,
    DeepReview,
    FixVerify,
    ArchitectPlan,
    ScopedBuild,
}

impl AbilityKind {
    pub fn from_mode(mode: MissionMode) -> Self {
        match mode {
            MissionMode::Unsure => Self::Brainstorm,
            MissionMode::Review => Self::DeepReview,
            MissionMode::Fix => Self::FixVerify,
            MissionMode::Plan => Self::ArchitectPlan,
            MissionMode::Build | MissionMode::Race => Self::ScopedBuild,
        }
    }

    pub fn from_mode_str(raw: &str) -> Self {
        MissionMode::parse(raw)
            .map(Self::from_mode)
            .unwrap_or(Self::ScopedBuild)
    }

    pub fn is_read_only(self) -> bool {
        matches!(
            self,
            Self::Brainstorm | Self::DeepReview | Self::ArchitectPlan
        )
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::Brainstorm => "Brainstorm · read-only",
            Self::DeepReview => "Deep Review · read-only",
            Self::FixVerify => "Fix & Verify",
            Self::ArchitectPlan => "Architect Plan · read-only",
            Self::ScopedBuild => "Build & Gate",
        }
    }

    pub fn short_name(self) -> &'static str {
        match self {
            Self::Brainstorm => "Brainstorm",
            Self::DeepReview => "Deep Review",
            Self::FixVerify => "Fix & Verify",
            Self::ArchitectPlan => "Architect Plan",
            Self::ScopedBuild => "Build & Gate",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PreflightDossier {
    pub ability: Option<AbilityKind>,
    pub repo_pulse: String,
    pub static_findings: Vec<String>,
    pub test_coverage_gaps: Vec<String>,
    pub check_summary: String,
}

impl PreflightDossier {
    pub fn render_compact(&self) -> String {
        let mut out = String::new();
        if !self.repo_pulse.is_empty() {
            out.push_str("Repo pulse: ");
            out.push_str(&self.repo_pulse);
            out.push('\n');
        }
        if !self.static_findings.is_empty() {
            out.push_str("\nStatic preflight findings (0-token scan):\n");
            for f in &self.static_findings {
                out.push_str("- ");
                out.push_str(f);
                out.push('\n');
            }
        }
        if !self.test_coverage_gaps.is_empty() {
            out.push_str("\nPublic functions lacking unit tests:\n");
            for g in &self.test_coverage_gaps {
                out.push_str("- ");
                out.push_str(g);
                out.push('\n');
            }
        }
        if !self.check_summary.is_empty() {
            out.push_str("\nBaseline compiler check:\n");
            out.push_str(&self.check_summary);
            out.push('\n');
        }
        out
    }
}

/// Run fast, deterministic Rust-side preflight for the given Mission Ability.
/// Never calls any external API or LLM.
pub fn run_ability_preflight(project_path: &str, kind: AbilityKind) -> PreflightDossier {
    let repo_pulse = build_repo_pulse(project_path);
    let mut dossier = PreflightDossier {
        ability: Some(kind),
        repo_pulse,
        static_findings: Vec::new(),
        test_coverage_gaps: Vec::new(),
        check_summary: String::new(),
    };

    if matches!(kind, AbilityKind::DeepReview | AbilityKind::FixVerify) {
        let (findings, gaps) = scan_corner_cases(Path::new(project_path));
        dossier.static_findings = findings;
        dossier.test_coverage_gaps = gaps;
    }

    if matches!(
        kind,
        AbilityKind::DeepReview | AbilityKind::FixVerify | AbilityKind::ScopedBuild
    ) {
        dossier.check_summary = run_fast_baseline_check(Path::new(project_path));
    }

    dossier
}

/// Compile a tight, high-signal Ability prompt (~150-450 tokens) for the connected agent.
pub fn compile_ability_prompt(mission: &Mission, dossier: &PreflightDossier) -> String {
    let kind = AbilityKind::from_mode_str(&mission.mode);
    let goal = if mission.goal.trim().is_empty() {
        "Inspect the workspace and advise next steps."
    } else {
        mission.goal.trim()
    };

    let contract = match kind {
        AbilityKind::Brainstorm => {
            "ABILITY: Brainstorm & Research (read-only)\n\
             Goal: Understand the user's idea, inspect the repo, and use your native web/docs research tools if helpful.\n\
             Rules:\n\
             - Do NOT edit files yet.\n\
             - Ask at most 2 sharp clarifying questions only if genuinely ambiguous.\n\
             - Present EXACTLY 3 numbered options (1., 2., 3.) — Minimal/Fast, Balanced (Recommended), and Full — each with files touched, tradeoffs, and acceptance criteria so the user can pick [1], [2], or [3]."
        }
        AbilityKind::DeepReview => {
            "ABILITY: Deep Corner-Case Review (read-only)\n\
             Goal: Exhaustively audit every corner, edge case, logic bug, panic path, concurrency/state assumption, security risk, and test gap.\n\
             Rules:\n\
             - Do NOT modify any production files.\n\
             - Static preflight already flagged items below; verify them and go deeper — do not waste space on trivial formatting nits.\n\
             - Every finding must cite `file:line`, exact trigger input/scenario, severity (Critical/High/Medium/Low), and concrete fix.\n\
             - End with EXACTLY 3 numbered next-step options:\n\
               1. Fix Critical and High findings with regression tests\n\
               2. Add missing unit tests for uncovered functions\n\
               3. Done (keep review read-only)"
        }
        AbilityKind::FixVerify => {
            "ABILITY: Fix & Verify\n\
             Goal: Diagnose root cause, add a regression test that proves the bug, apply the minimal fix, and verify tests pass with zero warnings.\n\
             Rules:\n\
             - Stay strictly inside the bug scope and pinned Non-Goals.\n\
             - Report exact `file:line` changes and test results."
        }
        AbilityKind::ArchitectPlan => {
            "ABILITY: Architect Plan (read-only)\n\
             Goal: Produce a concrete, ordered implementation plan.\n\
             Rules:\n\
             - Do NOT edit files.\n\
             - List affected files, exact step order, risks/edge cases, and suggested `/split a | b` tracks if work can be parallelized."
        }
        AbilityKind::ScopedBuild => {
            let g = goal.to_ascii_lowercase();
            if g.contains("refactor") || g.contains("without changing") {
                "ABILITY: Scoped Refactor & Gate\n\
                 Goal: Clean up the target code without changing CLI or public behavior.\n\
                 Rules:\n\
                 - Respect all pinned Non-Goals.\n\
                 - Verify existing and new tests pass with zero warnings."
            } else if g.contains("release") || g.contains("ship") {
                "ABILITY: Ship & Release Gate\n\
                 Goal: Verify release readiness (tests passing, zero compiler/clippy warnings, clean CLI behavior).\n\
                 Rules:\n\
                 - Fix blocking warnings/failures cleanly without unrelated churn."
            } else {
                "ABILITY: Scoped Build & Gate\n\
                 Goal: Implement the requested feature cleanly with unit tests.\n\
                 Rules:\n\
                 - Respect all pinned Non-Goals and Done checks.\n\
                 - Verify build and tests pass with zero warnings."
            }
        }
    };

    let mut out = format!(
        "[MISSION ABILITY · {}]\n{}\n\nMission Goal: {}\n",
        kind.badge(),
        contract,
        goal
    );
    if !mission.done_checks.is_empty() {
        out.push_str("\nDone checks:\n");
        for c in &mission.done_checks {
            out.push_str("- ");
            out.push_str(c);
            out.push('\n');
        }
    }
    if !mission.non_goals.is_empty() {
        out.push_str("\nNon-Goals (strict):\n");
        for ng in &mission.non_goals {
            out.push_str("- ");
            out.push_str(ng);
            out.push('\n');
        }
    }
    let preflight = dossier.render_compact();
    if !preflight.trim().is_empty() {
        out.push('\n');
        out.push_str(&preflight);
    }
    out
}

fn scan_corner_cases(root: &Path) -> (Vec<String>, Vec<String>) {
    let mut files = Vec::new();
    collect_source_files(root, root, &mut files);
    files.sort();

    let mut findings = Vec::new();
    let mut gaps = Vec::new();
    let mut total_bytes = 0usize;

    for rel in files.into_iter().take(MAX_SCAN_FILES) {
        let full = root.join(&rel);
        let Ok(content) = std::fs::read_to_string(&full) else {
            continue;
        };
        total_bytes += content.len();
        if total_bytes > MAX_SCAN_BYTES {
            break;
        }
        let rel_str = rel.to_string_lossy();
        let mut in_test_mod = false;
        let mut pub_fns: Vec<(usize, String)> = Vec::new();
        let mut test_body = String::new();

        for (idx, line) in content.lines().enumerate() {
            let line_no = idx + 1;
            let trimmed = line.trim();
            if trimmed.starts_with("#[cfg(test)]") {
                in_test_mod = true;
            }
            if in_test_mod {
                test_body.push_str(line);
                test_body.push('\n');
                continue;
            }
            if trimmed.starts_with("//") {
                continue;
            }
            if let Some(fn_name) = extract_pub_fn_name(trimmed) {
                pub_fns.push((line_no, fn_name));
            }
            if findings.len() < MAX_STATIC_FINDINGS {
                if trimmed.contains("saturating_sub(1)") && trimmed.contains("..") {
                    findings.push(format!(
                        "{rel_str}:{line_no} possible off-by-one range using `saturating_sub(1)`"
                    ));
                } else if trimmed.contains(".len() - 1") && trimmed.contains("..") {
                    findings.push(format!(
                        "{rel_str}:{line_no} possible off-by-one/underflow range using `.len() - 1`"
                    ));
                }
                if trimmed.contains("std::env::args()") {
                    findings.push(format!(
                        "{rel_str}:{line_no} `std::env::args()` panics on non-UTF-8 OS arguments (prefer `args_os`)"
                    ));
                }
                if trimmed.contains(".unwrap()") {
                    findings.push(format!(
                        "{rel_str}:{line_no} `.unwrap()` panic vector in non-test code"
                    ));
                }
                if trimmed.contains("unsafe {") {
                    findings.push(format!(
                        "{rel_str}:{line_no} `unsafe` block requires invariant audit"
                    ));
                }
            }
        }

        for (line_no, fn_name) in pub_fns {
            if gaps.len() >= MAX_TEST_GAPS {
                break;
            }
            if !test_body.contains(&fn_name) {
                gaps.push(format!(
                    "{rel_str}:{line_no} `pub fn {fn_name}` has no unit test reference in module"
                ));
            }
        }
    }

    (findings, gaps)
}

fn extract_pub_fn_name(trimmed: &str) -> Option<String> {
    let rest = trimmed
        .strip_prefix("pub fn ")
        .or_else(|| trimmed.strip_prefix("pub async fn "))?;
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if name.is_empty() { None } else { Some(name) }
}

fn collect_source_files(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
    if out.len() >= MAX_SCAN_FILES {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if path.is_dir() {
            if matches!(
                name_str.as_ref(),
                ".git" | "target" | "node_modules" | ".quel" | "dist" | "build" | "__pycache__"
            ) {
                continue;
            }
            collect_source_files(root, &path, out);
        } else if let Some(ext) = path.extension().and_then(|e| e.to_str())
            && matches!(ext, "rs" | "ts" | "tsx" | "js" | "py" | "go")
            && let Ok(rel) = path.strip_prefix(root)
        {
            out.push(rel.to_path_buf());
            if out.len() >= MAX_SCAN_FILES {
                return;
            }
        }
    }
}

fn run_fast_baseline_check(root: &Path) -> String {
    if !root.join("Cargo.toml").exists() {
        return String::new();
    }
    // N1: NEVER run `cargo check --offline` unsandboxed on the host — Cargo executes
    // untrusted `build.rs`, proc-macros, and `.cargo/config.toml` linkers/wrappers.
    // Route strictly through Warden with a read-only mount of `root`, no network,
    // no host secret dirs, and a tmpfs `CARGO_TARGET_DIR`. Fail closed if Warden is not ready.
    let runner = crate::security::WardenRunner::default_runner();
    let doctor_ready = std::process::Command::new(runner.binary_path())
        .arg("doctor")
        .output()
        .ok()
        .is_some_and(|out| {
            if !out.status.success() {
                return false;
            }
            let combined = format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            crate::security::strip_ansi_escapes(&combined).contains("Status: READY")
        });
    if !doctor_ready {
        return "cargo check --offline: skipped (Warden sandbox unavailable; fail-closed)".into();
    }
    let Some(cargo_bin) = crate::runtime::find_in_path("cargo") else {
        return String::new();
    };
    let canonical_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut read_paths: Vec<PathBuf> = vec![canonical_root.clone()];
    for sys in ["/usr", "/bin", "/sbin", "/lib", "/lib64", "/etc"] {
        let p = PathBuf::from(sys);
        if p.exists() {
            read_paths.push(p);
        }
    }
    if let Some(home) = dirs::home_dir() {
        for rel in [".cargo", ".rustup"] {
            let p = home.join(rel);
            if p.exists() {
                read_paths.push(p);
            }
        }
    }
    if let Some(parent) = cargo_bin.parent() {
        read_paths.push(parent.to_path_buf());
    }
    let mask_paths = crate::security::WardenRunner::collect_worktree_secret_masks(&canonical_root);
    let spec = crate::security::WardenPolicySpec {
        command: vec![
            cargo_bin.to_string_lossy().into_owned(),
            "check".into(),
            "--offline".into(),
            "--message-format=short".into(),
        ],
        read_paths,
        write_paths: Vec::new(),
        allow_hosts: Vec::new(),
        allow_env: vec![
            "PATH".into(),
            "HOME".into(),
            "CARGO_HOME".into(),
            "RUSTUP_HOME".into(),
            "CARGO_TARGET_DIR".into(),
        ],
        run_shell: false,
        mask_secrets: true,
        mask_paths,
        memory_mb: 1024,
        timeout_s: 60,
        pids_max: Some(128),
        cpu_quota_pct: None,
        tmpfs_mb: Some(256),
    };
    let run_id = format!("preflight-{}", uuid::Uuid::new_v4().simple());
    let Ok((mut tokio_cmd, policy_path)) = runner.build_run_command(&run_id, &spec) else {
        return "cargo check --offline: skipped (failed to build Warden policy; fail-closed)"
            .into();
    };
    tokio_cmd
        .current_dir(&canonical_root)
        .env("CARGO_TARGET_DIR", "/tmp/quel-preflight-target");
    let std_cmd = tokio_cmd.as_std_mut();
    let output = std_cmd.output();
    let _ = std::fs::remove_file(&policy_path);
    match output {
        Ok(out) if out.status.success() => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let warnings: Vec<&str> = stderr
                .lines()
                .filter(|l| l.contains("warning:"))
                .take(6)
                .collect();
            if warnings.is_empty() {
                "cargo check --offline (Warden): OK (0 warnings)".into()
            } else {
                let joined = warnings.join("\n");
                let clipped: String = joined.chars().take(MAX_CHECK_CHARS).collect();
                format!("cargo check --offline (Warden): OK with warnings:\n{clipped}")
            }
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let clipped: String = stderr.trim().chars().take(MAX_CHECK_CHARS).collect();
            format!("cargo check --offline (Warden): FAILED:\n{clipped}")
        }
        Err(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orchestrator::mission::{MissionMode, MissionRunner};
    use crate::store::QuelStore;

    #[test]
    fn deep_review_preflight_detects_off_by_one_and_panic_vectors() {
        let dir = std::env::temp_dir().join(format!("quel-ability-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("src/main.rs"),
            "mod parser;\nfn main() { let _ = std::env::args().skip(1).next().unwrap(); }\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("src/parser.rs"),
            "pub fn parse_tags(input: &str) -> Vec<String> {\n\
             let parts: Vec<&str> = input.split(',').collect();\n\
             let mut out = Vec::new();\n\
             for i in 0..parts.len().saturating_sub(1) {\n\
                 out.push(parts[i].to_string());\n\
             }\n\
             out\n\
             }\n\
             #[cfg(test)]\nmod tests { #[test] fn dummy() { assert_eq!(1, 1); } }\n",
        )
        .unwrap();

        let dossier = run_ability_preflight(dir.to_str().unwrap(), AbilityKind::DeepReview);
        assert!(
            dossier
                .static_findings
                .iter()
                .any(|f| f.contains("src/parser.rs") && f.contains("saturating_sub(1)")),
            "must flag off-by-one saturating_sub(1) loop: {:?}",
            dossier.static_findings
        );
        assert!(
            dossier
                .static_findings
                .iter()
                .any(|f| f.contains("src/main.rs") && f.contains("std::env::args()")),
            "must flag std::env::args() panic vector"
        );
        assert!(
            dossier
                .static_findings
                .iter()
                .any(|f| f.contains("src/main.rs") && f.contains(".unwrap()")),
            "must flag .unwrap() panic vector"
        );
        assert!(
            dossier
                .test_coverage_gaps
                .iter()
                .any(|g| g.contains("parse_tags")),
            "must flag pub fn parse_tags missing unit test"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ability_prompts_stay_compact_and_mode_specific() {
        let store = QuelStore::open_in_memory().unwrap();
        let runner = MissionRunner::new(store, "/tmp/p2a-ability", "@devin");

        let unsure = runner
            .start(MissionMode::Unsure, "can we add workers?")
            .unwrap();
        let dossier = PreflightDossier {
            ability: Some(AbilityKind::Brainstorm),
            repo_pulse: "project=taskcli stack=Rust".into(),
            ..PreflightDossier::default()
        };
        let p_unsure = compile_ability_prompt(&unsure, &dossier);
        assert!(p_unsure.contains("EXACTLY 3 numbered options"));
        assert!(p_unsure.contains("native web/docs research"));
        assert!(
            p_unsure.len() < 2400,
            "ability prompt must stay compact (~<600 tokens)"
        );

        let review = runner
            .start(MissionMode::Review, "review src/parser.rs")
            .unwrap();
        let p_review = compile_ability_prompt(&review, &dossier);
        assert!(p_review.contains("Deep Corner-Case Review"));
        assert!(p_review.contains("Do NOT modify any production files"));
        assert!(p_review.contains("1. Fix Critical and High findings"));
    }
}
