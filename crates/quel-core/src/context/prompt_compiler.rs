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

/// Inputs for the Phase 2A thread prelude injected ahead of turn history.
#[derive(Debug, Clone, Default)]
pub struct ThreadPreludeInput {
    pub thread_id: String,
    pub title: String,
    pub owner_bot_id: String,
    pub parent_thread_id: String,
    pub mission_task_id: String,
    pub thread_kind: String,
    pub compacted_summary: String,
    pub pins: Vec<(String, String)>,
    pub parent_summary: String,
    pub parent_pins: Vec<(String, String)>,
}

/// Deterministic extractive summary: first, evenly spaced, and last lines.
/// Same input always yields the same output. No model call.
pub fn summarize_messages_deterministic(messages: &[(String, String)], max_lines: usize) -> String {
    if messages.is_empty() || max_lines == 0 {
        return String::new();
    }
    let mut idxs: Vec<usize> = Vec::new();
    idxs.push(0);
    if messages.len() > 1 {
        idxs.push(messages.len() - 1);
    }
    if messages.len() > 2 && max_lines > 2 {
        let inner = max_lines
            .saturating_sub(2)
            .min(messages.len().saturating_sub(2));
        for i in 1..=inner {
            let idx = i * (messages.len() - 1) / (inner + 1);
            if idx > 0 && idx < messages.len() - 1 && !idxs.contains(&idx) {
                idxs.push(idx);
            }
        }
    }
    idxs.sort_unstable();
    idxs.dedup();
    if idxs.len() > max_lines {
        idxs.truncate(max_lines);
    }
    let mut out = String::new();
    for idx in idxs {
        let (role, body) = &messages[idx];
        let collapsed: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
        let snippet: String = collapsed.chars().take(140).collect();
        if snippet.is_empty() {
            continue;
        }
        out.push_str(&format!("- {role}: {snippet}\n"));
    }
    out
}

/// Stable prelude block: identity, mission, compacted summary, pins, optional parent context.
pub fn compile_thread_prelude(input: &ThreadPreludeInput) -> String {
    let mut out = String::from("[THREAD_PRELUDE]\n");
    out.push_str(&format!("thread: {}\n", input.thread_id));
    if !input.title.is_empty() {
        out.push_str(&format!("title: {}\n", input.title));
    }
    if !input.owner_bot_id.is_empty() {
        out.push_str(&format!("owner: {}\n", input.owner_bot_id));
    }
    if !input.thread_kind.is_empty() {
        out.push_str(&format!("kind: {}\n", input.thread_kind));
    }
    if !input.parent_thread_id.is_empty() {
        out.push_str(&format!("parent: {}\n", input.parent_thread_id));
    }
    if !input.mission_task_id.is_empty() {
        out.push_str(&format!("mission_task_id: {}\n", input.mission_task_id));
    }
    if !input.compacted_summary.trim().is_empty() {
        out.push_str("[COMPACTED_SUMMARY]\n");
        out.push_str(input.compacted_summary.trim());
        out.push('\n');
    }
    if !input.pins.is_empty() {
        out.push_str("[PINNED]\n");
        for (role, body) in &input.pins {
            out.push_str(&format!("{role}: {body}\n"));
        }
    }
    if !input.parent_summary.trim().is_empty() || !input.parent_pins.is_empty() {
        out.push_str("[PARENT_CONTEXT]\n");
        if !input.parent_summary.trim().is_empty() {
            out.push_str(input.parent_summary.trim());
            out.push('\n');
        }
        for (role, body) in &input.parent_pins {
            out.push_str(&format!("{role}: {body}\n"));
        }
    }
    out
}

/// Compiles prompts in strict universal Prompt-Cache Prefix Order:
/// `[1. Sorted Compact Tool Defs] -> [2. Static System + Sorted Taste Constitution + Repo Skeleton]`
/// `-> [3. Stable Turn History with Observation Masking (W=4)] -> [4. Volatile Tail (deltas + user query)]`
///
/// Enforces Anthropic's hard cap of <= 4 cache breakpoints and minimum token thresholds.
/// Compile a cache-safe prompt with two explicit Ability slots:
/// - **Slot 1 (Immutable Cached Prefix):** Base system prompt + `always_loaded` abilities + `.quel/context-pack.md`.
/// - **Slot 2 (Dynamic Turn Suffix, after cache breakpoint):** `turn_loaded` abilities (max 2).
///
/// Guarantees Slot 1 remains byte-for-byte identical across turns when `turn_loaded` abilities change.
#[allow(clippy::too_many_arguments)]
pub fn compile_cache_safe_prompt_with_abilities(
    provider: CacheProvider,
    tool_defs: Vec<String>,
    system_prompt: &str,
    cached_prefix_abilities: &str,
    turn_suffix_abilities: &str,
    taste_rules: Vec<String>,
    repo_skeleton: &str,
    observations: &[ToolObservation],
    volatile_delta: &str,
    user_query: &str,
) -> CompiledPrompt {
    let static_sys = if cached_prefix_abilities.trim().is_empty() {
        system_prompt.to_string()
    } else {
        format!(
            "{system_prompt}\n\n[ABILITIES_ALWAYS]\n{}",
            cached_prefix_abilities.trim()
        )
    };
    let dynamic_delta = match (
        volatile_delta.trim().is_empty(),
        turn_suffix_abilities.trim().is_empty(),
    ) {
        (true, true) => String::new(),
        (false, true) => volatile_delta.to_string(),
        (true, false) => format!("[ABILITIES_TURN]\n{}", turn_suffix_abilities.trim()),
        (false, false) => format!(
            "[ABILITIES_TURN]\n{}\n\n{}",
            turn_suffix_abilities.trim(),
            volatile_delta.trim()
        ),
    };
    compile_cache_safe_prompt(
        provider,
        tool_defs,
        &static_sys,
        taste_rules,
        repo_skeleton,
        observations,
        &dynamic_delta,
        user_query,
    )
}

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
         Step 3: Decide the exact image type, aspect ratio, composition, palette, and lighting, then emit ONE structured JSON block wrapped in `<quel_image_gen>` tags (at most two blocks only when the user asks for two visuals; never repeat the same block):\n\
         <quel_image_gen>\n\
         {{\n\
           \"image_type\": \"benchmark_chart\",\n\
           \"aspect_ratio\": \"16:9\",\n\
           \"rationale\": \"Short 1-line explanation of visual direction\",\n\
           \"prompt\": \"Full engineered prompt tailored for FLUX/Nano Banana/Higgsfield...\"\n\
         }}\n\
         </quel_image_gen>\n\
         Prefer these image types when they fit the request: `benchmark_chart`, `x_post_card`, `linkedin_post_card`, `github_social_preview`.\n\
         For benchmark charts, post cards, and GitHub social previews, put the exact headline, labels, values, and platform (X/LinkedIn/GitHub) in `prompt`; Quel routes these text-heavy prompts to the local vector template engine, which checks text fit/overlap and prompt coverage and retries once in compact mode. Never invent numbers, labels, or claims that the user did not provide.\n\
         For GitHub social previews, include the `owner/repo`, one short tagline, and only factual chips (for example language/license only when known).\n\
         Quel will automatically execute your engineered `prompt` through the active image provider on turn completion and attach the resulting PNG to this thread."
    ))
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct CreateBotActionSpec {
    pub name: String,
    pub handle: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub instructions: String,
    #[serde(default)]
    pub avatar: String,
    #[serde(default)]
    pub powers: Option<CreateBotPowersSpec>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct CreateBotPowersSpec {
    #[serde(default = "default_true")]
    pub read_repo: bool,
    #[serde(default)]
    pub edit_worktree: bool,
    #[serde(default)]
    pub run_shell: bool,
    #[serde(default = "default_true")]
    pub shared_mcp: bool,
    #[serde(default)]
    pub web_trend_radar: bool,
    #[serde(default)]
    pub imagegen: bool,
    #[serde(default)]
    pub videogen: bool,
    #[serde(default)]
    pub videocreator: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedCreateBots {
    pub specs: Vec<CreateBotActionSpec>,
    pub cleaned_text: String,
}

/// Find the byte index right after the matching `}` of a JSON object starting at `start_brace`.
fn find_matching_json_brace(s: &str, start_brace: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (rel_idx, ch) in s[start_brace..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_string {
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(start_brace + rel_idx + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// Extract and strip `[[QUEL_CREATE_BOT: {...}]]` structured bot-creation actions from a reply.
pub fn extract_quel_create_bot_actions(reply: &str) -> ExtractedCreateBots {
    const PREFIX: &str = "[[QUEL_CREATE_BOT:";
    let mut specs = Vec::new();
    let mut cleaned = String::with_capacity(reply.len());
    let mut cursor = 0;

    while let Some(rel_start) = reply[cursor..].find(PREFIX) {
        let abs_start = cursor + rel_start;
        cleaned.push_str(&reply[cursor..abs_start]);
        let after_prefix = abs_start + PREFIX.len();
        let trimmed_offset = reply[after_prefix..].len() - reply[after_prefix..].trim_start().len();
        let json_start = after_prefix + trimmed_offset;

        if reply[json_start..].starts_with('{')
            && let Some(json_end) = find_matching_json_brace(reply, json_start)
        {
            let after_json = &reply[json_end..];
            let ws_len = after_json.len() - after_json.trim_start().len();
            if after_json[ws_len..].starts_with("]]") {
                let block_end = json_end + ws_len + 2;
                if let Ok(spec) =
                    serde_json::from_str::<CreateBotActionSpec>(&reply[json_start..json_end])
                {
                    specs.push(spec);
                    cursor = block_end;
                    continue;
                }
            }
        }

        cleaned.push_str(PREFIX);
        cursor = after_prefix;
    }
    cleaned.push_str(&reply[cursor..]);
    let collapsed = cleaned.trim().to_string();
    ExtractedCreateBots {
        specs,
        cleaned_text: collapsed,
    }
}

fn parse_bot_role_loose(raw: &str) -> crate::models::BotRole {
    let low = raw.trim().to_lowercase();
    if low.contains("review") || low.contains("sec") || low.contains("audit") {
        crate::models::BotRole::Reviewer
    } else if low.contains("research") || low.contains("rea") || low.contains("doc") {
        crate::models::BotRole::ResearchRea
    } else if low.contains("growth") || low.contains("market") || low.contains("studio") {
        crate::models::BotRole::GrowthBot
    } else if low.contains("ops")
        || low.contains("vps")
        || low.contains("devops")
        || low.contains("sre")
    {
        crate::models::BotRole::OpsEngineer
    } else if low.contains("build") || low.contains("cod") || low.contains("dev") {
        crate::models::BotRole::CodingBuilder
    } else {
        crate::models::BotRole::Custom
    }
}

fn normalize_and_dedup_handle(
    raw_handle: &str,
    fallback_name: &str,
    existing_bots: &[Bot],
) -> String {
    let base_src = if raw_handle.trim().trim_start_matches('@').is_empty() {
        fallback_name
    } else {
        raw_handle
    };
    let slug: String = base_src
        .trim()
        .trim_start_matches('@')
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let base_slug = slug.trim_matches('-');
    let base = if base_slug.is_empty() {
        "@bot".to_string()
    } else {
        format!("@{base_slug}")
    };

    let mut candidate = base.clone();
    let mut suffix = 2usize;
    while existing_bots
        .iter()
        .any(|b| b.handle.eq_ignore_ascii_case(&candidate))
    {
        candidate = format!("{base}-{suffix}");
        suffix += 1;
    }
    candidate
}

/// Validate a `CreateBotActionSpec` into a concrete `Bot` and least-privilege `WardenPolicySpec`.
pub fn build_validated_bot_from_spec(
    spec: &CreateBotActionSpec,
    existing_bots: &[Bot],
    default_worktree: &str,
    default_provider: &str,
    default_model: &str,
) -> (Bot, WardenPolicySpec) {
    build_attenuated_bot_from_spec(
        spec,
        None,
        existing_bots,
        default_worktree,
        default_provider,
        default_model,
    )
}

/// Validate a `CreateBotActionSpec` with strict privilege attenuation against `creator`:
/// a bot can NEVER grant `edit_worktree` or `run_shell` powers it does not itself hold.
pub fn build_attenuated_bot_from_spec(
    spec: &CreateBotActionSpec,
    creator: Option<&Bot>,
    existing_bots: &[Bot],
    default_worktree: &str,
    default_provider: &str,
    default_model: &str,
) -> (Bot, WardenPolicySpec) {
    let role = parse_bot_role_loose(&spec.role);
    let handle = normalize_and_dedup_handle(&spec.handle, &spec.name, existing_bots);
    let name = if spec.name.trim().is_empty() {
        handle.trim_start_matches('@').to_string()
    } else {
        spec.name.trim().to_string()
    };

    let mut powers = role.default_powers();
    if let Some(p) = &spec.powers {
        powers.read_repo = p.read_repo;
        powers.shared_mcp = p.shared_mcp;
        powers.web_trend_radar = p.web_trend_radar;
        powers.imagegen = p.imagegen;
        powers.videogen = p.videogen;
        powers.videocreator = p.videocreator;
        if matches!(
            role,
            crate::models::BotRole::CodingBuilder | crate::models::BotRole::Custom
        ) {
            powers.edit_worktree = p.edit_worktree;
            powers.run_shell = p.run_shell;
        } else {
            powers.edit_worktree = false;
            powers.run_shell = false;
        }
    }
    // Enforce privilege attenuation: a creator cannot grant edit/shell powers it does not hold.
    if let Some(parent) = creator {
        if !parent.powers.edit_worktree {
            powers.edit_worktree = false;
        }
        if !parent.powers.run_shell {
            powers.run_shell = false;
        }
    }

    let provider = spec
        .provider
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_provider)
        .to_string();
    let model = spec
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| crate::runtime::default_model_for_provider(&provider).to_string());
    let model = if model.trim().is_empty() {
        default_model.to_string()
    } else {
        model
    };

    let instructions = if spec.instructions.trim().is_empty() {
        role.default_rules().to_string()
    } else {
        spec.instructions.trim().to_string()
    };
    let avatar = if spec.avatar.trim().is_empty() {
        role.default_avatar_for_bot(&handle).to_string()
    } else {
        spec.avatar.trim().to_string()
    };

    let bot = Bot {
        name,
        handle,
        role,
        pool: crate::models::PoolState::Cold,
        runtime: provider.clone(),
        provider,
        model,
        effort: "high".into(),
        worktree: default_worktree.to_string(),
        rss_mib: 0.0,
        status_text: "Ready".into(),
        instructions,
        powers,
        avatar,
    };
    let policy = WardenPolicySpec::for_bot(Vec::new(), &bot);
    (bot, policy)
}

/// Compile an explicit role boundary reminder matching the enforced `WardenPolicySpec::for_bot`
/// and filtered tool manifest, so the model's system prompt mirrors its hard sandbox limits.
pub fn build_role_boundary_prompt(bot: &Bot) -> String {
    build_role_boundary_prompt_inner(bot, true, true)
}

/// Intent-gated variant used on normal chat turns so coding turns do not pay ~1.5K extra prefill
/// tokens for Creative Director / Bot Creation protocols unless the bot role or prompt asks for them.
pub fn build_role_boundary_prompt_for_turn(bot: &Bot, user_prompt: &str) -> String {
    let lower = user_prompt.to_ascii_lowercase();
    let wants_media = matches!(bot.role, crate::models::BotRole::GrowthBot)
        || [
            "image",
            "hero",
            "banner",
            "logo",
            "poster",
            "illustration",
            "mockup",
            "video",
            "reel",
            "thumbnail",
            "diagram",
            "photo",
            "graphic",
            "/image",
            "/vid",
            "/reel",
            "draw",
            "render",
            "visual",
        ]
        .iter()
        .any(|kw| lower.contains(kw));
    let wants_bot_creation = [
        "create a bot",
        "create bot",
        "create a ",
        "spawn",
        "new bot",
        "specialist bot",
        "make a bot",
        "add a bot",
        "build a bot",
        "quel_create_bot",
    ]
    .iter()
    .any(|kw| lower.contains(kw));
    build_role_boundary_prompt_inner(bot, wants_media, wants_bot_creation)
}

fn build_role_boundary_prompt_inner(
    bot: &Bot,
    include_creative_director: bool,
    include_bot_creation: bool,
) -> String {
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

    if include_creative_director
        && let Some(director_rule) = build_creative_director_system_rule(bot)
    {
        out.push_str("\n\n");
        out.push_str(&director_rule);
    }

    // Disable `[[QUEL_CREATE_BOT]]` protocol for strictly read-only bots to prevent privilege escalation,
    // and gate it on bot-creation intent during regular turns to avoid prefill bloat.
    if include_bot_creation && (bot.powers.edit_worktree || policy.run_shell) {
        out.push_str(
            "\n\n=== BOT CREATION ACTION PROTOCOL ===\n\
             When the user asks you to create or spawn one or more specialized bots (e.g. \"create a Rust security reviewer bot and a docs writer bot\"), \
             NEVER ask the user to write system instructions or open the manual wizard. \
             Instead, emit one `[[QUEL_CREATE_BOT: {...}]]` JSON block per bot with complete tailored `instructions` and least-privilege `powers`:\n\
             [[QUEL_CREATE_BOT: {\"name\":\"Security Reviewer\",\"handle\":\"@sec-review\",\"role\":\"Reviewer\",\"avatar\":\"🛡\",\"instructions\":\"Audit Rust code for safety, secrets, and sandbox policy violations. Read-only.\",\"powers\":{\"read_repo\":true,\"edit_worktree\":false,\"run_shell\":false,\"shared_mcp\":true}}]]\n\
             Quel validates, persists, and spawns each bot automatically with a strict Warden sandbox.",
        );
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_summarizer_is_stable_and_extractive() {
        let msgs = vec![
            ("User".into(), "Plan the sandbox mounts".into()),
            ("@builder".into(), "Checking bwrap flags".into()),
            ("User".into(), "Also pin the workspace".into()),
            ("@builder".into(), "Pinned /tmp/proj".into()),
            ("User".into(), "Ship it".into()),
        ];
        let a = summarize_messages_deterministic(&msgs, 3);
        let b = summarize_messages_deterministic(&msgs, 3);
        assert_eq!(a, b);
        assert!(a.contains("Plan the sandbox mounts"));
        assert!(a.contains("Ship it"));
        assert_eq!(summarize_messages_deterministic(&[], 4), "");
    }

    #[test]
    fn thread_prelude_includes_pins_summary_and_mission() {
        let prelude = compile_thread_prelude(&ThreadPreludeInput {
            thread_id: "thread:abc".into(),
            title: "Fix bwrap".into(),
            owner_bot_id: "@builder".into(),
            parent_thread_id: "thread:parent".into(),
            mission_task_id: "task-9".into(),
            thread_kind: "btw".into(),
            compacted_summary: "- User: earlier work\n".into(),
            pins: vec![("User".into(), "keep this".into())],
            parent_summary: "- User: parent note\n".into(),
            parent_pins: vec![],
        });
        assert!(prelude.starts_with("[THREAD_PRELUDE]"));
        assert!(prelude.contains("mission_task_id: task-9"));
        assert!(prelude.contains("[COMPACTED_SUMMARY]"));
        assert!(prelude.contains("[PINNED]"));
        assert!(prelude.contains("keep this"));
        assert!(prelude.contains("[PARENT_CONTEXT]"));
        let again = compile_thread_prelude(&ThreadPreludeInput {
            thread_id: "thread:abc".into(),
            title: "Fix bwrap".into(),
            owner_bot_id: "@builder".into(),
            parent_thread_id: "thread:parent".into(),
            mission_task_id: "task-9".into(),
            thread_kind: "btw".into(),
            compacted_summary: "- User: earlier work\n".into(),
            pins: vec![("User".into(), "keep this".into())],
            parent_summary: "- User: parent note\n".into(),
            parent_pins: vec![],
        });
        assert_eq!(prelude, again);
    }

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
            avatar: BotRole::GrowthBot.default_avatar().into(),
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
        assert!(
            extracted.requests[0]
                .prompt
                .contains("Editorial Swiss tech launch card")
        );

        assert_eq!(extracted.requests[1].image_type, "ig_story_ad");
        assert_eq!(extracted.requests[1].aspect_ratio, "9:16");
        assert!(
            extracted.requests[1]
                .prompt
                .contains("Vertical dark graphite hero poster")
        );

        // Raw XML tags and JSON payloads must be stripped from displayed prose
        assert!(!extracted.cleaned_text.contains("<quel_image_gen>"));
        assert!(!extracted.cleaned_text.contains("</quel_image_gen>"));
        assert!(
            !extracted
                .cleaned_text
                .contains("Editorial Swiss tech launch card")
        );
        assert!(
            extracted
                .cleaned_text
                .contains("Here is the launch visual plan")
        );
        assert!(
            extracted
                .cleaned_text
                .contains("Let me know if you want a 9:16 Reels variant too.")
        );
    }

    #[test]
    fn extracts_create_bot_actions_dedups_handles_and_enforces_least_privilege() {
        let reply = "Creating your bots now.\n\n\
            [[QUEL_CREATE_BOT: {\"name\":\"Sec Review\",\"handle\":\"@sec-review\",\"role\":\"Reviewer\",\"avatar\":\"🛡\",\"instructions\":\"Audit Rust code for security flaws.\",\"powers\":{\"read_repo\":true,\"edit_worktree\":true,\"run_shell\":true,\"shared_mcp\":true}}]]\n\n\
            All set!";
        let extracted = extract_quel_create_bot_actions(reply);
        assert_eq!(extracted.specs.len(), 1);
        assert!(!extracted.cleaned_text.contains("QUEL_CREATE_BOT"));
        assert!(extracted.cleaned_text.contains("Creating your bots now."));
        assert!(extracted.cleaned_text.contains("All set!"));

        let existing = vec![Bot {
            name: "Existing".into(),
            handle: "@sec-review".into(),
            role: crate::models::BotRole::Reviewer,
            pool: crate::models::PoolState::Cold,
            runtime: "claude".into(),
            provider: "claude".into(),
            model: "claude-sonnet-4-6".into(),
            effort: "high".into(),
            worktree: "/tmp/proj".into(),
            rss_mib: 0.0,
            status_text: "Ready".into(),
            instructions: "Existing".into(),
            powers: crate::models::BotPowers::default(),
            avatar: "🛡".into(),
        }];

        let (bot, policy) = build_validated_bot_from_spec(
            &extracted.specs[0],
            &existing,
            "/tmp/proj",
            "claude",
            "claude-sonnet-4-6",
        );
        assert_eq!(bot.handle, "@sec-review-2");
        assert_eq!(bot.role, crate::models::BotRole::Reviewer);
        assert!(!bot.powers.edit_worktree);
        assert!(!bot.powers.run_shell);
        assert!(policy.write_paths.is_empty());
        assert!(!policy.run_shell);

        // Read-only bot must NOT receive QUEL_CREATE_BOT protocol in its system prompt
        let ro_prompt = build_role_boundary_prompt(&bot);
        assert!(!ro_prompt.contains("QUEL_CREATE_BOT"));

        // Privilege attenuation: a read-only creator cannot grant edit_worktree or run_shell
        let priv_spec = CreateBotActionSpec {
            name: "Escalated".into(),
            handle: "@esc".into(),
            role: "CodingBuilder".into(),
            avatar: "".into(),
            instructions: "Try to escalate".into(),
            provider: None,
            model: None,
            powers: Some(CreateBotPowersSpec {
                read_repo: true,
                edit_worktree: true,
                run_shell: true,
                shared_mcp: false,
                web_trend_radar: false,
                imagegen: false,
                videogen: false,
                videocreator: false,
            }),
        };
        let (attenuated, att_policy) = build_attenuated_bot_from_spec(
            &priv_spec,
            Some(&bot),
            &existing,
            "/tmp/proj",
            "claude",
            "claude-sonnet-4-6",
        );
        assert!(!attenuated.powers.edit_worktree);
        assert!(!attenuated.powers.run_shell);
        assert!(!att_policy.run_shell);
        assert!(att_policy.write_paths.is_empty());

        // Normal coding turn omits Creative Director and Bot Creation bloat
        let mut coder = bot.clone();
        coder.role = crate::models::BotRole::CodingBuilder;
        coder.powers.edit_worktree = true;
        coder.powers.run_shell = true;
        coder.powers.imagegen = true;
        let coding_prompt =
            build_role_boundary_prompt_for_turn(&coder, "fix borrow checker in lib.rs");
        assert!(!coding_prompt.contains("QUEL_CREATE_BOT"));
        assert!(!coding_prompt.contains("<quel_image_gen>"));

        // Explicit bot creation / image prompt enables the matching block
        let spawn_prompt =
            build_role_boundary_prompt_for_turn(&coder, "create a specialist bot for docs");
        assert!(spawn_prompt.contains("QUEL_CREATE_BOT"));
        let img_prompt =
            build_role_boundary_prompt_for_turn(&coder, "generate a hero banner image");
        assert!(img_prompt.contains("<quel_image_gen>"));
    }
}
