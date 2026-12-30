//! Hard Token & Quota Binding ("Usage Binding"):
//! - Mid-stream `BudgetGuard` with per-turn, per-session, and daily USD hard caps
//! - Child budget attenuation for subagents (prevents 9M-token runaway subagent forks)
//! - Zero-Fork Ephemeral Subagent Capsules (fresh session, never inherits parent `--resume`)
//! - Handover-Note Compaction at 60% context saturation (pairs with `clear_cli_session_id()`)
//! - Graceful Checkpoint-on-429 detection & `Retry-After` parsing
//! - 3-Tier Model Routing (`Cheap` / `Balanced` / `Frontier`)

use crate::store::MissionCheckpoint;
use serde::{Deserialize, Serialize};

/// Real token & cost telemetry for a single turn or stream chunk.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct TokenUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub cost_usd: f64,
}

impl TokenUsage {
    pub fn total_tokens(&self) -> u64 {
        self.input_tokens
            .saturating_add(self.output_tokens)
            .saturating_add(self.cache_read_tokens)
            .saturating_add(self.cache_write_tokens)
    }

    pub fn cache_hit_pct(&self) -> Option<u8> {
        let total_in = self.input_tokens.saturating_add(self.cache_read_tokens);
        if total_in == 0 {
            return None;
        }
        let pct = ((self.cache_read_tokens as f64 / total_in as f64) * 100.0).round() as u8;
        Some(pct.min(100))
    }

    pub fn add_assign(&mut self, other: &TokenUsage) {
        self.input_tokens = self.input_tokens.saturating_add(other.input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(other.output_tokens);
        self.cache_read_tokens = self
            .cache_read_tokens
            .saturating_add(other.cache_read_tokens);
        self.cache_write_tokens = self
            .cache_write_tokens
            .saturating_add(other.cache_write_tokens);
        self.cost_usd += other.cost_usd;
    }
}

/// Deterministic USD cost estimator per 1M tokens when upstream APIs omit an explicit `cost_usd`.
pub fn estimate_cost_usd(model: &str, usage: &TokenUsage) -> f64 {
    if usage.cost_usd > 0.0 {
        return usage.cost_usd;
    }
    let m = model.trim().to_ascii_lowercase();
    // (input $/1M, output $/1M, cache_read $/1M)
    let (in_rate, out_rate, cache_rate) = if m.contains("opus") {
        (15.0, 75.0, 1.5)
    } else if m.contains("sonnet") {
        (3.0, 15.0, 0.30)
    } else if m.contains("haiku") || m.contains("mini") || m.contains("flash") {
        (0.25, 1.25, 0.03)
    } else if m.contains("gpt-5") || m.contains("gpt-4.1") || m.contains("o3") || m.contains("o4") {
        (2.5, 10.0, 0.25)
    } else if m.contains("qwen")
        || m.contains("llama")
        || m.contains("deepseek")
        || m.contains("ollama")
    {
        (0.0, 0.0, 0.0)
    } else {
        (1.0, 4.0, 0.10)
    };
    let in_cost = (usage.input_tokens as f64 / 1_000_000.0) * in_rate;
    let out_cost = (usage.output_tokens as f64 / 1_000_000.0) * out_rate;
    let cache_cost = (usage.cache_read_tokens as f64 / 1_000_000.0) * cache_rate;
    in_cost + out_cost + cache_cost
}

#[derive(Debug, Clone, PartialEq)]
pub enum BudgetVerdict {
    Allow,
    Warning { pct_used: u8, message: String },
    Exceeded { reason: String },
}

/// Hard token & USD spending guardrail enforced mid-stream and attenuated for subagents.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetGuard {
    pub max_tokens_per_turn: u64,
    pub max_tokens_per_session: u64,
    pub max_usd_per_day: f64,
    pub auto_compact_pct: u8,
    pub session_tokens_used: u64,
    pub daily_usd_used: f64,
}

impl Default for BudgetGuard {
    fn default() -> Self {
        Self {
            max_tokens_per_turn: 250_000,
            max_tokens_per_session: 2_000_000,
            max_usd_per_day: 25.0,
            auto_compact_pct: 60,
            session_tokens_used: 0,
            daily_usd_used: 0.0,
        }
    }
}

impl BudgetGuard {
    /// Evaluate a turn's token/cost increment against hard caps.
    pub fn check_and_record(&mut self, turn_usage: &TokenUsage, model: &str) -> BudgetVerdict {
        let turn_tokens = turn_usage.total_tokens();
        let cost = estimate_cost_usd(model, turn_usage);
        self.session_tokens_used = self.session_tokens_used.saturating_add(turn_tokens);
        self.daily_usd_used += cost;

        if self.max_tokens_per_turn > 0 && turn_tokens > self.max_tokens_per_turn {
            return BudgetVerdict::Exceeded {
                reason: format!(
                    "Turn token cap exceeded ({turn_tokens} > {} tok)",
                    self.max_tokens_per_turn
                ),
            };
        }
        if self.max_tokens_per_session > 0 && self.session_tokens_used > self.max_tokens_per_session
        {
            return BudgetVerdict::Exceeded {
                reason: format!(
                    "Session token cap exceeded ({} > {} tok)",
                    self.session_tokens_used, self.max_tokens_per_session
                ),
            };
        }
        if self.max_usd_per_day > 0.0 && self.daily_usd_used > self.max_usd_per_day {
            return BudgetVerdict::Exceeded {
                reason: format!(
                    "Daily spend cap exceeded (${:.2} > ${:.2})",
                    self.daily_usd_used, self.max_usd_per_day
                ),
            };
        }
        if self.max_tokens_per_session > 0 {
            let pct = ((self.session_tokens_used as f64 / self.max_tokens_per_session as f64)
                * 100.0)
                .round() as u8;
            if pct >= 80 {
                return BudgetVerdict::Warning {
                    pct_used: pct.min(100),
                    message: format!(
                        "Session budget at {pct}% ({} / {} tok)",
                        self.session_tokens_used, self.max_tokens_per_session
                    ),
                };
            }
        }
        BudgetVerdict::Allow
    }

    /// Child budget attenuation: subagents receive at most `fraction` (clamped 0.05..=0.50)
    /// of remaining parent quota so a subagent swarm can never drain the 5-hour quota.
    pub fn attenuate_for_subagent(&self, fraction: f64) -> Self {
        let f = fraction.clamp(0.05, 0.50);
        let rem_session = self
            .max_tokens_per_session
            .saturating_sub(self.session_tokens_used);
        let rem_usd = (self.max_usd_per_day - self.daily_usd_used).max(0.0);
        Self {
            max_tokens_per_turn: ((self.max_tokens_per_turn as f64) * f).max(16_000.0) as u64,
            max_tokens_per_session: ((rem_session as f64) * f).max(32_000.0) as u64,
            max_usd_per_day: (rem_usd * f).max(0.25),
            auto_compact_pct: self.auto_compact_pct,
            session_tokens_used: 0,
            daily_usd_used: 0.0,
        }
    }
}

/// Zero-Fork Ephemeral Subagent Capsule: builds a clean, self-contained prompt that NEVER
/// inherits parent `--resume` transcripts (eliminates 74x Codex #71189 context-forking burn).
pub fn build_ephemeral_subagent_capsule(
    parent_handle: &str,
    task_objective: &str,
    allowed_files: &[&str],
    handover_facts: &[&str],
    max_turn_tokens: u64,
) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "EPHEMERAL SUBAGENT CAPSULE (delegated by {parent_handle} · fresh session · budget cap {max_turn_tokens} tok)\n"
    ));
    out.push_str("OBJECTIVE:\n");
    out.push_str(task_objective.trim());
    out.push('\n');
    if !allowed_files.is_empty() {
        out.push_str("\nSCOPED FILES:\n");
        for f in allowed_files.iter().take(12) {
            out.push_str(&format!("- {f}\n"));
        }
    }
    if !handover_facts.is_empty() {
        out.push_str("\nKEY FACTS:\n");
        for fact in handover_facts.iter().take(8) {
            out.push_str(&format!("- {}\n", fact.trim()));
        }
    }
    out.push_str("\nReturn a concise <=10 line receipt when finished.");
    out
}

/// Check whether a thread should trigger Handover-Note Compaction + `clear_cli_session_id()`
/// (defaults to 60% of context window so stale threads never hit 2.26x auto-compaction burn).
pub fn should_trigger_handover_compaction(
    used_context_tokens: u64,
    context_window_tokens: u64,
    threshold_pct: u8,
) -> bool {
    if context_window_tokens == 0 {
        return false;
    }
    let pct = ((used_context_tokens as f64 / context_window_tokens as f64) * 100.0) as u8;
    pct >= threshold_pct.clamp(40, 90)
}

/// Build a compact <=15-line deterministic handover note to seed a fresh CLI session after
/// `clear_cli_session_id()`.
pub fn build_handover_note(
    goal: &str,
    completed_items: &[String],
    changed_files: &[String],
    next_step: &str,
) -> String {
    let mut lines = vec![format!("HANDOVER BRIEF — Goal: {}", goal.trim())];
    if !completed_items.is_empty() {
        lines.push("Completed:".into());
        for item in completed_items.iter().take(5) {
            lines.push(format!("  - {}", item.trim()));
        }
    }
    if !changed_files.is_empty() {
        lines.push(format!(
            "Files touched: {}",
            changed_files
                .iter()
                .take(6)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if !next_step.trim().is_empty() {
        lines.push(format!("Next step: {}", next_step.trim()));
    }
    lines.truncate(15);
    lines.join("\n")
}

/// Detect HTTP 429 / rate-limit / quota-exhausted errors so Quel checkpoints in-flight work
/// instead of silently halting parallel agents.
pub fn is_rate_limit_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    lower.contains("429")
        || lower.contains("rate limit")
        || lower.contains("rate_limit")
        || lower.contains("too many requests")
        || lower.contains("quota exceeded")
        || lower.contains("5-hour limit")
        || lower.contains("overloaded_error")
}

/// Parse a `Retry-After` seconds hint from an error message or header value (defaults to 60s).
pub fn parse_retry_after_secs(text: &str) -> u64 {
    let lower = text.to_ascii_lowercase();
    for needle in ["retry-after:", "retry after ", "try again in ", "wait "] {
        if let Some(pos) = lower.find(needle) {
            let rest = &lower[pos + needle.len()..];
            let digits: String = rest
                .trim_start()
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if let Ok(secs) = digits.parse::<u64>()
                && secs > 0
            {
                return secs.clamp(5, 3600);
            }
        }
    }
    60
}

/// Build a persisted `MissionCheckpoint` when a 429 rate-limit hits mid-turn.
pub fn build_rate_limit_checkpoint(
    thread_id: &str,
    bot_handle: &str,
    err_text: &str,
    partial_reply: &str,
    now_unix: i64,
) -> MissionCheckpoint {
    let retry_secs = parse_retry_after_secs(err_text);
    let snippet: String = partial_reply.chars().take(400).collect();
    MissionCheckpoint {
        id: format!("cp-{}-{}", now_unix, uuid::Uuid::new_v4().simple()),
        thread_id: thread_id.to_string(),
        bot_handle: bot_handle.to_string(),
        reason: "paused_429".into(),
        handover_note: format!("Rate-limited ({err_text}). Partial progress preserved:\n{snippet}"),
        resume_after_unix: now_unix + retry_secs as i64,
        status: "paused_429".into(),
        created_at: now_unix,
    }
}

/// 3-Tier Cost-Aware Model Routing (`Cheap` / `Balanced` / `Frontier`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelCostTier {
    Cheap,
    Balanced,
    Frontier,
}

impl ModelCostTier {
    pub fn classify_prompt(prompt: &str) -> Self {
        let lower = prompt.trim().to_ascii_lowercase();
        let word_count = lower.split_whitespace().count();
        if [
            "architect",
            "security audit",
            "threat model",
            "redesign",
            "deep review",
            "race condition",
            "deadlock",
            "proof",
            "migration plan",
        ]
        .iter()
        .any(|kw| lower.contains(kw))
        {
            return Self::Frontier;
        }
        if word_count <= 25
            && [
                "rename",
                "format",
                "lint",
                "typo",
                "list ",
                "status",
                "summarize",
                "explain ",
                "what does",
                "run test",
            ]
            .iter()
            .any(|kw| lower.contains(kw))
        {
            return Self::Cheap;
        }
        Self::Balanced
    }

    pub fn recommended_model(self, provider: &str) -> &'static str {
        match (provider.trim().to_ascii_lowercase().as_str(), self) {
            ("anthropic" | "claude", Self::Cheap) => "claude-haiku-4-5",
            ("anthropic" | "claude", Self::Balanced) => "claude-sonnet-4-6",
            ("anthropic" | "claude", Self::Frontier) => "claude-opus-4-6",
            ("openai" | "codex", Self::Cheap) => "gpt-4.1-mini",
            ("openai" | "codex", Self::Balanced) => "gpt-4.1",
            ("openai" | "codex", Self::Frontier) => "o3",
            ("gemini", Self::Cheap) => "gemini-2.5-flash",
            ("gemini", Self::Balanced) => "gemini-2.5-pro",
            ("gemini", Self::Frontier) => "gemini-2.5-pro",
            (_, Self::Cheap) => "qwen2.5-coder",
            (_, Self::Balanced) => "openrouter/auto",
            (_, Self::Frontier) => "openrouter/auto",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_guard_enforces_caps_and_attenuates_for_subagents() {
        let mut parent = BudgetGuard {
            max_tokens_per_turn: 100_000,
            max_tokens_per_session: 200_000,
            max_usd_per_day: 10.0,
            auto_compact_pct: 60,
            session_tokens_used: 0,
            daily_usd_used: 0.0,
        };
        let u1 = TokenUsage {
            input_tokens: 40_000,
            output_tokens: 10_000,
            cache_read_tokens: 120_000,
            cache_write_tokens: 0,
            cost_usd: 0.5,
        };
        assert!(matches!(
            parent.check_and_record(&u1, "claude-sonnet-4-6"),
            BudgetVerdict::Exceeded { .. }
        ));

        let child = parent.attenuate_for_subagent(0.25);
        assert!(child.max_tokens_per_turn < parent.max_tokens_per_turn);
        assert!(child.max_usd_per_day < parent.max_usd_per_day);
    }

    #[test]
    fn rate_limit_detection_and_handover_compaction_work() {
        assert!(is_rate_limit_error(
            "HTTP 429 Too Many Requests: Retry-After: 45"
        ));
        assert_eq!(parse_retry_after_secs("HTTP 429 Retry-After: 45"), 45);
        assert!(should_trigger_handover_compaction(125_000, 200_000, 60));
        assert!(!should_trigger_handover_compaction(80_000, 200_000, 60));
        assert_eq!(
            ModelCostTier::classify_prompt("security audit of Warden sandbox"),
            ModelCostTier::Frontier
        );
        assert_eq!(
            ModelCostTier::classify_prompt("fix typo in README"),
            ModelCostTier::Cheap
        );
    }
}
