use crate::models::Bot;
use thiserror::Error;

/// Maximum recursive inter-bot delegation depth (`@ceo -> @cto -> @reviewer`).
pub const MAX_DELEGATION_DEPTH: usize = 3;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DelegationError {
    #[error("Delegation cycle detected: {0} is already in chain {1:?}")]
    CycleDetected(String, Vec<String>),
    #[error("Max delegation depth ({MAX_DELEGATION_DEPTH}) exceeded")]
    MaxDepthExceeded,
    #[error("Target bot `{0}` not found in workspace")]
    TargetNotFound(String),
}

#[derive(Debug, Clone)]
pub struct DelegationHandoff {
    pub id: String,
    pub from_handle: String,
    pub to_handle: String,
    pub task_brief: String,
    pub capsule_prompt: String,
    pub chain: Vec<String>,
}

/// Extract all valid sibling bot `@handles` mentioned in a message (ignoring `@provider`/`@model`/`@effort`).
pub fn extract_mentioned_bots(text: &str, bots: &[Bot], exclude_handle: Option<&str>) -> Vec<String> {
    let mut found = Vec::new();
    for raw_tok in text.split_whitespace() {
        let cleaned = raw_tok
            .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '@' && c != '-' && c != '_')
            .to_lowercase();
        if !cleaned.starts_with('@') {
            continue;
        }
        if matches!(cleaned.as_str(), "@provider" | "@model" | "@effort" | "@you") {
            continue;
        }
        if let Some(ex) = exclude_handle {
            if cleaned == ex.to_lowercase() {
                continue;
            }
        }
        if let Some(bot) = bots.iter().find(|b| b.handle.to_lowercase() == cleaned) {
            if !found.contains(&bot.handle) {
                found.push(bot.handle.clone());
            }
        }
    }
    found
}

/// Build a safe, Warden-inheriting delegation handoff capsule with depth & cycle guards.
pub fn build_delegation_handoff(
    from_handle: &str,
    to_handle: &str,
    task_brief: &str,
    prior_chain: &[String],
    bots: &[Bot],
) -> Result<DelegationHandoff, DelegationError> {
    let target = bots
        .iter()
        .find(|b| b.handle.eq_ignore_ascii_case(to_handle))
        .ok_or_else(|| DelegationError::TargetNotFound(to_handle.to_string()))?;

    let mut chain = prior_chain.to_vec();
    if chain.is_empty() {
        chain.push(from_handle.to_string());
    }
    if chain.iter().any(|h| h.eq_ignore_ascii_case(&target.handle)) {
        return Err(DelegationError::CycleDetected(target.handle.clone(), chain));
    }
    if chain.len() >= MAX_DELEGATION_DEPTH {
        return Err(DelegationError::MaxDepthExceeded);
    }
    chain.push(target.handle.clone());

    let id = format!("DEL-{}", &uuid::Uuid::new_v4().to_string()[..6].to_uppercase());
    let capsule_prompt = format!(
        "[DELEGATED TASK {id} from {from_handle} -> {}]\n\
         Chain: {}\n\
         Worktree: {}\n\
         Warden Rule: Inherit strict sandbox & HITL approval policy (never bypass /approve).\n\
         Brief: {}",
        target.handle,
        chain.join(" -> "),
        target.worktree,
        task_brief.trim()
    );

    Ok(DelegationHandoff {
        id,
        from_handle: from_handle.to_string(),
        to_handle: target.handle.clone(),
        task_brief: task_brief.trim().to_string(),
        capsule_prompt,
        chain,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{BotPowers, BotRole, PoolState};

    fn sample_bots() -> Vec<Bot> {
        vec![
            Bot {
                name: "CEO".into(),
                handle: "@ceo".into(),
                role: BotRole::Custom,
                pool: PoolState::Hot,
                runtime: "gemini".into(),
                worktree: ".".into(),
                rss_mib: 0.0,
                status_text: "Ready".into(),
                instructions: "CEO".into(),
                powers: BotPowers::default(),
            },
            Bot {
                name: "CTO".into(),
                handle: "@cto".into(),
                role: BotRole::CodingBuilder,
                pool: PoolState::Hot,
                runtime: "claude".into(),
                worktree: ".".into(),
                rss_mib: 0.0,
                status_text: "Ready".into(),
                instructions: "CTO".into(),
                powers: BotPowers::default(),
            },
        ]
    }

    #[test]
    fn extracts_sibling_bot_mentions() {
        let bots = sample_bots();
        let m = extract_mentioned_bots("Hey @cto please audit SQLite and ignore @model", &bots, Some("@ceo"));
        assert_eq!(m, vec!["@cto".to_string()]);
    }

    #[test]
    fn blocks_cycle() {
        let bots = sample_bots();
        let chain = vec!["@ceo".to_string(), "@cto".to_string()];
        let err = build_delegation_handoff("@cto", "@ceo", "bounce back", &chain, &bots).unwrap_err();
        assert!(matches!(err, DelegationError::CycleDetected(_, _)));
    }
}
