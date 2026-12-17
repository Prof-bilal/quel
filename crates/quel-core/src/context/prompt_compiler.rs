use crate::models::Bot;
use crate::runtime::{STANDARD_TOOL_MANIFEST, filter_tool_manifest_for_bot};
use crate::security::WardenPolicySpec;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CacheProvider {
    Anthropic,
    OpenAi,
    Gemini,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolObservation {
    pub tool_name: String,
    pub exit_ok: bool,
    pub summary_line: String,
    pub full_output: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptBlock {
    pub label: String,
    pub text: String,
    pub cache_breakpoint: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompiledPrompt {
    pub blocks: Vec<PromptBlock>,
    pub cache_breakpoints_used: usize,
}

/// Compiles prompts in strict universal Prompt-Cache Prefix Order:
/// `[1. Sorted Compact Tool Defs] -> [2. Static System + Sorted Taste Constitution + Repo Skeleton]`
/// `-> [3. Stable Turn History with Observation Masking (W=4)] -> [4. Volatile Tail (deltas + user query)]`
///
/// Enforces Anthropic's hard cap of <= 4 cache breakpoints and minimum token thresholds.
#[allow(clippy::too_many_arguments)]
pub fn compile_cache_safe_prompt(
    provider: CacheProvider,
    mut tool_defs: Vec<String>,
    system_prompt: &str,
    mut taste_rules: Vec<String>,
    repo_skeleton: &str,
    observations: &[ToolObservation],
    volatile_delta: &str,
    user_query: &str,
) -> CompiledPrompt {
    // Deterministic sorting prevents accidental cache invalidation across turns
    tool_defs.sort();
    taste_rules.sort();

    let min_cache_chars = match provider {
        CacheProvider::Anthropic => 4_096, // ~1,024 tokens
        CacheProvider::OpenAi => 4_096,    // ~1,024 tokens automatic
        CacheProvider::Gemini => 8_192,    // ~2,048 tokens implicit
    };

    let mut blocks = Vec::new();
    let mut breakpoints = 0usize;

    // 1. Compact sorted tool definitions
    let tools_text = tool_defs.join("\n");
    let mark_tools = provider == CacheProvider::Anthropic && tools_text.len() >= min_cache_chars;
    if mark_tools {
        breakpoints += 1;
    }
    blocks.push(PromptBlock {
        label: "tools".into(),
        text: tools_text,
        cache_breakpoint: mark_tools,
    });

    // 2. Static system prompt + Taste Constitution + Repo Skeleton
    let static_sys = format!(
        "{system_prompt}\n\n[TASTE_CONSTITUTION]\n{}\n\n[REPO_SKELETON]\n{repo_skeleton}",
        taste_rules.join("\n")
    );
    let mark_sys = provider == CacheProvider::Anthropic
        && breakpoints < 4
        && static_sys.len() >= min_cache_chars;
    if mark_sys {
        breakpoints += 1;
    }
    blocks.push(PromptBlock {
        label: "system_static".into(),
        text: static_sys,
        cache_breakpoint: mark_sys,
    });

    // 3. Observation Masking (W = 4): keep last 4 tool outputs verbatim, collapse older to 1-line receipts
    let total_obs = observations.len();
    let keep_from = total_obs.saturating_sub(4);
    let mut history = String::new();
    for (idx, obs) in observations.iter().enumerate() {
        if idx < keep_from {
            let status = if obs.exit_ok { "ok" } else { "err" };
            history.push_str(&format!(
                "[{status}: {} -> {}]\n",
                obs.tool_name, obs.summary_line
            ));
        } else {
            history.push_str(&format!("--- {} ---\n{}\n", obs.tool_name, obs.full_output));
        }
    }
    let mark_hist =
        provider == CacheProvider::Anthropic && breakpoints < 4 && history.len() >= min_cache_chars;
    if mark_hist {
        breakpoints += 1;
    }
    blocks.push(PromptBlock {
        label: "history_masked".into(),
        text: history,
        cache_breakpoint: mark_hist,
    });

    // 4. Volatile tail (never cached; changes every turn)
    let tail = if volatile_delta.trim().is_empty() {
        user_query.to_string()
    } else {
        format!("[REVISION_DELTA]\n{volatile_delta}\n\n[USER]\n{user_query}")
    };
    blocks.push(PromptBlock {
        label: "volatile_tail".into(),
        text: tail,
        cache_breakpoint: false,
    });

    CompiledPrompt {
        blocks,
        cache_breakpoints_used: breakpoints,
    }
}

/// Compile an explicit role boundary reminder matching the enforced `WardenPolicySpec::for_bot`
/// and filtered tool manifest, so the model's system prompt mirrors its hard sandbox limits.
pub fn build_role_boundary_prompt(bot: &Bot) -> String {
    let policy = WardenPolicySpec::for_bot(Vec::new(), bot);
    let allowed_tools: Vec<&str> = filter_tool_manifest_for_bot(bot)
        .into_iter()
        .map(|t| t.name)
        .collect();
    let denied_tools: Vec<&str> = STANDARD_TOOL_MANIFEST
        .iter()
        .map(|t| t.name)
        .filter(|name| !allowed_tools.contains(name))
        .collect();
    let write_paths: Vec<String> = if policy.write_paths.is_empty() {
        vec!["(none — strictly read-only)".into()]
    } else {
        policy
            .write_paths
            .iter()
            .map(|p| p.display().to_string())
            .collect()
    };

    format!(
        "=== ENFORCED ROLE & WARDEN BOUNDARY ===\n\
         Bot: {} ({}) · Role: {}\n\
         Read-Only Context Root: {}\n\
         Allowed Write Paths: {}\n\
         Shell Execution (run_shell): {}\n\
         Allowed Tools: {}\n\
         Denied Tools (strictly blocked): {}\n\
         Never attempt to edit files outside Allowed Write Paths or invoke Denied Tools.",
        bot.name,
        bot.handle,
        bot.role.label(),
        bot.worktree,
        write_paths.join(", "),
        if policy.run_shell {
            "ENABLED"
        } else {
            "DISABLED"
        },
        if allowed_tools.is_empty() {
            "(none)".into()
        } else {
            allowed_tools.join(", ")
        },
        if denied_tools.is_empty() {
            "(none)".into()
        } else {
            denied_tools.join(", ")
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_prefix_order_observation_masking_and_anthropic_cap() {
        let obs: Vec<ToolObservation> = (0..6)
            .map(|i| ToolObservation {
                tool_name: format!("cmd_{i}"),
                exit_ok: true,
                summary_line: format!("passed_{i}"),
                full_output: format!("FULL_OUTPUT_{i}"),
            })
            .collect();

        let big_sys = "S".repeat(5_000);
        let compiled = compile_cache_safe_prompt(
            CacheProvider::Anthropic,
            vec!["z_tool".into(), "a_tool".into()],
            &big_sys,
            vec!["rule_b".into(), "rule_a".into()],
            "pub struct App",
            &obs,
            "+ added line",
            "fix bug",
        );

        assert!(compiled.cache_breakpoints_used <= 4);
        assert!(compiled.blocks[0].text.starts_with("a_tool"));
        // Older observations (0, 1) masked to 1-line receipts; last 4 (2..=5) kept verbatim
        assert!(!compiled.blocks[2].text.contains("FULL_OUTPUT_0"));
        assert!(compiled.blocks[2].text.contains("[ok: cmd_0 -> passed_0]"));
        assert!(compiled.blocks[2].text.contains("FULL_OUTPUT_5"));
        assert!(!compiled.blocks[3].cache_breakpoint);
    }
}
