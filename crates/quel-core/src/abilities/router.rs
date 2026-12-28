//! 3-tier zero-bloat ability router.
//! - Tier 0: `always` scope + explicit commands + `@ability:<name>` mentions
//! - Tier 1: deterministic trigger + file_glob scorer (top K <= 2, threshold >= 0.65)
//! - Tier 2: optional `AbilityTieBreaker` trait hook for ambiguous long prompts (> 12 words)

use super::{AbilityBundle, AbilityScope, RouteDecision};

pub const MAX_TURN_ABILITIES: usize = 2;
pub const MIN_SCORE_THRESHOLD: f32 = 0.65;

/// Optional Tier-2 LLM tie-breaker taking only a compact 1-line `name: summary` catalog.
pub trait AbilityTieBreaker: Send + Sync {
    fn pick(&self, prompt: &str, catalog: &[(String, String)]) -> Option<String>;
}

#[derive(Debug, Default)]
pub struct NoopTieBreaker;

impl AbilityTieBreaker for NoopTieBreaker {
    fn pick(&self, _prompt: &str, _catalog: &[(String, String)]) -> Option<String> {
        None
    }
}

pub fn route_turn(
    bundles: &[AbilityBundle],
    user_prompt: &str,
    command: Option<&str>,
    detected_files: &[String],
    tie_breaker: &dyn AbilityTieBreaker,
) -> RouteDecision {
    let lower = user_prompt.to_lowercase();
    let mut always_loaded: Vec<String> = bundles
        .iter()
        .filter(|b| b.manifest.scope == AbilityScope::Always)
        .map(|b| b.manifest.name.clone())
        .collect();
    always_loaded.sort();

    let mut turn_loaded: Vec<String> = Vec::new();
    let mut reasons: Vec<String> = Vec::new();

    // Tier 0a: explicit command mapping
    let cmd = command
        .map(|c| c.trim().to_lowercase())
        .or_else(|| {
            lower
                .split_whitespace()
                .next()
                .filter(|t| t.starts_with('/'))
                .map(str::to_string)
        });
    if let Some(c) = cmd.as_deref() {
        let mapped = match c {
            "/mission" | "/split" => Some("mission-architect"),
            "/review" => Some("review"),
            _ => None,
        };
        if let Some(name) = mapped
            && bundles.iter().any(|b| b.manifest.name == name)
            && !turn_loaded.contains(&name.to_string())
        {
            turn_loaded.push(name.to_string());
            reasons.push(format!("cmd:{c}->{name}"));
        }
    }

    // Tier 0b: inline `@ability:<name>` mentions
    for token in lower.split_whitespace() {
        if let Some(rest) = token.strip_prefix("@ability:") {
            let name = rest.trim_matches(|ch: char| !ch.is_ascii_alphanumeric() && ch != '-' && ch != '_');
            if !name.is_empty()
                && bundles.iter().any(|b| b.manifest.name == name)
                && !always_loaded.contains(&name.to_string())
                && !turn_loaded.contains(&name.to_string())
                && turn_loaded.len() < MAX_TURN_ABILITIES
            {
                turn_loaded.push(name.to_string());
                reasons.push(format!("mention:{name}"));
            }
        }
    }

    // Tier 1: deterministic trigger + file_glob scoring on `on_demand` abilities
    if turn_loaded.len() < MAX_TURN_ABILITIES {
        let mut scored: Vec<(f32, String)> = bundles
            .iter()
            .filter(|b| {
                b.manifest.scope == AbilityScope::OnDemand
                    && !always_loaded.contains(&b.manifest.name)
                    && !turn_loaded.contains(&b.manifest.name)
            })
            .filter_map(|b| {
                let score = score_ability(b, &lower, detected_files);
                (score >= MIN_SCORE_THRESHOLD).then(|| (score, b.manifest.name.clone()))
            })
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        for (score, name) in scored {
            if turn_loaded.len() >= MAX_TURN_ABILITIES {
                break;
            }
            turn_loaded.push(name.clone());
            reasons.push(format!("tier1:{name}({score:.2})"));
        }
    }

    // Tier 2: optional tie-breaker only when Tier 1 returned nothing on prompts > 12 words
    if turn_loaded.is_empty() && user_prompt.split_whitespace().count() > 12 {
        let catalog: Vec<(String, String)> = bundles
            .iter()
            .filter(|b| b.manifest.scope == AbilityScope::OnDemand)
            .map(|b| (b.manifest.name.clone(), b.manifest.summary.clone()))
            .collect();
        if let Some(pick) = tie_breaker.pick(user_prompt, &catalog)
            && bundles.iter().any(|b| b.manifest.name == pick)
        {
            turn_loaded.push(pick.clone());
            reasons.push(format!("tier2:{pick}"));
        }
    }

    let reason = if reasons.is_empty() {
        "always-only".to_string()
    } else {
        reasons.join(", ")
    };

    RouteDecision {
        always_loaded,
        turn_loaded,
        reason,
    }
}

fn score_ability(bundle: &AbilityBundle, lower_prompt: &str, detected_files: &[String]) -> f32 {
    let mut score = 0.0f32;
    let trigger_hits = bundle
        .manifest
        .triggers
        .iter()
        .filter(|t| {
            let tl = t.to_lowercase();
            !tl.is_empty() && lower_prompt.contains(&tl)
        })
        .count();
    if trigger_hits > 0 {
        score += 0.70 + (trigger_hits.saturating_sub(1) as f32 * 0.15).min(0.30);
    }
    let glob_hits = bundle
        .manifest
        .file_globs
        .iter()
        .filter(|g| detected_files.iter().any(|f| simple_glob_match(g, f)))
        .count();
    if glob_hits > 0 {
        score += 0.20;
    }
    score
}

fn simple_glob_match(pattern: &str, file: &str) -> bool {
    let p = pattern.trim().to_lowercase();
    let f = file.trim().to_lowercase();
    if let Some(ext) = p.strip_prefix('*') {
        f.ends_with(ext)
    } else if let Some(prefix) = p.strip_suffix('*') {
        f.starts_with(prefix)
    } else {
        f == p || f.ends_with(&format!("/{p}"))
    }
}
