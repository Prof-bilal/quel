use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskComplexity {
    DraftOrTriage,
    SingleFileEdit,
    MultiFileRefactor,
    SecurityAudit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RouteTier {
    Tier1LocalZeroCost, // Ollama / local small model ($0)
    Tier2MidFrontier,   // Sonnet / Gemini Pro / Codex
    Tier2DeepFrontier,  // Opus / deep reasoning
}

/// Deterministic cost-tier router: sends drafting/triage to $0 local Tier-1 models
/// and reserves frontier spend for complex multi-file diffs & security audits.
pub fn route_model_tier(complexity: TaskComplexity, local_ollama_ready: bool) -> RouteTier {
    match complexity {
        TaskComplexity::DraftOrTriage if local_ollama_ready => RouteTier::Tier1LocalZeroCost,
        TaskComplexity::DraftOrTriage | TaskComplexity::SingleFileEdit => {
            RouteTier::Tier2MidFrontier
        }
        TaskComplexity::MultiFileRefactor | TaskComplexity::SecurityAudit => {
            RouteTier::Tier2DeepFrontier
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidateResult {
    pub model: String,
    pub passed_checks: bool,
    pub quality_score: f32, // 0.0..=100.0
    pub cost_usd: f64,
    pub latency_ms: u32,
    pub peak_pss_mib: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelCheckVerdict {
    pub winner: String,
    pub summary: String,
    pub savings_pct: f32,
}

/// Compare two A/B Arena candidates across pass/fail, quality parity (within 5 pts),
/// USD cost, and latency to decide whether a cheaper/local model can be promoted.
pub fn evaluate_ab_match(a: &CandidateResult, b: &CandidateResult) -> ModelCheckVerdict {
    if a.passed_checks && !b.passed_checks {
        return ModelCheckVerdict {
            winner: a.model.clone(),
            summary: format!("{} passed checks while {} failed", a.model, b.model),
            savings_pct: 0.0,
        };
    }
    if b.passed_checks && !a.passed_checks {
        let savings = calc_savings(a.cost_usd, b.cost_usd);
        return ModelCheckVerdict {
            winner: b.model.clone(),
            summary: format!("{} passed checks while {} failed", b.model, a.model),
            savings_pct: savings,
        };
    }

    // Both passed (or both failed): if quality is within 5 points, promote the cheaper model
    if (a.quality_score - b.quality_score).abs() <= 5.0 {
        if b.cost_usd < a.cost_usd {
            let savings = calc_savings(a.cost_usd, b.cost_usd);
            return ModelCheckVerdict {
                winner: b.model.clone(),
                summary: format!(
                    "Parity ({:.0} vs {:.0}) -> promote {} ({:.0}% cheaper, {}ms)",
                    b.quality_score, a.quality_score, b.model, savings, b.latency_ms
                ),
                savings_pct: savings,
            };
        } else if a.cost_usd < b.cost_usd {
            let savings = calc_savings(b.cost_usd, a.cost_usd);
            return ModelCheckVerdict {
                winner: a.model.clone(),
                summary: format!(
                    "Parity ({:.0} vs {:.0}) -> keep {} ({:.0}% cheaper, {}ms)",
                    a.quality_score, b.quality_score, a.model, savings, a.latency_ms
                ),
                savings_pct: savings,
            };
        }
    }

    if a.quality_score >= b.quality_score {
        ModelCheckVerdict {
            winner: a.model.clone(),
            summary: format!(
                "{} wins on quality ({:.0} vs {:.0})",
                a.model, a.quality_score, b.quality_score
            ),
            savings_pct: 0.0,
        }
    } else {
        let savings = calc_savings(a.cost_usd, b.cost_usd);
        ModelCheckVerdict {
            winner: b.model.clone(),
            summary: format!(
                "{} wins on quality ({:.0} vs {:.0})",
                b.model, b.quality_score, a.quality_score
            ),
            savings_pct: savings,
        }
    }
}

fn calc_savings(expensive: f64, cheap: f64) -> f32 {
    if expensive <= 0.0 || cheap >= expensive {
        return 0.0;
    }
    (((expensive - cheap) / expensive) * 100.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn promotes_zero_cost_local_model_when_within_quality_parity() {
        let frontier = CandidateResult {
            model: "claude-sonnet-4-6".into(),
            passed_checks: true,
            quality_score: 92.0,
            cost_usd: 0.02,
            latency_ms: 1400,
            peak_pss_mib: 42.0,
        };
        let local = CandidateResult {
            model: "qwen2.5-coder:14b".into(),
            passed_checks: true,
            quality_score: 89.0,
            cost_usd: 0.0,
            latency_ms: 650,
            peak_pss_mib: 12.0,
        };
        let v = evaluate_ab_match(&frontier, &local);
        assert_eq!(v.winner, "qwen2.5-coder:14b");
        assert!(v.savings_pct >= 99.0);
        assert_eq!(
            route_model_tier(TaskComplexity::DraftOrTriage, true),
            RouteTier::Tier1LocalZeroCost
        );
    }
}
