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

/// Structured image generation directive emitted by a Creative Director bot inside
/// `<quel_image_gen>...</quel_image_gen>` tags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuelImageGenRequest {
    #[serde(default)]
    pub image_type: String,
    #[serde(default)]
    pub aspect_ratio: String,
    #[serde(default)]
    pub rationale: String,
    pub prompt: String,
}

/// Result of parsing a bot's reply for `<quel_image_gen>...</quel_image_gen>` directives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedImageGen {
    pub cleaned_text: String,
    pub requests: Vec<QuelImageGenRequest>,
}

/// Parse and strip all `<quel_image_gen>...</quel_image_gen>` blocks from a bot reply.
///
/// Tolerates optional markdown code fences inside the XML tag and cleans up excess blank lines
/// left behind after stripping.
pub fn extract_quel_image_gen_blocks(reply: &str) -> ExtractedImageGen {
    const OPEN: &str = "<quel_image_gen>";
    const CLOSE: &str = "</quel_image_gen>";

    let mut cleaned = String::with_capacity(reply.len());
    let mut requests = Vec::new();
    let mut cursor = 0usize;

    while let Some(rel_start) = reply[cursor..].find(OPEN) {
        let start = cursor + rel_start;
        let payload_start = start + OPEN.len();
        let Some(rel_end) = reply[payload_start..].find(CLOSE) else {
            // Unclosed tag: keep remainder verbatim
            break;
        };
        let payload_end = payload_start + rel_end;
        let after_close = payload_end + CLOSE.len();

        cleaned.push_str(&reply[cursor..start]);

        let raw_payload = reply[payload_start..payload_end].trim();
        let json_payload = strip_markdown_fence(raw_payload);
        if let Ok(mut req) = serde_json::from_str::<QuelImageGenRequest>(json_payload) {
            req.prompt = req.prompt.trim().to_string();
            req.image_type = req.image_type.trim().to_string();
            req.aspect_ratio = req.aspect_ratio.trim().to_string();
            req.rationale = req.rationale.trim().to_string();
            if !req.prompt.is_empty() {
                requests.push(req);
            }
        }

        cursor = after_close;
    }

    cleaned.push_str(&reply[cursor..]);

    // Collapse runs of 3+ newlines created by stripping blocks
    let mut normalized = String::with_capacity(cleaned.len());
    let mut consecutive_newlines = 0usize;
    for ch in cleaned.chars() {
        if ch == '\n' {
            consecutive_newlines += 1;
            if consecutive_newlines <= 2 {
                normalized.push(ch);
            }
        } else {
            consecutive_newlines = 0;
            normalized.push(ch);
        }
    }

    ExtractedImageGen {
        cleaned_text: normalized.trim().to_string(),
        requests,
    }
}

fn strip_markdown_fence(input: &str) -> &str {
    let trimmed = input.trim();
    if let Some(rest) = trimmed.strip_prefix("```") {
        let body = match rest.find('\n') {
            Some(nl) => &rest[nl + 1..],
            None => return trimmed,
        };
        if let Some(stripped) = body.trim_end().strip_suffix("```") {
            return stripped.trim();
        }
    }
    trimmed
}

/// Build the Creative Director system prompt rule injected whenever `bot.powers.imagegen == true`.
pub fn build_creative_director_system_rule(bot: &Bot) -> Option<String> {
    if !bot.powers.imagegen {
        return None;
    }

    let step_2 = if bot.powers.web_trend_radar {
        "Step 2: Using `web_trend_radar`, research current high-converting visual styles and compositions for the requested format (YouTube thumbnail, X card, IG ad, hero graphic) before locking art direction."
    } else {
        "Step 2: (`web_trend_radar` is disabled — rely on your bot instructions, `studio-bible.json`, and repo context for visual style and composition.)"
    };

    Some(format!(
        "=== CREATIVE DIRECTOR IMAGE GENERATION RULE ===\n\
         Whenever the user asks to create, design, or generate an image, follow these steps strictly:\n\
         Step 1: Read your bot instructions, `studio-bible.json` (if present), and relevant repo context.\n\
         {step_2}\n\
         Step 3: Decide the exact image type, aspect ratio, composition, palette, and lighting, then emit a structured JSON block wrapped in `<quel_image_gen>` tags:\n\
         <quel_image_gen>\n\
         {{\n\
           \"image_type\": \"x_launch_card\",\n\
           \"aspect_ratio\": \"16:9\",\n\
           \"rationale\": \"Short 1-line explanation of visual direction\",\n\
           \"prompt\": \"Full engineered prompt tailored for FLUX/Nano Banana/Higgsfield...\"\n\
         }}\n\
         </quel_image_gen>\n\
         Quel will automatically execute your engineered `prompt` through the active image provider on turn completion and attach the resulting PNG to this thread."
    ))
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

    let mut out = format!(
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
    );

    if let Some(director_rule) = build_creative_director_system_rule(bot) {
        out.push_str("\n\n");
        out.push_str(&director_rule);
    }

    out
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

    #[test]
    fn creative_director_rule_injected_only_when_imagegen_enabled() {
        use crate::models::{BotPowers, BotRole, PoolState};

        let mut bot = Bot {
            name: "Growth".into(),
            handle: "@growth".into(),
            role: BotRole::GrowthBot,
            pool: PoolState::Hot,
            runtime: "claude".into(),
            provider: "claude".into(),
            model: "claude-sonnet-4-6".into(),
            effort: "high".into(),
            worktree: "/tmp/repo".into(),
            rss_mib: 0.0,
            status_text: "Ready".into(),
            instructions: "Own launch visuals".into(),
            powers: BotPowers {
                imagegen: true,
                web_trend_radar: true,
                ..BotPowers::default()
            },
        };

        let boundary = build_role_boundary_prompt(&bot);
        assert!(boundary.contains("CREATIVE DIRECTOR IMAGE GENERATION RULE"));
        assert!(boundary.contains("studio-bible.json"));
        assert!(boundary.contains("web_trend_radar"));
        assert!(boundary.contains("<quel_image_gen>"));

        bot.powers.imagegen = false;
        assert!(build_creative_director_system_rule(&bot).is_none());
        let boundary_no_img = build_role_boundary_prompt(&bot);
        assert!(!boundary_no_img.contains("<quel_image_gen>"));
    }

    #[test]
    fn extracts_and_strips_quel_image_gen_blocks() {
        let reply = "Here is the launch visual plan based on studio-bible.json.\n\n\
<quel_image_gen>\n\
{\n\
  \"image_type\": \"x_launch_card\",\n\
  \"aspect_ratio\": \"16:9\",\n\
  \"rationale\": \"High-contrast dark graphite card with warm amber typography\",\n\
  \"prompt\": \"Editorial Swiss tech launch card, dark matte graphite background, warm amber rim lighting, crisp geometric grid, ultra-clean 8k studio render\"\n\
}\n\
</quel_image_gen>\n\n\
Let me know if you want a 9:16 Reels variant too.\n\n\
<quel_image_gen>\n\
```json\n\
{\n\
  \"image_type\": \"ig_story_ad\",\n\
  \"aspect_ratio\": \"9:16\",\n\
  \"rationale\": \"Vertical mobile-first framing with safe top/bottom zones\",\n\
  \"prompt\": \"Vertical dark graphite hero poster with centered glowing amber terminal badge, clean negative space top and bottom\"\n\
}\n\
```\n\
</quel_image_gen>";

        let extracted = extract_quel_image_gen_blocks(reply);
        assert_eq!(extracted.requests.len(), 2);

        assert_eq!(extracted.requests[0].image_type, "x_launch_card");
        assert_eq!(extracted.requests[0].aspect_ratio, "16:9");
        assert_eq!(
            extracted.requests[0].rationale,
            "High-contrast dark graphite card with warm amber typography"
        );
        assert!(extracted.requests[0].prompt.contains("Editorial Swiss tech launch card"));

        assert_eq!(extracted.requests[1].image_type, "ig_story_ad");
        assert_eq!(extracted.requests[1].aspect_ratio, "9:16");
        assert!(extracted.requests[1].prompt.contains("Vertical dark graphite hero poster"));

        // Raw XML tags and JSON payloads must be stripped from displayed prose
        assert!(!extracted.cleaned_text.contains("<quel_image_gen>"));
        assert!(!extracted.cleaned_text.contains("</quel_image_gen>"));
        assert!(!extracted.cleaned_text.contains("Editorial Swiss tech launch card"));
        assert!(extracted.cleaned_text.contains("Here is the launch visual plan"));
        assert!(extracted.cleaned_text.contains("Let me know if you want a 9:16 Reels variant too."));
    }
}
