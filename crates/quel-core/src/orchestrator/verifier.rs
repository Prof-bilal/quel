//! Universal `@verifier` Gate, Deep Research Evidence-Ledger Citation Auditor,
//! and VPS/DevOps Dry-Run Plan Generator (Phase 7 Pro Multi-Role Studio).
//!
//! Solves silent rule decay & fake verification (#12): catches deleted test assertions,
//! unverified "tests passed" claims, uncited research facts, and un-previewed VPS mutations.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationVerdict {
    pub passed: bool,
    pub issues: Vec<String>,
    pub summary: String,
}

/// Inspect a coding agent's unified diff + reply for test-cheating (deleted assertions /
/// `#[ignore]` / `.skip(`) and fake verification claims without executed check output.
pub fn verify_coding_turn(
    unified_diff: &str,
    agent_reply: &str,
    observed_check_passed: bool,
) -> VerificationVerdict {
    let mut issues = Vec::new();
    let mut removed_assertions = 0usize;
    let mut added_skips = 0usize;

    for line in unified_diff.lines() {
        if line.starts_with('-') && !line.starts_with("---") {
            let l = line[1..].trim();
            if l.starts_with("assert")
                || l.contains("assert_eq!")
                || l.contains("assert_ne!")
                || l.contains("expect(")
                || l.contains("toEqual(")
                || l.contains("toBe(")
            {
                removed_assertions += 1;
            }
        }
        if line.starts_with('+') && !line.starts_with("+++") {
            let l = line[1..].trim();
            if l.contains("#[ignore]") || l.contains(".skip(") || l.contains("pytest.mark.skip") {
                added_skips += 1;
            }
        }
    }

    if removed_assertions > 0 {
        issues.push(format!(
            "Detected {removed_assertions} removed test assertion(s) in diff — verify intent before merging."
        ));
    }
    if added_skips > 0 {
        issues.push(format!(
            "Detected {added_skips} newly skipped/ignored test(s) in diff."
        ));
    }

    let reply_lower = agent_reply.to_ascii_lowercase();
    let claims_verified = reply_lower.contains("all tests pass")
        || reply_lower.contains("tests passed")
        || reply_lower.contains("verified successfully")
        || reply_lower.contains("cargo test passed");
    if claims_verified && !observed_check_passed {
        issues.push(
            "Agent claimed tests/checks passed, but no passing verification command was observed in tool output."
                .into(),
        );
    }

    let passed = issues.is_empty();
    let summary = if passed {
        "✓ @verifier: no test-cheating or unverified claims detected".into()
    } else {
        format!("⚠ @verifier flagged {} issue(s)", issues.len())
    };
    VerificationVerdict {
        passed,
        issues,
        summary,
    }
}

/// Audit a Deep Research report against `quel-rea` Evidence Ledger discipline:
/// requires concrete source URLs (`https://...` or `file://...`) for factual bullet claims.
pub fn audit_research_citations(report_markdown: &str) -> VerificationVerdict {
    let mut uncited_claims = Vec::new();
    let mut cited_count = 0usize;

    for raw in report_markdown.lines() {
        let line = raw.trim();
        let is_claim_bullet = (line.starts_with("- ") || line.starts_with("* "))
            && line.len() > 30
            && line.chars().any(|c| c.is_ascii_digit());
        if !is_claim_bullet {
            continue;
        }
        let has_source = line.contains("https://")
            || line.contains("http://")
            || line.contains("file://")
            || line.contains("[source");
        if has_source {
            cited_count += 1;
        } else {
            uncited_claims.push(line.chars().take(90).collect::<String>());
        }
    }

    let mut issues = Vec::new();
    if !uncited_claims.is_empty() {
        issues.push(format!(
            "{} numeric/factual bullet claim(s) missing source URLs (e.g. `{}`)",
            uncited_claims.len(),
            uncited_claims[0]
        ));
    }
    let passed = issues.is_empty();
    let summary = if passed {
        format!("✓ Evidence Ledger: {cited_count} cited claim(s), 0 uncited")
    } else {
        format!(
            "⚠ Evidence Ledger: {} uncited claim(s)",
            uncited_claims.len()
        )
    };
    VerificationVerdict {
        passed,
        issues,
        summary,
    }
}

/// Build a mandatory VPS/DevOps `dry-run -> diff -> Warden HITL -> execute -> health-check`
/// checklist prompt for `BotRole::OpsEngineer` over `SshQuelBox`.
pub fn build_ops_dry_run_plan(target_box: &str, objective: &str) -> String {
    format!(
        "VPS / DEVOPS EXECUTION PROTOCOL (`{target_box}`):\n\
         1. DRY-RUN: Inspect current state read-only (`systemctl status`, `df -h`, `nginx -t`, `--dry-run`).\n\
         2. DIFF: Print exact config/unit diff and blast radius.\n\
         3. WARDEN HITL: Pause for explicit human approval before any mutating command.\n\
         4. EXECUTE: Apply change atomically with rollback command ready.\n\
         5. HEALTH-CHECK: Verify service health and exit status.\n\
         OBJECTIVE: {}",
        objective.trim()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifier_catches_deleted_assertions_and_fake_verification() {
        let diff = "-    assert_eq!(x, 42);\n+    #[ignore]\n";
        let verdict = verify_coding_turn(diff, "All tests passed!", false);
        assert!(!verdict.passed);
        assert_eq!(verdict.issues.len(), 3);

        let clean = verify_coding_turn("+    let y = 1;\n", "All tests passed!", true);
        assert!(clean.passed);
    }

    #[test]
    fn research_auditor_flags_uncited_numeric_claims() {
        let bad = "- Revenue grew 42% in Q4 2026 across enterprise accounts.";
        assert!(!audit_research_citations(bad).passed);

        let good = "- Revenue grew 42% in Q4 2026 (https://example.com/q4-report).";
        assert!(audit_research_citations(good).passed);
    }
}
