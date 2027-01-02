use crate::models::{Bot, ToolCallRecord};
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
    #[error(
        "Privilege escalation blocked (N6): read-only `{0}` cannot delegate to read-write/shell `{1}`"
    )]
    PrivilegeEscalationBlocked(String, String),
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
pub fn extract_mentioned_bots(
    text: &str,
    bots: &[Bot],
    exclude_handle: Option<&str>,
) -> Vec<String> {
    let mut found = Vec::new();
    for raw_tok in text.split_whitespace() {
        let cleaned = raw_tok
            .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '@' && c != '-' && c != '_')
            .to_lowercase();
        if !cleaned.starts_with('@') {
            continue;
        }
        if matches!(
            cleaned.as_str(),
            "@provider" | "@model" | "@effort" | "@you"
        ) {
            continue;
        }
        if let Some(ex) = exclude_handle
            && cleaned == ex.to_lowercase()
        {
            continue;
        }
        if let Some(bot) = bots.iter().find(|b| b.handle.to_lowercase() == cleaned)
            && !found.contains(&bot.handle)
        {
            found.push(bot.handle.clone());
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

    // N6: Enforce least-privilege delegation — a read-only bot can NEVER delegate to a
    // read-write or shell-enabled bot to bypass its own Warden restrictions.
    if let Some(sender) = bots
        .iter()
        .find(|b| b.handle.eq_ignore_ascii_case(from_handle))
    {
        let sender_ro = !sender.powers.edit_worktree && !sender.powers.run_shell;
        let target_rw = target.powers.edit_worktree || target.powers.run_shell;
        if sender_ro && target_rw {
            return Err(DelegationError::PrivilegeEscalationBlocked(
                sender.handle.clone(),
                target.handle.clone(),
            ));
        }
    }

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

    let id = format!(
        "DEL-{}",
        uuid::Uuid::new_v4().to_string()[..6].to_uppercase()
    );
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

/// Extract a concise 2-3 line summary from a delegated bot's output and any created/modified
/// files or media assets referenced in its tool calls.
pub fn extract_completion_summary(
    full_text: &str,
    tool_calls: &[ToolCallRecord],
) -> (String, Vec<String>) {
    let summary_lines: Vec<String> = full_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("```"))
        .take(3)
        .map(|l| l.chars().take(140).collect())
        .collect();
    let summary = if summary_lines.is_empty() {
        "(completed with no text output)".to_string()
    } else {
        summary_lines.join("\n")
    };

    let mut artifacts = Vec::new();
    for tc in tool_calls {
        let lower_name = tc.name.to_lowercase();
        let is_mutating_or_media = lower_name.contains("write")
            || lower_name.contains("edit")
            || lower_name.contains("patch")
            || lower_name.contains("image")
            || lower_name.contains("video")
            || lower_name.contains("create")
            || tc.summary.contains(".png")
            || tc.summary.contains(".mp4")
            || tc.summary.contains(".svg")
            || tc.summary.contains(".md")
            || tc.summary.contains(".rs");
        if is_mutating_or_media && !tc.summary.trim().is_empty() {
            let entry = format!("{} ({})", tc.summary.trim(), tc.name);
            if !artifacts.contains(&entry) {
                artifacts.push(entry);
            }
        }
    }
    (summary, artifacts)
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
                provider: "gemini".into(),
                model: "gemini-2.5-pro".into(),
                effort: "high".into(),
                worktree: ".".into(),
                rss_mib: 0.0,
                status_text: "Ready".into(),
                instructions: "CEO".into(),
                powers: BotPowers::default(),
                avatar: "◈".into(),
            },
            Bot {
                name: "CTO".into(),
                handle: "@cto".into(),
                role: BotRole::CodingBuilder,
                pool: PoolState::Hot,
                runtime: "claude".into(),
                provider: "claude".into(),
                model: "claude-sonnet-4-6".into(),
                effort: "high".into(),
                worktree: ".".into(),
                rss_mib: 0.0,
                status_text: "Ready".into(),
                instructions: "CTO".into(),
                powers: BotPowers::default(),
                avatar: "◈".into(),
            },
        ]
    }

    #[test]
    fn extracts_sibling_bot_mentions() {
        let bots = sample_bots();
        let m = extract_mentioned_bots(
            "Hey @cto please audit SQLite and ignore @model",
            &bots,
            Some("@ceo"),
        );
        assert_eq!(m, vec!["@cto".to_string()]);
    }

    #[test]
    fn blocks_cycle() {
        let bots = sample_bots();
        let chain = vec!["@ceo".to_string(), "@cto".to_string()];
        let err =
            build_delegation_handoff("@cto", "@ceo", "bounce back", &chain, &bots).unwrap_err();
        assert!(matches!(err, DelegationError::CycleDetected(_, _)));
    }
}
