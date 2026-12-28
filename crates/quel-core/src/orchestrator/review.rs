//! Fresh Read-Only Black-Box `/review` Verifier.
//!
//! - Runs with ZERO prior builder chat transcript (prevents self-consistency bias).
//! - Enforces strictly read-only permissions outside `.quel/qa/*`.
//! - Static anti-cheat gate rejects Playwright API-mocking (`page.route` on `/api/`)
//!   and tautological assertions before running any E2E script.
//! - Uses strict 3-state verdicts (`Pass`, `Fail`, `Blocked`) — never fakes a `Pass`.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum JourneyVerdict {
    Pass {
        journey: String,
        proof: String,
    },
    Fail {
        journey: String,
        repro: String,
        observed: String,
        expected: String,
        suspected_paths: Vec<String>,
    },
    Blocked {
        journey: String,
        missing_prereq: String,
    },
}

impl JourneyVerdict {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Pass { .. } => "PASS",
            Self::Fail { .. } => "FAIL",
            Self::Blocked { .. } => "BLOCKED",
        }
    }

    pub fn journey(&self) -> &str {
        match self {
            Self::Pass { journey, .. }
            | Self::Fail { journey, .. }
            | Self::Blocked { journey, .. } => journey,
        }
    }

    /// Compact 4-line reproduction routed back to the owning worker on `[f] Fix Failed`.
    pub fn compact_repro(&self) -> Option<String> {
        match self {
            Self::Fail {
                journey,
                repro,
                observed,
                expected,
                suspected_paths,
            } => Some(format!(
                "Journey: {journey}\nRepro: {repro}\nObserved: {observed}\nExpected: {expected} (paths: {})",
                if suspected_paths.is_empty() {
                    "unknown".to_string()
                } else {
                    suspected_paths.join(", ")
                }
            )),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewReport {
    pub target: String,
    pub verdicts: Vec<JourneyVerdict>,
    pub diff_stat: String,
}

impl ReviewReport {
    pub fn counts(&self) -> (usize, usize, usize) {
        let mut pass = 0;
        let mut fail = 0;
        let mut blocked = 0;
        for v in &self.verdicts {
            match v {
                JourneyVerdict::Pass { .. } => pass += 1,
                JourneyVerdict::Fail { .. } => fail += 1,
                JourneyVerdict::Blocked { .. } => blocked += 1,
            }
        }
        (pass, fail, blocked)
    }

    pub fn first_failure_repro(&self) -> Option<String> {
        self.verdicts.iter().find_map(JourneyVerdict::compact_repro)
    }

    pub fn render_summary(&self) -> String {
        let (pass, fail, blocked) = self.counts();
        let mut out = format!(
            "Review report · {} ({pass} PASS · {fail} FAIL · {blocked} BLOCKED)\n",
            self.target
        );
        for v in &self.verdicts {
            match v {
                JourneyVerdict::Pass { journey, proof } => {
                    out.push_str(&format!("- [PASS] {journey} — {proof}\n"));
                }
                JourneyVerdict::Fail {
                    journey,
                    observed,
                    expected,
                    ..
                } => {
                    out.push_str(&format!(
                        "- [FAIL] {journey} — observed: {observed} (expected: {expected})\n"
                    ));
                }
                JourneyVerdict::Blocked {
                    journey,
                    missing_prereq,
                } => {
                    out.push_str(&format!(
                        "- [BLOCKED] {journey} — missing: {missing_prereq}\n"
                    ));
                }
            }
        }
        out
    }

    pub fn save_json(&self, project_root: &Path) -> Result<std::path::PathBuf> {
        let qa_dir = project_root.join(".quel").join("qa");
        fs::create_dir_all(&qa_dir)?;
        let out = qa_dir.join("report.json");
        fs::write(&out, serde_json::to_string_pretty(self)?)?;
        Ok(out)
    }
}

/// Strictly enforce `@verifier` write boundary: ONLY `.quel/qa/*` is writable.
/// Rejects any attempt to modify `src/`, `crates/`, tests, or traverse outside `.quel/qa/`.
pub fn check_verifier_write_path(rel_path: &str) -> Result<()> {
    let normalized = rel_path.trim().replace('\\', "/");
    let stripped = normalized.strip_prefix("./").unwrap_or(&normalized);
    if stripped.is_empty() || stripped.starts_with('/') || stripped.contains("..") {
        anyhow::bail!(
            "@verifier write denied for `{rel_path}`: only .quel/qa/* paths are writable"
        );
    }
    if stripped == ".quel/qa" || stripped.starts_with(".quel/qa/") {
        Ok(())
    } else {
        anyhow::bail!(
            "@verifier write denied for `{rel_path}`: application source and tests are read-only"
        )
    }
}

/// Static anti-cheat gate for generated Playwright/E2E verification scripts.
/// Rejects local API mocking (`page.route(` on `/api/`) and tautological/empty assertions.
pub fn validate_e2e_script_anti_cheat(script: &str) -> Result<()> {
    let lower = script.to_lowercase();
    if lower.contains("page.route(") && lower.contains("/api/") {
        anyhow::bail!("Anti-cheat rejection: Playwright script mocks local `/api/` via page.route(");
    }
    if lower.contains("route.fulfill(") && lower.contains("/api/") {
        anyhow::bail!(
            "Anti-cheat rejection: Playwright script fakes `/api/` responses via route.fulfill("
        );
    }
    if lower.contains("expect(true).tobe(true)") || lower.contains("expect(1).tobe(1)") {
        anyhow::bail!("Anti-cheat rejection: tautological assertion detected");
    }
    if !lower.contains("expect(") && !lower.contains("assert") {
        anyhow::bail!("Anti-cheat rejection: E2E script contains no assertions");
    }
    Ok(())
}

/// Return a `Blocked` verdict when a required binary or env var is absent (never fake a `Pass`).
pub fn check_prereq_verdict(
    journey: &str,
    required_bin: Option<&str>,
    required_env: Option<&str>,
) -> Option<JourneyVerdict> {
    if let Some(env_key) = required_env
        && std::env::var(env_key)
            .map(|v| v.trim().is_empty())
            .unwrap_or(true)
    {
        return Some(JourneyVerdict::Blocked {
            journey: journey.to_string(),
            missing_prereq: format!("missing env var {env_key}"),
        });
    }
    if let Some(bin) = required_bin {
        let found = Command::new("which")
            .arg(bin)
            .output()
            .is_ok_and(|o| o.status.success());
        if !found {
            return Some(JourneyVerdict::Blocked {
                journey: journey.to_string(),
                missing_prereq: format!("missing binary `{bin}`"),
            });
        }
    }
    None
}

/// Run a fresh read-only black-box review preflight using ONLY `.quel/context-pack.md`,
/// `.quel/mission.md`, and `git diff --stat` (zero prior builder chat transcript).
pub fn run_review_preflight(project_root: &Path, target: &str) -> ReviewReport {
    let diff_stat = Command::new("git")
        .arg("-C")
        .arg(project_root)
        .args(["diff", "--stat"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();

    let mut verdicts = Vec::new();
    let mission_path = project_root.join(".quel").join("mission.md");
    let has_mission = mission_path.exists();
    if has_mission {
        verdicts.push(JourneyVerdict::Pass {
            journey: "mission.md present".into(),
            proof: mission_path.display().to_string(),
        });
    }

    // Detect web project requiring Playwright.
    let is_web = project_root.join("package.json").exists();
    if is_web {
        if let Some(blocked) =
            check_prereq_verdict("Web E2E user journeys", Some("playwright"), None)
        {
            verdicts.push(blocked);
        } else {
            verdicts.push(JourneyVerdict::Pass {
                journey: "Playwright binary available".into(),
                proof: "which playwright succeeded".into(),
            });
        }
    }

    // Report git diff hygiene.
    if diff_stat.is_empty() {
        verdicts.push(JourneyVerdict::Blocked {
            journey: "Diff verification".into(),
            missing_prereq: "no uncommitted git diff found to verify".into(),
        });
    } else {
        verdicts.push(JourneyVerdict::Pass {
            journey: "Git diff captured".into(),
            proof: diff_stat.lines().last().unwrap_or("diff ready").to_string(),
        });
    }

    let report = ReviewReport {
        target: if target.trim().is_empty() {
            "workspace".into()
        } else {
            target.trim().to_string()
        },
        verdicts,
        diff_stat,
    };
    let _ = report.save_json(project_root);
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifier_write_guard_allows_only_quel_qa() {
        assert!(check_verifier_write_path(".quel/qa/report.json").is_ok());
        assert!(check_verifier_write_path(".quel/qa/screenshots/home.png").is_ok());
        assert!(check_verifier_write_path("./.quel/qa/check.spec.ts").is_ok());

        assert!(check_verifier_write_path("src/app/api/bookings/route.ts").is_err());
        assert!(check_verifier_write_path("crates/quel-core/src/lib.rs").is_err());
        assert!(check_verifier_write_path(".quel/qa/../../src/main.rs").is_err());
        assert!(check_verifier_write_path("/etc/passwd").is_err());
    }

    #[test]
    fn anti_cheat_gate_rejects_api_mocking_and_accepts_real_checks() {
        let cheat = r#"
            await page.route("**/api/**", route => route.fulfill({ status: 200, body: "{}" }));
            await page.goto("http://localhost:3000");
            await expect(page.locator("h1")).toBeVisible();
        "#;
        assert!(validate_e2e_script_anti_cheat(cheat).is_err());

        let tautology = r#"
            await page.goto("http://localhost:3000");
            expect(true).toBe(true);
        "#;
        assert!(validate_e2e_script_anti_cheat(tautology).is_err());

        let clean = r#"
            await page.goto("http://localhost:3000/dashboard");
            await expect(page.locator("h1")).toContainText("Dashboard");
        "#;
        assert!(validate_e2e_script_anti_cheat(clean).is_ok());
    }

    #[test]
    fn missing_env_or_binary_returns_blocked_never_pass() {
        let v_env = check_prereq_verdict(
            "Stripe webhook",
            None,
            Some("QUEL_DEFINITELY_MISSING_TEST_ENV_VAR_999"),
        )
        .expect("should block");
        assert_eq!(v_env.label(), "BLOCKED");
        assert!(matches!(v_env, JourneyVerdict::Blocked { .. }));

        let v_bin = check_prereq_verdict(
            "Browser flow",
            Some("quel-nonexistent-playwright-bin-999"),
            None,
        )
        .expect("should block");
        assert_eq!(v_bin.label(), "BLOCKED");
    }
}
