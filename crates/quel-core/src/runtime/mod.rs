mod launch_state;
use launch_state::LaunchState;
pub mod budget_guard;
pub mod build_gate;
pub mod cgroup_limits;
pub mod custom_registry;
pub mod exec_gate;
pub mod memory_governor;
pub mod model_sync;
pub mod opencode_pool;
pub mod pool;
pub mod psi_guard;
pub mod scheduler;
pub mod slm_boost;
pub mod snapshots;
pub mod tier1_http;
pub mod tier1_tools;
pub mod worktree_leases;

use crate::context::redact_secrets;
use crate::models::{Bot, BotRole, PermissionMode, ProviderEntry, RuntimeStatus, SkillItem};
use crate::security::{
    DEV_NETWORK_ALLOW_HOSTS, GitHookSnapshot, SandboxNetworkMode, WardenError, WardenPolicySpec,
    WardenRunner, canonicalize_mount_path, is_valid_egress_host,
};
use crate::traits::TurnEvent;
use anyhow::Result;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{LazyLock, RwLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Cap parallel Cargo build jobs to half the available CPUs (at least 1) so constrained laptops
/// with zram do not thrash during `cargo build` / `cargo test`.
pub fn safe_build_jobs() -> usize {
    (std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        / 2)
    .max(1)
}

/// Protective child environment defaults, filtered by `is_set` so user-set values always win.
pub fn protective_child_env_with<F>(is_set: F) -> Vec<(&'static str, String)>
where
    F: Fn(&str) -> bool,
{
    let safe_jobs = safe_build_jobs().to_string();
    let makeflags = format!("-j{safe_jobs}");
    let defaults: [(&'static str, String); 11] = [
        ("CARGO_BUILD_JOBS", safe_jobs.clone()),
        ("RAYON_NUM_THREADS", safe_jobs.clone()),
        ("GOMAXPROCS", safe_jobs.clone()),
        ("OMP_NUM_THREADS", safe_jobs.clone()),
        ("UV_CONCURRENT_INSTALLS", safe_jobs),
        ("MAKEFLAGS", makeflags),
        ("NODE_OPTIONS", "--max-old-space-size=512".to_string()),
        ("MALLOC_ARENA_MAX", "2".to_string()),
        ("GOGC", "20".to_string()),
        ("OPENCODE_DISABLE_LSP_DOWNLOAD", "true".to_string()),
        ("OPENCODE_DISABLE_LSP", "true".to_string()),
    ];
    defaults
        .into_iter()
        .filter(|(key, _)| !is_set(key))
        .collect()
}

/// Stepped adaptive health-poll backoff (`5ms -> 10ms -> 20ms -> 50ms`) so warm/fast
/// daemon spawns return in milliseconds instead of burning a flat `50ms` tick.
pub fn adaptive_health_backoff(attempt: u32) -> Duration {
    match attempt {
        0 => Duration::from_millis(5),
        1 => Duration::from_millis(10),
        2 => Duration::from_millis(20),
        _ => Duration::from_millis(50),
    }
}

/// Inject protective defaults into an agent child process unless the user already set them.
pub fn apply_protective_child_env(cmd: &mut Command) {
    for (key, value) in protective_child_env_with(|k| std::env::var_os(k).is_some()) {
        cmd.env(key, value);
    }
}

/// Strip one or more leading `{runtime}/` prefixes from a model name.
pub fn strip_runtime_prefix<'a>(runtime: &str, model: &'a str) -> &'a str {
    let rt = runtime.trim();
    let mut cur = model.trim();
    if rt.is_empty() {
        return cur;
    }
    while let Some((prefix, rest)) = cur.split_once('/') {
        if prefix.trim().eq_ignore_ascii_case(rt) {
            cur = rest.trim_start_matches('/');
        } else {
            break;
        }
    }
    cur
}

/// Format `runtime/model` without duplicating the runtime prefix (`opencode/opencode/x` ->
/// `opencode/x`).
pub fn format_runtime_model(runtime: &str, model: &str) -> String {
    let rt = runtime.trim();
    let short = strip_runtime_prefix(rt, model);
    if rt.is_empty() {
        short.to_string()
    } else if short.is_empty() {
        rt.to_string()
    } else {
        format!("{rt}/{short}")
    }
}

/// Detect CLI errors caused by a stale/unknown resumed session ID so the caller can retry fresh.
pub fn is_expired_session_error(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    let mentions_session =
        lower.contains("session") || lower.contains("conversation") || lower.contains("resume");
    if !mentions_session {
        return false;
    }
    [
        "not found",
        "unknown",
        "expired",
        "does not exist",
        "no such",
        "invalid session",
        "invalid resume",
        "could not find",
        "cannot find",
        "couldn't find",
        "no conversation",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

/// Native Rust HTTP chat providers that avoid spawning heavy CLI runtimes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeHttpProvider {
    Ollama,
    OpenAi,
    OpenRouter,
    Anthropic,
    Gemini,
    /// User-defined API provider from `~/.config/quel/providers.toml` (canonical id).
    Custom(String),
}

impl NativeHttpProvider {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Ollama => "ollama/native",
            Self::OpenAi => "openai/native",
            Self::OpenRouter => "openrouter/native",
            Self::Anthropic => "anthropic/native",
            Self::Gemini => "gemini/native",
            Self::Custom(_) => "custom/native",
        }
    }

    pub fn custom_id(&self) -> Option<&str> {
        match self {
            Self::Custom(id) => Some(id.as_str()),
            _ => None,
        }
    }
}

pub fn native_http_provider_from_runtime(runtime: &str) -> Option<NativeHttpProvider> {
    let lower = runtime.trim().to_ascii_lowercase();
    match lower.as_str() {
        "ollama" | "ollama/native" => Some(NativeHttpProvider::Ollama),
        "openai/native" => Some(NativeHttpProvider::OpenAi),
        "openrouter/native" => Some(NativeHttpProvider::OpenRouter),
        "anthropic/native" => Some(NativeHttpProvider::Anthropic),
        "gemini/native" => Some(NativeHttpProvider::Gemini),
        other => {
            // Custom API providers plug directly into the native Rust HTTP streaming runtime.
            custom_registry::custom_provider_config(other)
                .map(|cfg| NativeHttpProvider::Custom(cfg.id))
        }
    }
}

/// Non-coding bots (`@Image`, creative/planner/research/growth) that do not edit files or run shell.
pub fn is_non_coding_bot(bot: &Bot) -> bool {
    if bot.powers.edit_worktree || bot.powers.run_shell {
        return false;
    }
    if matches!(bot.role, BotRole::CodingBuilder | BotRole::Reviewer) {
        return false;
    }
    if matches!(bot.role, BotRole::GrowthBot | BotRole::ResearchRea) {
        return true;
    }
    let handle = bot.handle.trim_start_matches('@').to_ascii_lowercase();
    [
        "image",
        "img",
        "creative",
        "design",
        "planner",
        "plan",
        "research",
        "researcher",
        "rea",
        "growth",
        "marketing",
    ]
    .iter()
    .any(|kw| handle.contains(kw))
}

fn env_nonempty(key: &str) -> bool {
    std::env::var(key)
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
}

fn ollama_configured_locally() -> bool {
    env_nonempty("OLLAMA_HOST") || find_in_path("ollama").is_some()
}

fn default_native_provider_available(provider: &str) -> bool {
    match provider {
        "anthropic" => env_nonempty("ANTHROPIC_API_KEY"),
        "openai" => env_nonempty("OPENAI_API_KEY"),
        "gemini" => env_nonempty("GEMINI_API_KEY") || env_nonempty("GOOGLE_API_KEY"),
        "openrouter" => env_nonempty("OPENROUTER_API_KEY"),
        "ollama" => ollama_configured_locally(),
        _ => false,
    }
}

/// For non-coding bots currently routed to the heavy `opencode` CLI, prefer the native Rust HTTP
/// provider when a provider key or local Ollama is available. Returns `(runtime, model)`.
pub fn resolve_non_coding_native_route(
    bot: Option<&Bot>,
    runtime: &str,
    model: &str,
) -> Option<(String, String)> {
    resolve_non_coding_native_route_with(bot, runtime, model, default_native_provider_available)
}

/// Same as [`resolve_non_coding_native_route`] with a custom provider-availability check
/// (`"anthropic"`, `"openai"`, `"gemini"`, `"openrouter"`, `"ollama"`).
pub fn resolve_non_coding_native_route_with<F>(
    bot: Option<&Bot>,
    runtime: &str,
    model: &str,
    is_available: F,
) -> Option<(String, String)>
where
    F: Fn(&str) -> bool,
{
    if !runtime.trim().eq_ignore_ascii_case("opencode") {
        return None;
    }
    let bot = bot?;
    if !is_non_coding_bot(bot) {
        return None;
    }
    let model_trimmed = model.trim();
    let lower_model = model_trimmed.to_ascii_lowercase();
    let model_is_default =
        model_trimmed.is_empty() || lower_model == "default" || lower_model == "opencode-default";
    // `opencode`-specific models (e.g. `opencode/big-pickle`) cannot run on native providers:
    // treat them as an explicit pin to `opencode`.
    let opencode_specific = lower_model.starts_with("opencode/")
        || (lower_model.starts_with("opencode-") && !model_is_default)
        || lower_model.contains("big-pickle");
    if opencode_specific {
        return None;
    }
    if model_is_default {
        if is_available("ollama") {
            return Some((
                NativeHttpProvider::Ollama.label().into(),
                "qwen2.5-coder".to_string(),
            ));
        }
        if is_available("openrouter") {
            return Some((
                NativeHttpProvider::OpenRouter.label().into(),
                "openrouter/auto".to_string(),
            ));
        }
        if is_available("gemini") {
            return Some((
                NativeHttpProvider::Gemini.label().into(),
                "gemini-2.5-flash".to_string(),
            ));
        }
        if is_available("anthropic") {
            return Some((
                NativeHttpProvider::Anthropic.label().into(),
                "claude-sonnet-4-6".to_string(),
            ));
        }
        if is_available("openai") {
            return Some((
                NativeHttpProvider::OpenAi.label().into(),
                "gpt-4.1-mini".to_string(),
            ));
        }
        return None;
    }
    let provider_hint = if !bot.provider.trim().is_empty() {
        bot.provider.trim().to_ascii_lowercase()
    } else {
        runtime.trim().to_ascii_lowercase()
    };
    let strip_model_prefix = |prefix: &str| {
        if model_trimmed.len() >= prefix.len()
            && model_trimmed[..prefix.len()].eq_ignore_ascii_case(prefix)
        {
            model_trimmed[prefix.len()..].trim_start_matches('/')
        } else {
            model_trimmed
        }
    };
    let wants_anthropic = provider_hint == "anthropic"
        || lower_model.starts_with("claude")
        || lower_model.starts_with("anthropic/");
    if wants_anthropic && is_available("anthropic") {
        let m = strip_model_prefix("anthropic/");
        return Some((NativeHttpProvider::Anthropic.label().into(), m.to_string()));
    }
    let wants_openai = provider_hint == "openai"
        || lower_model.starts_with("gpt-")
        || lower_model.starts_with("o1")
        || lower_model.starts_with("o3")
        || lower_model.starts_with("o4")
        || lower_model.starts_with("openai/");
    if wants_openai && is_available("openai") {
        let m = strip_model_prefix("openai/");
        return Some((NativeHttpProvider::OpenAi.label().into(), m.to_string()));
    }
    let wants_gemini = provider_hint == "gemini"
        || lower_model.starts_with("gemini-")
        || lower_model.starts_with("google/");
    if wants_gemini && is_available("gemini") {
        let m = strip_model_prefix("google/");
        return Some((NativeHttpProvider::Gemini.label().into(), m.to_string()));
    }
    if is_available("openrouter") {
        return Some((
            NativeHttpProvider::OpenRouter.label().into(),
            model_trimmed.to_string(),
        ));
    }
    if is_available("ollama") {
        return Some((
            NativeHttpProvider::Ollama.label().into(),
            model_trimmed.to_string(),
        ));
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamMode {
    JsonLines,
    PlainChunks,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptDelivery {
    PositionalAfterDashDash,
    FlagP,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionFlagStyle {
    Claude,
    Codex,
    Gemini,
    Agy,
    Kiro,
    Cline,
    None,
}

/// Single declarative source of truth for every local CLI / provider runtime so aliases,
/// binaries, model flags, permission flags, stream mode, allowlisted hosts/env, and config dirs
/// can never drift out of sync across `probe_local_runtimes`, `apply_runtime_profile`,
/// `dispatch_cli_turn_with_runner`, `append_model_flag`, `append_permission_flags`, and `model_sync`.
#[derive(Debug, Clone, Copy)]
pub struct RuntimeDescriptor {
    pub id: &'static str,
    pub aliases: &'static [&'static str],
    pub binaries: &'static [&'static str],
    pub tier: &'static str,
    pub default_model: &'static str,
    pub fallback_models: &'static [&'static str],
    pub model_flag: Option<&'static str>,
    pub base_args: &'static [&'static str],
    pub prompt_delivery: PromptDelivery,
    pub stream_mode: StreamMode,
    pub permission_style: PermissionFlagStyle,
    pub allow_hosts: &'static [&'static str],
    pub allow_env: &'static [&'static str],
    pub home_dirs: &'static [&'static str],
    pub dispatchable: bool,
}

pub const RUNTIME_DESCRIPTORS: &[RuntimeDescriptor] = &[
    RuntimeDescriptor {
        id: "claude",
        aliases: &["claude"],
        binaries: &["claude"],
        tier: "Tier-2 PTY",
        default_model: "claude-sonnet-4-6",
        fallback_models: &[
            "claude-sonnet-4-6",
            "claude-opus-4-6",
            "claude-haiku-4-5",
            "claude-sonnet-4",
            "claude-opus-4",
            "default",
        ],
        model_flag: Some("--model"),
        base_args: &[
            "-p",
            "--output-format",
            "stream-json",
            "--include-partial-messages",
            "--verbose",
        ],
        prompt_delivery: PromptDelivery::PositionalAfterDashDash,
        stream_mode: StreamMode::JsonLines,
        permission_style: PermissionFlagStyle::Claude,
        allow_hosts: &[
            "api.anthropic.com",
            "claude.ai",
            "platform.claude.com",
            "statsig.anthropic.com",
            "console.anthropic.com",
        ],
        allow_env: &[
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_BASE_URL",
            "ANTHROPIC_AUTH_TOKEN",
            "CLAUDE_CODE_OAUTH_TOKEN",
            "CLAUDE_CONFIG_DIR",
        ],
        home_dirs: &[
            ".claude",
            ".claude.json",
            ".config/claude",
            ".cache/claude",
            ".local/share/claude",
            ".local/state/claude",
        ],
        dispatchable: true,
    },
    RuntimeDescriptor {
        id: "codex",
        aliases: &["codex"],
        binaries: &["codex"],
        tier: "Tier-2 PTY",
        default_model: "gpt-6-luna",
        fallback_models: &[
            "gpt-6-luna",
            "gpt-5.6-luna",
            "gpt-5.6-terra",
            "gpt-reserve",
            "default",
        ],
        model_flag: Some("-m"),
        base_args: &["exec", "--json"],
        prompt_delivery: PromptDelivery::PositionalAfterDashDash,
        stream_mode: StreamMode::JsonLines,
        permission_style: PermissionFlagStyle::Codex,
        allow_hosts: &["api.openai.com", "chatgpt.com", "auth.openai.com"],
        allow_env: &[
            "OPENAI_API_KEY",
            "OPENAI_BASE_URL",
            "OPENAI_ORG_ID",
            "OPENAI_PROJECT_ID",
            "CODEX_HOME",
        ],
        home_dirs: &[
            ".codex",
            ".config/codex",
            ".cache/codex",
            ".local/share/codex",
            ".local/state/codex",
        ],
        dispatchable: true,
    },
    RuntimeDescriptor {
        id: "gemini",
        aliases: &["gemini"],
        binaries: &["gemini"],
        tier: "Tier-2 ACP",
        default_model: "gemini-2.5-pro",
        fallback_models: &[
            "gemini-2.5-pro",
            "gemini-2.5-flash",
            "gemini-2.5-flash-lite",
            "default",
        ],
        model_flag: Some("-m"),
        base_args: &["--output-format", "stream-json"],
        prompt_delivery: PromptDelivery::FlagP,
        stream_mode: StreamMode::JsonLines,
        permission_style: PermissionFlagStyle::Gemini,
        allow_hosts: &[
            "generativelanguage.googleapis.com",
            "oauth2.googleapis.com",
            "cloudcode-pa.googleapis.com",
            "daily-cloudcode-pa.googleapis.com",
            "www.googleapis.com",
            "accounts.google.com",
            "aiplatform.googleapis.com",
            "play.googleapis.com",
        ],
        allow_env: &[
            "GEMINI_API_KEY",
            "GOOGLE_API_KEY",
            "GOOGLE_CLOUD_PROJECT",
            "GOOGLE_CLOUD_LOCATION",
            "GOOGLE_GENAI_USE_VERTEXAI",
            "GEMINI_MODEL",
        ],
        home_dirs: &[
            ".gemini",
            ".config/gemini",
            ".cache/gemini",
            ".local/share/gemini",
            ".local/state/gemini",
        ],
        dispatchable: true,
    },
    RuntimeDescriptor {
        id: "devin",
        aliases: &["devin", "devin acp"],
        binaries: &["devin"],
        tier: "Tier-2 ACP",
        default_model: "swe-2-flash-medium",
        fallback_models: &[
            "swe-2-flash-medium",
            "swe-1-6-slow",
            "devin-default",
            "claude-sonnet-4-6",
            "gpt-5",
            "default",
        ],
        model_flag: Some("--model"),
        base_args: &[],
        prompt_delivery: PromptDelivery::FlagP,
        stream_mode: StreamMode::PlainChunks,
        permission_style: PermissionFlagStyle::None,
        allow_hosts: &[
            "api.devin.ai",
            "app.devin.ai",
            "static.devin.ai",
            "server.codeium.com",
            "api.codeium.com",
            "unleash.codeium.com",
        ],
        allow_env: &["DEVIN_API_KEY", "CODEIUM_API_KEY"],
        home_dirs: &[
            ".devin",
            ".config/devin",
            ".local/share/devin",
            ".local/share/devin/cli/logs",
            ".local/share/devin/cli/session_locks",
            ".local/share/devin/cli/transcripts",
            ".local/share/devin/cli/summaries",
            ".cache/devin",
            ".local/state/devin",
        ],
        dispatchable: true,
    },
    RuntimeDescriptor {
        id: "kiro",
        aliases: &["kiro", "kiro-cli"],
        binaries: &["kiro-cli", "kiro"],
        tier: "Tier-2 CLI",
        default_model: "kiro-auto",
        fallback_models: &[
            "kiro-auto",
            "claude-sonnet-4-6",
            "claude-haiku-4-5",
            "default",
        ],
        model_flag: Some("--model"),
        base_args: &["chat", "--no-interactive"],
        prompt_delivery: PromptDelivery::PositionalAfterDashDash,
        stream_mode: StreamMode::PlainChunks,
        permission_style: PermissionFlagStyle::Kiro,
        allow_hosts: &[
            "q.us-east-1.amazonaws.com",
            "oidc.us-east-1.amazonaws.com",
            "sso.us-east-1.amazonaws.com",
            "codewhisperer.us-east-1.amazonaws.com",
            "cognito-idp.us-east-1.amazonaws.com",
        ],
        allow_env: &[],
        home_dirs: &[
            ".kiro",
            ".config/kiro",
            ".config/kiro-cli",
            ".local/share/kiro-cli",
            ".cache/kiro-cli",
            ".local/state/kiro-cli",
            ".local/share/amazon-q",
        ],
        dispatchable: true,
    },
    RuntimeDescriptor {
        id: "agy",
        aliases: &["agy", "antigravity"],
        binaries: &["agy", "antigravity"],
        tier: "Tier-2 CLI",
        default_model: "gemini-4-neon",
        fallback_models: &[
            "gemini-4-neon",
            "gemini-2.5-pro",
            "claude-sonnet-4-6",
            "default",
        ],
        model_flag: Some("--model"),
        base_args: &[],
        prompt_delivery: PromptDelivery::FlagP,
        stream_mode: StreamMode::PlainChunks,
        permission_style: PermissionFlagStyle::Agy,
        allow_hosts: &[
            "generativelanguage.googleapis.com",
            "oauth2.googleapis.com",
            "cloudcode-pa.googleapis.com",
            "daily-cloudcode-pa.googleapis.com",
            "daily-cloudcode-pa.sandbox.googleapis.com",
            "accounts.google.com",
            "www.googleapis.com",
            "antigravity.google",
            "play.googleapis.com",
        ],
        allow_env: &[
            "GEMINI_API_KEY",
            "GOOGLE_API_KEY",
            "ANTIGRAVITY_API_KEY",
            "GOOGLE_CLOUD_PROJECT",
        ],
        home_dirs: &[
            ".gemini",
            ".config/antigravity",
            ".cache/antigravity",
            ".local/share/antigravity",
            ".local/state/antigravity",
        ],
        dispatchable: true,
    },
    RuntimeDescriptor {
        id: "opencode",
        aliases: &["opencode"],
        binaries: &["opencode"],
        tier: "Tier-2 CLI",
        default_model: "opencode/big-pickle",
        fallback_models: &[
            "opencode/big-pickle",
            "opencode/deepseek-v4.1-flash-free",
            "opencode/flint-v1.1-free",
            "opencode/hy4-flash-free",
            "opencode/mimo-v2.6-flash-free",
            "opencode/muse-ember-1.1-free",
            "opencode/nemotron-3.5-lightning-free",
            "opencode/nemotron-3.5-super-vl-free",
            "opencode/subq-savant-1.4-free",
            "opencode-default",
            "claude-sonnet-4-6",
            "gpt-5-codex",
            "default",
        ],
        model_flag: Some("-m"),
        base_args: &["run", "--standalone", "--format", "json"],
        prompt_delivery: PromptDelivery::PositionalAfterDashDash,
        stream_mode: StreamMode::JsonLines,
        permission_style: PermissionFlagStyle::None,
        allow_hosts: &[
            "opencode.ai",
            "api.opencode.ai",
            "models.opencode.ai",
            "models.dev",
        ],
        allow_env: &[
            "OPENCODE_API_KEY",
            "OPENCODE_CONFIG",
            "OPENCODE_CONFIG_DIR",
            "OPENCODE_DB",
        ],
        home_dirs: &[
            ".config/opencode",
            ".local/share/opencode",
            ".local/share/opencode/log",
            ".cache/opencode",
            ".local/state/opencode",
        ],
        dispatchable: true,
    },
    RuntimeDescriptor {
        id: "copilot",
        aliases: &["copilot", "gh-copilot"],
        binaries: &["copilot", "gh-copilot"],
        tier: "Tier-2 CLI",
        default_model: "default",
        fallback_models: &[],
        model_flag: None,
        base_args: &[],
        prompt_delivery: PromptDelivery::PositionalAfterDashDash,
        stream_mode: StreamMode::None,
        permission_style: PermissionFlagStyle::None,
        allow_hosts: &[],
        allow_env: &[],
        home_dirs: &[],
        dispatchable: false,
    },
    RuntimeDescriptor {
        id: "cursor-agent",
        aliases: &["cursor-agent"],
        binaries: &["cursor-agent"],
        tier: "Tier-2 CLI",
        default_model: "default",
        fallback_models: &[],
        model_flag: None,
        base_args: &[],
        prompt_delivery: PromptDelivery::PositionalAfterDashDash,
        stream_mode: StreamMode::None,
        permission_style: PermissionFlagStyle::None,
        allow_hosts: &[],
        allow_env: &[],
        home_dirs: &[],
        dispatchable: false,
    },
    RuntimeDescriptor {
        id: "qwen",
        aliases: &["qwen", "qwen-code"],
        binaries: &["qwen", "qwen-code"],
        tier: "Tier-2 CLI",
        default_model: "default",
        fallback_models: &[],
        model_flag: Some("-m"),
        base_args: &[],
        prompt_delivery: PromptDelivery::FlagP,
        stream_mode: StreamMode::PlainChunks,
        permission_style: PermissionFlagStyle::None,
        allow_hosts: &[
            "dashscope.aliyuncs.com",
            "dashscope-intl.aliyuncs.com",
            "portal.qwen.ai",
            "auth.qwen.ai",
            "chat.qwen.ai",
            "api.qwen.ai",
            "*.qwen.ai",
            "*.qwencloud.com",
            "api.openai.com",
        ],
        allow_env: &["DASHSCOPE_API_KEY", "OPENAI_API_KEY", "QWEN_HOME"],
        home_dirs: &[".qwen", ".config/qwen", ".local/state/qwen"],
        dispatchable: true,
    },
    RuntimeDescriptor {
        id: "grok",
        aliases: &["grok"],
        binaries: &["grok"],
        tier: "Tier-2 CLI",
        default_model: "default",
        fallback_models: &[],
        model_flag: Some("-m"),
        base_args: &[],
        prompt_delivery: PromptDelivery::FlagP,
        stream_mode: StreamMode::PlainChunks,
        permission_style: PermissionFlagStyle::None,
        allow_hosts: &["api.x.ai"],
        allow_env: &["XAI_API_KEY"],
        home_dirs: &[".grok", ".config/grok"],
        dispatchable: true,
    },
    RuntimeDescriptor {
        id: "crush",
        aliases: &["crush"],
        binaries: &["crush"],
        tier: "Tier-2 CLI",
        default_model: "default",
        fallback_models: &[],
        model_flag: None,
        base_args: &["run"],
        prompt_delivery: PromptDelivery::PositionalAfterDashDash,
        stream_mode: StreamMode::PlainChunks,
        permission_style: PermissionFlagStyle::None,
        allow_hosts: &[
            "api.anthropic.com",
            "api.openai.com",
            "openrouter.ai",
            "generativelanguage.googleapis.com",
        ],
        allow_env: &[
            "ANTHROPIC_API_KEY",
            "OPENAI_API_KEY",
            "OPENROUTER_API_KEY",
            "GEMINI_API_KEY",
        ],
        home_dirs: &[".config/crush", ".local/share/crush", ".local/state/crush"],
        dispatchable: true,
    },
    RuntimeDescriptor {
        id: "kimi",
        aliases: &["kimi"],
        binaries: &["kimi"],
        tier: "Tier-2 CLI",
        default_model: "default",
        fallback_models: &[],
        model_flag: None,
        base_args: &[],
        prompt_delivery: PromptDelivery::PositionalAfterDashDash,
        stream_mode: StreamMode::None,
        permission_style: PermissionFlagStyle::None,
        allow_hosts: &[],
        allow_env: &[],
        home_dirs: &[],
        dispatchable: false,
    },
    RuntimeDescriptor {
        id: "aider",
        aliases: &["aider"],
        binaries: &["aider"],
        tier: "Tier-2 CLI",
        default_model: "default",
        fallback_models: &["default"],
        model_flag: Some("--model"),
        base_args: &[],
        prompt_delivery: PromptDelivery::PositionalAfterDashDash,
        stream_mode: StreamMode::PlainChunks,
        permission_style: PermissionFlagStyle::None,
        allow_hosts: &[
            "api.openai.com",
            "api.anthropic.com",
            "api.deepseek.com",
            "openrouter.ai",
            "api.groq.com",
        ],
        allow_env: &[
            "OPENAI_API_KEY",
            "ANTHROPIC_API_KEY",
            "DEEPSEEK_API_KEY",
            "OPENROUTER_API_KEY",
        ],
        home_dirs: &[".aider", ".config/aider", ".cache/aider"],
        dispatchable: true,
    },
    RuntimeDescriptor {
        id: "goose",
        aliases: &["goose"],
        binaries: &["goose"],
        tier: "Tier-2 CLI",
        default_model: "default",
        fallback_models: &["default"],
        model_flag: Some("--model"),
        base_args: &["run"],
        prompt_delivery: PromptDelivery::PositionalAfterDashDash,
        stream_mode: StreamMode::PlainChunks,
        permission_style: PermissionFlagStyle::None,
        allow_hosts: &[
            "api.openai.com",
            "api.anthropic.com",
            "api.deepseek.com",
            "openrouter.ai",
            "api.groq.com",
        ],
        allow_env: &[
            "OPENAI_API_KEY",
            "ANTHROPIC_API_KEY",
            "DEEPSEEK_API_KEY",
            "OPENROUTER_API_KEY",
        ],
        home_dirs: &[".config/goose", ".local/share/goose", ".cache/goose"],
        dispatchable: true,
    },
    RuntimeDescriptor {
        id: "cline",
        aliases: &["cline"],
        binaries: &["cline"],
        tier: "Tier-2 CLI",
        default_model: "default",
        fallback_models: &["default"],
        model_flag: Some("-m"),
        base_args: &["--json"],
        prompt_delivery: PromptDelivery::PositionalAfterDashDash,
        stream_mode: StreamMode::JsonLines,
        permission_style: PermissionFlagStyle::Cline,
        allow_hosts: &[
            "api.openai.com",
            "api.anthropic.com",
            "api.deepseek.com",
            "openrouter.ai",
            "api.groq.com",
            "api.cline.bot",
            "app.cline.bot",
            "cline.bot",
            "data.cline.bot",
        ],
        allow_env: &[
            "OPENAI_API_KEY",
            "ANTHROPIC_API_KEY",
            "DEEPSEEK_API_KEY",
            "OPENROUTER_API_KEY",
        ],
        home_dirs: &[
            ".cline",
            ".config/cline",
            ".cache/cline",
            ".local/state/cline",
        ],
        dispatchable: true,
    },
    RuntimeDescriptor {
        id: "amp",
        aliases: &["amp"],
        binaries: &["amp"],
        tier: "Tier-2 CLI",
        default_model: "default",
        fallback_models: &["default"],
        model_flag: None,
        base_args: &[],
        prompt_delivery: PromptDelivery::PositionalAfterDashDash,
        stream_mode: StreamMode::PlainChunks,
        permission_style: PermissionFlagStyle::None,
        allow_hosts: &["api.openai.com", "ampcode.com", "*.ampcode.com"],
        allow_env: &["OPENAI_API_KEY", "ANTHROPIC_API_KEY", "AMP_API_KEY"],
        home_dirs: &[".amp", ".config/amp", ".cache/amp"],
        dispatchable: true,
    },
    RuntimeDescriptor {
        id: "deepseek",
        aliases: &["deepseek", "dsh"],
        binaries: &["dsh", "deepseek"],
        tier: "Tier-2 CLI",
        default_model: "default",
        fallback_models: &[],
        model_flag: None,
        base_args: &[],
        prompt_delivery: PromptDelivery::PositionalAfterDashDash,
        stream_mode: StreamMode::None,
        permission_style: PermissionFlagStyle::None,
        allow_hosts: &[],
        allow_env: &[],
        home_dirs: &[],
        dispatchable: false,
    },
    RuntimeDescriptor {
        id: "freebuff",
        aliases: &["freebuff"],
        binaries: &["freebuff"],
        tier: "Tier-2 PTY",
        default_model: "freebuff-tty",
        fallback_models: &["freebuff-tty (interactive terminal)"],
        model_flag: None,
        base_args: &[],
        prompt_delivery: PromptDelivery::PositionalAfterDashDash,
        stream_mode: StreamMode::None,
        permission_style: PermissionFlagStyle::None,
        allow_hosts: &[],
        allow_env: &[],
        home_dirs: &[],
        dispatchable: false,
    },
    RuntimeDescriptor {
        id: "ollama",
        aliases: &["ollama", "ollama/native"],
        binaries: &["ollama"],
        tier: "Tier-1 Local",
        default_model: "qwen2.5-coder",
        fallback_models: &["qwen2.5-coder:14b", "llama3.3", "deepseek-r1", "default"],
        model_flag: None,
        base_args: &[],
        prompt_delivery: PromptDelivery::PositionalAfterDashDash,
        stream_mode: StreamMode::None,
        permission_style: PermissionFlagStyle::None,
        allow_hosts: &[],
        allow_env: &[],
        home_dirs: &[],
        dispatchable: false,
    },
];

/// Truthful classification of how a provider/runtime handles per-tool approvals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderApprovalCapability {
    /// Execution is genuinely blocked before starting until explicit authorization.
    GenuinelyGated,
    /// Provider emits tool events after execution has already started inside Warden;
    /// the UI cannot hold the tool before execution, only observe status and stop the turn.
    Observational,
    /// Provider or transport does not support interactive per-tool approval gating.
    Unsupported,
}

impl ProviderApprovalCapability {
    pub fn label(self) -> &'static str {
        match self {
            Self::GenuinelyGated => "genuinely_gated",
            Self::Observational => "observational",
            Self::Unsupported => "unsupported",
        }
    }
}

/// Per-provider approval enforcement capability and cancellation support.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalCapabilityReport {
    pub runtime: String,
    pub capability: ProviderApprovalCapability,
    pub supports_cancel: bool,
    pub pre_exec_policy_enforced: bool,
    pub summary: &'static str,
}

/// Classify a runtime's approval capability honestly.
///
/// External CLIs and pooled daemons execute tools inside the provider process and emit
/// `ToolStarted` / `tool_call` notifications *after* execution has begun; they are never
/// reported as `GenuinelyGated` for interactive UI per-tool Approve/Reject cards.
pub fn approval_capability_for_runtime(runtime: &str) -> ApprovalCapabilityReport {
    let lower = runtime.trim().to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "tier1" | "tier1-tools" | "quel-tier1" | "quel-controlled"
    ) {
        return ApprovalCapabilityReport {
            runtime: lower,
            capability: ProviderApprovalCapability::GenuinelyGated,
            supports_cancel: true,
            pre_exec_policy_enforced: true,
            summary: "Quel-controlled operation blocks before execution until explicit authorization",
        };
    }
    if native_http_provider_from_runtime(&lower).is_some() {
        return ApprovalCapabilityReport {
            runtime: lower,
            capability: ProviderApprovalCapability::Unsupported,
            supports_cancel: true,
            pre_exec_policy_enforced: true,
            summary: "Native HTTP text stream executes no local tools; Esc stops the stream",
        };
    }
    if let Some(proto) = pool::DaemonProtocol::for_runtime(&lower) {
        match proto {
            pool::DaemonProtocol::AcpJsonRpc => {
                return ApprovalCapabilityReport {
                    runtime: lower,
                    capability: ProviderApprovalCapability::Observational,
                    supports_cancel: true,
                    pre_exec_policy_enforced: true,
                    summary: "ACP enforces permission mode before tool execution; live UI tool events are observational (Esc stops)",
                };
            }
            pool::DaemonProtocol::OpenCodeHttpSse => {
                return ApprovalCapabilityReport {
                    runtime: lower,
                    capability: ProviderApprovalCapability::Observational,
                    supports_cancel: true,
                    pre_exec_policy_enforced: true,
                    summary: "OpenCode daemon emits tool events after start inside Warden; UI is observational (Esc stops)",
                };
            }
            pool::DaemonProtocol::OpenAiCompatHttp => {
                return ApprovalCapabilityReport {
                    runtime: lower,
                    capability: ProviderApprovalCapability::Unsupported,
                    supports_cancel: true,
                    pre_exec_policy_enforced: true,
                    summary: "OpenAI-compatible HTTP daemon lacks per-tool approval protocol; read-only turns fail closed (Esc stops)",
                };
            }
        }
    }
    if let Some(desc) = runtime_descriptor(&lower) {
        if !desc.dispatchable {
            return ApprovalCapabilityReport {
                runtime: desc.id.to_string(),
                capability: ProviderApprovalCapability::Unsupported,
                supports_cancel: false,
                pre_exec_policy_enforced: false,
                summary: "Runtime is not dispatchable in Quel",
            };
        }
        return match desc.stream_mode {
            StreamMode::JsonLines => ApprovalCapabilityReport {
                runtime: desc.id.to_string(),
                capability: ProviderApprovalCapability::Observational,
                supports_cancel: true,
                pre_exec_policy_enforced: true,
                summary: "External CLI emits tool events after starting inside Warden; UI is observational (Esc stops)",
            },
            StreamMode::PlainChunks => ApprovalCapabilityReport {
                runtime: desc.id.to_string(),
                capability: ProviderApprovalCapability::Unsupported,
                supports_cancel: true,
                pre_exec_policy_enforced: true,
                summary: "Plain-stream CLI lacks per-tool approval events; Warden sandbox and fail-closed read-only apply (Esc stops)",
            },
            StreamMode::None => ApprovalCapabilityReport {
                runtime: desc.id.to_string(),
                capability: ProviderApprovalCapability::Unsupported,
                supports_cancel: false,
                pre_exec_policy_enforced: false,
                summary: "Runtime has no supported approval or streaming protocol",
            },
        };
    }
    ApprovalCapabilityReport {
        runtime: lower,
        capability: ProviderApprovalCapability::Unsupported,
        supports_cancel: false,
        pre_exec_policy_enforced: false,
        summary: "Unknown runtime; approval gating unsupported",
    }
}

/// Complete capability matrix across Quel-controlled tools and all registered runtimes.
pub fn provider_approval_capability_matrix() -> Vec<ApprovalCapabilityReport> {
    let mut rows = vec![approval_capability_for_runtime("tier1-tools")];
    for desc in RUNTIME_DESCRIPTORS {
        rows.push(approval_capability_for_runtime(desc.id));
    }
    for native in [
        "openai/native",
        "anthropic/native",
        "gemini/native",
        "openrouter/native",
    ] {
        rows.push(approval_capability_for_runtime(native));
    }
    rows
}

/// Look up a runtime descriptor by canonical ID or any registered alias (case-insensitive).
pub fn runtime_descriptor(name_or_alias: &str) -> Option<&'static RuntimeDescriptor> {
    let lower = name_or_alias.trim().to_ascii_lowercase();
    if let Some(desc) = RUNTIME_DESCRIPTORS
        .iter()
        .find(|d| d.id == lower || d.aliases.iter().any(|&a| a == lower))
    {
        return Some(desc);
    }
    // User-defined custom agent CLIs / API providers from ~/.config/quel/*.toml.
    custom_registry::custom_runtime_descriptor(&lower)
}

/// Comprehensive scanner for installed local AI agents & CLIs on the user's PC.
pub fn probe_local_runtimes() -> Vec<RuntimeStatus> {
    let mut out: Vec<RuntimeStatus> = RUNTIME_DESCRIPTORS
        .iter()
        .map(|desc| {
            let t0 = Instant::now();
            let found = desc.binaries.iter().find_map(|b| find_in_path(b));
            let latency_ms = t0.elapsed().as_millis().max(1) as u32;
            let detected = found.is_some();
            let version = found
                .map(|p| {
                    p.file_name()
                        .map(|n| format!("installed ({})", n.to_string_lossy()))
                        .unwrap_or_else(|| "installed".into())
                })
                .unwrap_or_else(|| "not found".into());
            RuntimeStatus {
                name: desc.id.into(),
                version,
                detected,
                latency_ms,
                tier: desc.tier.into(),
            }
        })
        .collect();
    // Auto-detect installed custom agent CLIs (agents.toml) plus built-in autodetect hints.
    for cfg in custom_registry::custom_agent_configs() {
        if out.iter().any(|r| r.name == cfg.id) {
            continue;
        }
        let t0 = Instant::now();
        let found = custom_registry::resolve_agent_binary(&cfg);
        let detected = found.is_some();
        let latency_ms = t0.elapsed().as_millis().max(1) as u32;
        out.push(RuntimeStatus {
            name: cfg.id.clone(),
            version: found
                .map(|p| {
                    p.file_name()
                        .map(|n| format!("installed ({})", n.to_string_lossy()))
                        .unwrap_or_else(|| "installed".into())
                })
                .unwrap_or_else(|| "not found".into()),
            detected,
            latency_ms,
            tier: match cfg.output_mode {
                custom_registry::CustomOutputMode::Acp => "Custom ACP".into(),
                _ => "Custom CLI".into(),
            },
        });
    }
    // Custom API providers are selectable as native HTTP runtimes for bot creation.
    for cfg in custom_registry::custom_provider_configs() {
        if out.iter().any(|r| r.name == cfg.id) {
            continue;
        }
        out.push(RuntimeStatus {
            name: cfg.id.clone(),
            version: format!("API ({})", cfg.api_format.as_str()),
            detected: true,
            latency_ms: 1,
            tier: "Custom API".into(),
        });
    }
    // Built-in auto-detection hints for common newly installed CLIs.
    for (id, binaries, tier) in [
        ("aider", &["aider"][..], "Custom CLI"),
        ("goose", &["goose"][..], "Custom CLI"),
        ("cline", &["cline"][..], "Custom CLI"),
        ("qwen-code", &["qwen-code", "qwen"][..], "Custom CLI"),
        ("amp", &["amp"][..], "Custom CLI"),
    ] {
        if runtime_descriptor(id).is_some() || out.iter().any(|r| r.name == id) {
            continue;
        }
        let t0 = Instant::now();
        let found = binaries.iter().find_map(|b| find_in_path(b));
        let detected = found.is_some();
        if detected {
            out.push(RuntimeStatus {
                name: id.into(),
                version: found
                    .map(|p| {
                        format!(
                            "installed ({})",
                            p.file_name().unwrap_or_default().to_string_lossy()
                        )
                    })
                    .unwrap_or_default(),
                detected: true,
                latency_ms: t0.elapsed().as_millis().max(1) as u32,
                tier: tier.into(),
            });
        }
    }
    out
}

/// Build real `/providers` entries from detected local runtimes, Ollama, custom API providers
/// (`providers.toml`), and custom agent CLIs (`agents.toml`).
pub fn build_live_providers(runtimes: &[RuntimeStatus]) -> Vec<ProviderEntry> {
    let registry = custom_registry::cached_registry();
    build_live_providers_with_registry(runtimes, &registry)
}

fn custom_provider_entry(cfg: &custom_registry::CustomProviderConfig) -> ProviderEntry {
    let key_status = if let Some(env_name) = &cfg.api_key_env {
        if std::env::var(env_name)
            .ok()
            .is_some_and(|v| !v.trim().is_empty())
        {
            format!("Custom API · key from {env_name}")
        } else {
            format!("Custom API · no key (set {env_name} or save key)")
        }
    } else if cfg.is_local_endpoint() {
        "Custom API · local (no key)".to_string()
    } else {
        format!("Custom API · keychain {}", cfg.keychain_alias())
    };
    ProviderEntry {
        name: cfg.id.clone(),
        key_status,
        storage: format!("Custom API ({})", cfg.api_format.as_str()),
        default_model: cfg.effective_default_model(),
        healthy: true,
    }
}

pub fn build_live_providers_with_registry(
    runtimes: &[RuntimeStatus],
    registry: &custom_registry::CustomRegistry,
) -> Vec<ProviderEntry> {
    // Show every dispatchable built-in runtime even when its CLI is missing, so providers
    // such as OpenCode, Devin, and Kiro never disappear from the picker because of PATH.
    let mut out: Vec<ProviderEntry> = runtimes
        .iter()
        .filter(|r| r.detected || runtime_descriptor(&r.name).is_some_and(|desc| desc.dispatchable))
        .map(|r| {
            if let Some(cfg) = registry.providers.iter().find(|c| c.id == r.name) {
                return custom_provider_entry(cfg);
            }
            ProviderEntry {
                name: r.name.clone(),
                key_status: if !r.detected {
                    "CLI not found on PATH".into()
                } else if r.name == "ollama" {
                    "Local daemon".into()
                } else {
                    "CLI Ready".into()
                },
                storage: r.tier.clone(),
                default_model: default_model_for_provider(&r.name).into(),
                healthy: r.detected,
            }
        })
        .collect();
    // Custom API providers always appear in /providers, even when no key is configured yet.
    for cfg in &registry.providers {
        if out
            .iter()
            .any(|p| model_sync::canonical_provider_key(&p.name) == cfg.id)
        {
            continue;
        }
        out.push(custom_provider_entry(cfg));
    }
    // Configured custom agent CLIs (from agents.toml) are visible even before/without detection.
    for cfg in &registry.agents {
        if out
            .iter()
            .any(|p| model_sync::canonical_provider_key(&p.name) == cfg.id)
        {
            continue;
        }
        let detected = custom_registry::resolve_agent_binary(cfg).is_some();
        out.push(ProviderEntry {
            name: cfg.id.clone(),
            key_status: if detected {
                "CLI Ready (custom)".into()
            } else {
                format!("Custom CLI · `{}` not found on PATH", cfg.binary)
            },
            storage: format!("Custom CLI ({})", cfg.output_mode.as_str()),
            default_model: "default".into(),
            healthy: detected,
        });
    }
    out
}

pub fn default_model_for_provider(provider: &str) -> &'static str {
    runtime_descriptor(provider)
        .map(|d| d.default_model)
        .unwrap_or("default")
}

pub fn models_for_provider(provider: &str) -> Vec<&'static str> {
    if let Some(desc) = runtime_descriptor(provider)
        && !desc.fallback_models.is_empty()
    {
        return desc.fallback_models.to_vec();
    }
    match provider.to_lowercase().as_str() {
        "openrouter" => vec![
            "anthropic/claude-sonnet-4",
            "openai/gpt-5",
            "google/gemini-2.5-pro",
            "deepseek/deepseek-r1",
            "default",
        ],
        "openai" => vec!["gpt-5.4", "gpt-5", "gpt-4.1", "o3", "o4-mini", "default"],
        "anthropic" => vec![
            "claude-sonnet-4-6",
            "claude-opus-4-6",
            "claude-haiku-4-5",
            "default",
        ],
        "groq" => vec![
            "llama-3.3-70b-versatile",
            "deepseek-r1-distill-llama-70b",
            "qwen-qwq-32b",
            "default",
        ],
        "cloudflare" | "cloudflare-workers-ai" => vec![
            "@cf/black-forest-labs/flux-2-klein-4b",
            "@cf/black-forest-labs/flux-1-schnell",
            "@cf/myshell-ai/melotts",
            "@cf/openai/whisper-large-v3-turbo",
            "@cf/meta/llama-3.3-70b-instruct-fp8-fast",
        ],
        "higgsfield" => vec![
            "soul-2.0",
            "soul-id",
            "cinema-studio",
            "marketing-studio",
            "kling-motion-control",
            "nano-banana-3",
        ],
        _ => vec!["default", "fast", "reasoning"],
    }
}

/// Asynchronously sync available models using hybrid local + remote API discovery:
/// 1. Local CLI config/cache files (`~/.codex/models_cache.json`, `~/.claude/settings.json`, `~/.gemini/settings.json`, etc.)
/// 2. Direct local CLI/daemon query (`ollama /api/tags`, `opencode models`, `agy models`, `kiro-cli models`)
/// 3. Local ACP stdio handshake (`gemini --acp`, `devin acp`) & `codex app-server` `model/list`
/// 4. Remote official provider models API (6s timeout) when an API key/token exists in keychain or env
/// 5. Built-in fallback catalog merged (deduplicated, preserving order) and cached to disk
pub async fn sync_models_for_provider(provider: &str) -> Vec<String> {
    model_sync::sync_models_for_provider_live(provider).await
}

pub async fn sync_models_for_provider_with_secrets(
    provider: &str,
    secrets: Option<&dyn crate::traits::SecretStore>,
) -> Vec<String> {
    model_sync::sync_models_for_provider_with_secrets(provider, secrets).await
}

pub async fn sync_models_for_provider_report_with_secrets(
    provider: &str,
    secrets: Option<&dyn crate::traits::SecretStore>,
) -> model_sync::ModelSyncReport {
    model_sync::sync_models_for_provider_report_with_secrets(provider, secrets).await
}

/// Scan real installed local skills from `~/.gemini/antigravity-cli/skills/`, `~/.agents/skills/`,
/// and `./skills/` so `/skills`, `/create-bot`, and `$` inline picker show real skills on this PC.
pub fn scan_local_skills() -> Vec<SkillItem> {
    let mut roots: Vec<(String, PathBuf)> = Vec::new();
    if let Some(home) = dirs::home_dir() {
        roots.push((
            "antigravity/skills".into(),
            home.join(".gemini/antigravity-cli/skills"),
        ));
        roots.push(("agents/skills".into(), home.join(".agents/skills")));
        roots.push((
            "aisskills".into(),
            home.join("Documents/agent-lean/aisskills"),
        ));
    }

    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for (pack, root) in roots {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let skill_md = path.join("SKILL.md");
            if !skill_md.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if !seen.insert(name.clone()) {
                continue;
            }
            let raw = std::fs::read_to_string(&skill_md).unwrap_or_default();
            let desc = extract_skill_description(&raw)
                .unwrap_or_else(|| format!("Local skill at {}", skill_md.display()));
            let approx_tokens = (raw.len() / 4).max(40);
            out.push(SkillItem {
                name,
                pack: pack.clone(),
                tokens_on_load: approx_tokens,
                enabled: false,
                description: desc,
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Validate that a skill/cache identifier contains only `[a-zA-Z0-9._-]` and cannot traverse directories.
pub(crate) fn is_safe_path_token(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains("..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Read the raw `SKILL.md` contents for a `$skill-name` mention to inject on demand.
pub fn load_local_skill_content(skill_name: &str) -> Option<String> {
    if !is_safe_path_token(skill_name) {
        return None;
    }
    let home = dirs::home_dir()?;
    let candidates = [
        home.join(".gemini/antigravity-cli/skills")
            .join(skill_name)
            .join("SKILL.md"),
        home.join(".agents/skills")
            .join(skill_name)
            .join("SKILL.md"),
        home.join("Documents/agent-lean/aisskills")
            .join(skill_name)
            .join("SKILL.md"),
    ];
    for path in candidates {
        if path.is_file()
            && let Ok(content) = std::fs::read_to_string(path)
        {
            return Some(content);
        }
    }
    None
}

fn extract_skill_description(md: &str) -> Option<String> {
    for line in md.lines().take(25) {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("description:") {
            let clean = rest.trim().trim_matches('"').trim_matches('\'');
            if !clean.is_empty() {
                return Some(clean.chars().take(90).collect());
            }
        }
    }
    None
}

/// Warden sandbox + worktree isolation for one CLI turn.
#[derive(Debug, Clone)]
pub struct CliSandbox {
    /// Always applied as `.current_dir(..)` of the spawned process.
    pub worktree: PathBuf,
    /// Per-bot least-privilege policy (`WardenPolicySpec::for_bot`).
    pub policy: WardenPolicySpec,
    /// Legacy preference. Runtime launches always require Warden.
    pub require_warden: bool,
    pub pool_owner: String,
    workspace_identity: Option<(u64, u64, u32)>,
    /// Outbound network mode (`Dev` default vs `Strict` allowlist-only).
    pub network_mode: SandboxNetworkMode,
}

impl CliSandbox {
    /// `require_warden` defaults to `true` for all CLI turns (fail-closed).
    pub fn new(worktree: PathBuf, policy: WardenPolicySpec) -> Self {
        let require_warden = policy.requires_warden();
        Self {
            workspace_identity: Self::identity(&worktree),
            worktree,
            policy,
            require_warden,
            pool_owner: uuid::Uuid::new_v4().to_string(),
            network_mode: SandboxNetworkMode::Dev,
        }
    }

    fn identity(path: &Path) -> Option<(u64, u64, u32)> {
        use std::os::unix::fs::MetadataExt;
        path.symlink_metadata()
            .ok()
            .filter(|m| m.is_dir())
            .map(|m| (m.dev(), m.ino(), m.uid()))
    }

    fn verify_workspace(&self) -> Result<(), WardenError> {
        if self.workspace_identity.is_none()
            || Self::identity(&self.worktree) != self.workspace_identity
        {
            return Err(WardenError::SandboxUnavailable(
                "workspace was replaced or is inaccessible".into(),
            ));
        }
        Ok(())
    }

    fn for_mode(&self, requested: PermissionMode) -> (Self, PermissionMode) {
        let mut scoped = self.clone();
        if matches!(requested, PermissionMode::Plan | PermissionMode::Manual) {
            scoped.policy.write_paths.clear();
        }
        scoped.policy.run_shell &= requested == PermissionMode::FullAccess;
        let mode = if scoped.policy.write_paths.is_empty() && !scoped.policy.run_shell {
            PermissionMode::Plan
        } else if requested == PermissionMode::FullAccess && !scoped.policy.run_shell {
            PermissionMode::AutoAcceptEdits
        } else {
            requested
        };
        (scoped, mode)
    }

    /// Retained for caller compatibility. CLI dispatch always requires Warden.
    pub fn allow_unsandboxed(self, _allow: bool) -> Self {
        self
    }

    /// Set outbound network mode (`Dev` vs `Strict`).
    pub fn with_network_mode(mut self, mode: SandboxNetworkMode) -> Self {
        self.network_mode = mode;
        self
    }
}

pub const UNSANDBOXED_BANNER: &str = "[UNSANDBOXED — install warden]";

/// Per-runtime flag that selects a model. Only flags known for each CLI are emitted; empty,
/// `default` and unknown runtimes are skipped so the child process never crashes on a bad flag.
pub fn append_model_flag(rt_lower: &str, model: &str, args: &mut Vec<String>) {
    let model = model.trim();
    if model.is_empty()
        || model.eq_ignore_ascii_case("default")
        || model.eq_ignore_ascii_case("kiro-auto")
        || model.to_ascii_lowercase().ends_with("-default")
    {
        return;
    }
    let Some(flag) = runtime_descriptor(rt_lower).and_then(|d| d.model_flag) else {
        return;
    };
    args.push(flag.into());
    args.push(model.to_string());
}

/// Apply the runtime mount/env/egress profile to a Warden policy. Public wrapper for probes and
/// callers that need the exact same profile used by CLI dispatch.
pub fn apply_runtime_sandbox_profile(
    runtime: &str,
    bin_path: &Path,
    network_mode: SandboxNetworkMode,
    spec: &mut WardenPolicySpec,
) {
    apply_runtime_profile(
        &runtime.trim().to_ascii_lowercase(),
        bin_path,
        network_mode,
        spec,
    );
}

/// Network hosts, env vars and config dirs each CLI needs to reach its own login/API.
fn apply_runtime_profile(
    rt_lower: &str,
    bin_path: &Path,
    network_mode: SandboxNetworkMode,
    spec: &mut WardenPolicySpec,
) {
    let desc = runtime_descriptor(rt_lower);
    let (hosts, env, home_dirs): (&[&str], &[&str], &[&str]) = desc
        .map(|d| (d.allow_hosts, d.allow_env, d.home_dirs))
        .unwrap_or((&[], &[], &[]));
    let custom_agent = custom_registry::custom_agent_config(rt_lower);
    let (extra_hosts, extra_env): (&[&str], &[&str]) = if desc.is_some_and(|d| d.id == "opencode") {
        opencode_provider_scope_from_command(&spec.command)
    } else {
        (&[], &[])
    };
    for h in hosts.iter().chain(extra_hosts.iter()) {
        if !spec.allow_hosts.iter().any(|x| x == h) {
            spec.allow_hosts.push((*h).into());
        }
    }
    if network_mode == SandboxNetworkMode::Dev {
        for h in DEV_NETWORK_ALLOW_HOSTS {
            if !spec.allow_hosts.iter().any(|x| x == h) {
                spec.allow_hosts.push((*h).into());
            }
        }
    }
    for e in [
        "LANG",
        "LC_ALL",
        "USER",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_CACHE_HOME",
        "XDG_STATE_HOME",
        "NO_COLOR",
        "NO_PROXY",
        "no_proxy",
        "SSL_CERT_FILE",
        "SSL_CERT_DIR",
        "NODE_EXTRA_CA_CERTS",
    ]
    .iter()
    .chain(env.iter())
    .chain(extra_env.iter())
    {
        if !spec.allow_env.iter().any(|x| x == e) {
            spec.allow_env.push((*e).into());
        }
    }

    let home = dirs::home_dir();

    // Cache static runtime mount profiles per `(runtime, bin_path, PATH)` so per-turn launches don't
    // repeatedly probe PATH and resolve executable mounts, while a PATH
    // change immediately misses the cache instead of reusing stale interpreter mounts.
    let path_env = std::env::var("PATH").unwrap_or_default();
    let cache_key = runtime_mount_cache_key(rt_lower, bin_path, &path_env);
    let static_readable = if let Ok(cache) = RUNTIME_READ_MOUNTS_CACHE.read()
        && let Some(cached) = cache.get(&cache_key)
        && cached.at.elapsed() < MOUNT_RESOLUTION_TTL
    {
        cached.paths.clone()
    } else {
        // Keep the system paths needed by the loader and TLS stack.
        let mut readable: Vec<PathBuf> = [
            "/bin",
            "/sbin",
            "/etc/ssl/certs",
            "/etc/ca-certificates",
            "/etc/resolv.conf",
            "/etc/hosts",
            "/etc/nsswitch.conf",
        ]
        .into_iter()
        .filter_map(|raw| {
            let p = Path::new(raw);
            p.exists().then(|| canonicalize_mount_path(p)).flatten()
        })
        .collect();

        // PATH may refer to a different account's installation. A binary does not
        // authorize its parent directories. Include its own npm package for JS entrypoints.
        for target in std::iter::once(bin_path.to_owned()).chain(
            ["node", "bun", "python3"]
                .into_iter()
                .filter_map(find_in_path),
        ) {
            if let Ok(resolved) = target.canonicalize()
                && resolved.is_file()
            {
                // Versioned Python installations need both the python3 symlink and
                // their standard library. Never mount the tool manager or its parent.
                if let Some(bin) = resolved.parent().filter(|p| p.ends_with("bin"))
                    && let Some(prefix) = bin.parent()
                    && prefix
                        .parent()
                        .is_some_and(|p| p.ends_with("mise/installs/python"))
                    && resolved
                        .file_name()
                        .is_some_and(|n| n.as_encoded_bytes().starts_with(b"python3"))
                    && prefix.join("lib").canonicalize().ok() == Some(prefix.join("lib"))
                {
                    readable.extend([bin.to_owned(), prefix.join("lib")]);
                    continue;
                }
                let package = resolved.ancestors().skip(1).find(|p| {
                    p.parent().is_some_and(|parent| {
                        parent.ends_with("node_modules")
                            || (parent
                                .file_name()
                                .is_some_and(|n| n.as_encoded_bytes().starts_with(b"@"))
                                && parent
                                    .parent()
                                    .is_some_and(|root| root.ends_with("node_modules")))
                    }) && p.join("package.json").is_file()
                });
                readable.push(package.unwrap_or(&resolved).to_owned());
            }
        }

        let mut deduped = Vec::with_capacity(readable.len());
        for p in readable {
            if !deduped.contains(&p) {
                deduped.push(p);
            }
        }
        if let Ok(mut cache) = RUNTIME_READ_MOUNTS_CACHE.write() {
            if cache.len() >= MAX_RUNTIME_MOUNT_CACHE_ENTRIES {
                cache.clear();
            }
            cache.insert(
                cache_key,
                CachedRuntimeReadMounts {
                    paths: deduped.clone(),
                    at: Instant::now(),
                },
            );
        }
        deduped
    };

    for clean in static_readable {
        if (!clean.exists() || canonicalize_mount_path(&clean).as_ref() == Some(&clean))
            && !spec.read_paths.contains(&clean)
        {
            spec.read_paths.push(clean);
        }
    }
    if let Some(cfg) = &custom_agent {
        for h in custom_registry::custom_agent_allow_hosts(cfg) {
            if !spec.allow_hosts.contains(&h) {
                spec.allow_hosts.push(h);
            }
        }
        for dir in &cfg.config_dirs {
            let path = custom_registry::resolve_config_dir(dir);
            if launch_state::custom_config_allowed(&cfg.id, &path)
                && path.is_dir()
                && path.canonicalize().ok().as_ref() == Some(&path)
                && !spec.read_paths.contains(&path)
            {
                spec.read_paths.push(path);
            }
        }
    } else if let Some(home) = home {
        for rel in home_dirs {
            if rel.starts_with(".cache/")
                || rel.starts_with(".local/state/")
                || rel.ends_with("/log")
                || rel.ends_with("/logs")
            {
                continue;
            }
            let path = home.join(rel);
            if path.canonicalize().ok().as_ref() == Some(&path) && !spec.read_paths.contains(&path)
            {
                spec.read_paths.push(path);
            }
        }
    }
    // Note: Never bind-mount `/run/user/<uid>/bus` or pass `DBUS_SESSION_BUS_ADDRESS` into bwrap;
    // exposing the host D-Bus session bus allows arbitrary host command execution via systemd user units.
}

/// Scope `opencode` egress hosts & API keys strictly to the active provider/model prefix
/// parsed from `-m <provider/model>` in `spec.command`.
fn opencode_provider_scope_from_command(
    command: &[String],
) -> (&'static [&'static str], &'static [&'static str]) {
    let mut model: Option<&str> = None;
    let mut iter = command.iter();
    while let Some(arg) = iter.next() {
        if arg == "-m" || arg == "--model" {
            model = iter.next().map(String::as_str);
            break;
        }
        if let Some(rest) = arg.strip_prefix("--model=") {
            model = Some(rest);
            break;
        }
    }
    let Some(m) = model.map(|s| s.trim().to_ascii_lowercase()) else {
        // When no `-m` flag was passed (e.g. `opencode-default`), allow the common multi-provider
        // endpoints so `opencode` using `auth.json` isn't stranded with an empty scope (W-13).
        return (
            &[
                "api.anthropic.com",
                "api.openai.com",
                "openrouter.ai",
                "generativelanguage.googleapis.com",
            ],
            &[],
        );
    };
    let prefix = m.split('/').next().unwrap_or("");
    match prefix {
        "anthropic" => (
            &["api.anthropic.com", "claude.ai", "console.anthropic.com"],
            &["ANTHROPIC_API_KEY", "ANTHROPIC_BASE_URL"],
        ),
        "openai" => (
            &["api.openai.com", "chatgpt.com", "auth.openai.com"],
            &["OPENAI_API_KEY", "OPENAI_BASE_URL"],
        ),
        "openrouter" => (&["openrouter.ai"], &["OPENROUTER_API_KEY"]),
        "google" | "gemini" | "google-vertex" | "vertex" => (
            &[
                "generativelanguage.googleapis.com",
                "oauth2.googleapis.com",
                "aiplatform.googleapis.com",
            ],
            &["GEMINI_API_KEY", "GOOGLE_API_KEY", "GOOGLE_CLOUD_PROJECT"],
        ),
        "groq" => (&["api.groq.com"], &["GROQ_API_KEY"]),
        "deepseek" => (&["api.deepseek.com"], &["DEEPSEEK_API_KEY"]),
        "xai" | "grok" => (&["api.x.ai"], &["XAI_API_KEY"]),
        "mistral" => (&["api.mistral.ai"], &["MISTRAL_API_KEY"]),
        "together" | "togetherai" => (&["api.together.xyz"], &["TOGETHER_API_KEY"]),
        "fireworks" | "fireworks-ai" => (&["api.fireworks.ai"], &["FIREWORKS_API_KEY"]),
        "cerebras" => (&["api.cerebras.ai"], &["CEREBRAS_API_KEY"]),
        "moonshot" | "kimi" => (
            &["api.moonshot.cn", "api.moonshot.ai"],
            &["MOONSHOT_API_KEY"],
        ),
        "zhipu" | "zai" | "glm" => (&["open.bigmodel.cn", "api.z.ai"], &["ZHIPU_API_KEY"]),
        "azure" => (
            &["models.inference.ai.azure.com"],
            &["AZURE_OPENAI_API_KEY"],
        ),
        "amazon-bedrock" | "bedrock" => (
            &[],
            bedrock_env_allowlist(long_lived_aws_credentials_opted_in()),
        ),
        "ollama" | "lmstudio" => (&[], &[]),
        "github-copilot" | "copilot" => (&["api.githubcopilot.com"], &[]),
        _ if m.starts_with("claude") => (
            &["api.anthropic.com", "claude.ai", "console.anthropic.com"],
            &["ANTHROPIC_API_KEY", "ANTHROPIC_BASE_URL"],
        ),
        _ if m.starts_with("gpt")
            || m.starts_with("o1")
            || m.starts_with("o3")
            || m.starts_with("o4") =>
        {
            (
                &["api.openai.com", "chatgpt.com", "auth.openai.com"],
                &["OPENAI_API_KEY", "OPENAI_BASE_URL"],
            )
        }
        _ if m.starts_with("gemini") => (
            &["generativelanguage.googleapis.com", "oauth2.googleapis.com"],
            &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
        ),
        _ => (&[], &[]),
    }
}

const BEDROCK_SHORT_LIVED_ENV: &[&str] = &[
    "AWS_REGION",
    "AWS_DEFAULT_REGION",
    "AWS_SESSION_TOKEN",
    "AWS_PROFILE",
    "AWS_DEFAULT_PROFILE",
    "AWS_WEB_IDENTITY_TOKEN_FILE",
    "AWS_ROLE_ARN",
    "AWS_ROLE_SESSION_NAME",
    "AWS_CONTAINER_CREDENTIALS_RELATIVE_URI",
    "AWS_CONTAINER_CREDENTIALS_FULL_URI",
    "AWS_CONTAINER_AUTHORIZATION_TOKEN_FILE",
];

const BEDROCK_LONG_LIVED_ENV: &[&str] = &[
    "AWS_ACCESS_KEY_ID",
    "AWS_SECRET_ACCESS_KEY",
    "AWS_REGION",
    "AWS_DEFAULT_REGION",
    "AWS_SESSION_TOKEN",
    "AWS_PROFILE",
    "AWS_DEFAULT_PROFILE",
    "AWS_WEB_IDENTITY_TOKEN_FILE",
    "AWS_ROLE_ARN",
    "AWS_ROLE_SESSION_NAME",
    "AWS_CONTAINER_CREDENTIALS_RELATIVE_URI",
    "AWS_CONTAINER_CREDENTIALS_FULL_URI",
    "AWS_CONTAINER_AUTHORIZATION_TOKEN_FILE",
];

/// Long-lived AWS keys are excluded from sandboxed CLIs by default. Users can
/// explicitly opt in for Bedrock when they cannot use short-lived credentials.
fn long_lived_aws_credentials_opted_in() -> bool {
    [
        "QUEL_ALLOW_LONG_LIVED_AWS_CREDENTIALS",
        "QUEL_ALLOW_LONG_LIVED_AWS_CREDS",
    ]
    .iter()
    .any(|name| {
        std::env::var(name).is_ok_and(|v| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
    })
}

fn bedrock_env_allowlist(allow_long_lived: bool) -> &'static [&'static str] {
    if allow_long_lived {
        BEDROCK_LONG_LIVED_ENV
    } else {
        BEDROCK_SHORT_LIVED_ENV
    }
}

/// Keep the private state alive through child exit, including cancellation.
pub struct LaunchCommand {
    command: Command,
    _state: LaunchState,
}
impl std::ops::Deref for LaunchCommand {
    type Target = Command;
    fn deref(&self) -> &Command {
        &self.command
    }
}
impl std::ops::DerefMut for LaunchCommand {
    fn deref_mut(&mut self) -> &mut Command {
        &mut self.command
    }
}
pub fn build_launch_command(
    runtime_lower: &str,
    bin_path: &Path,
    args: &[String],
    sandbox: &CliSandbox,
    runner: Option<&WardenRunner>,
    run_id: &str,
) -> Result<(LaunchCommand, Option<PathBuf>), WardenError> {
    build_launch_command_with_masks(runtime_lower, bin_path, args, sandbox, runner, run_id, None)
}

/// Build the launch command using secret masks collected asynchronously by the caller (`Some`)
/// so the Tokio thread never re-scans the worktree synchronously. Direct synchronous callers pass
/// `None` to preserve the standalone behavior.
#[allow(clippy::too_many_arguments)]
pub fn build_launch_command_with_masks(
    runtime_lower: &str,
    bin_path: &Path,
    args: &[String],
    sandbox: &CliSandbox,
    runner: Option<&WardenRunner>,
    run_id: &str,
    precollected_masks: Option<&[PathBuf]>,
) -> Result<(LaunchCommand, Option<PathBuf>), WardenError> {
    let effective_cwd =
        std::fs::canonicalize(&sandbox.worktree).unwrap_or_else(|_| sandbox.worktree.clone());
    let runner = runner.ok_or_else(|| WardenError::SandboxUnavailable("Warden required".into()))?;
    let state = LaunchState::new(runtime_lower)?;
    let mut args = args.to_vec();
    if matches!(runtime_lower, "cline" | "crush") {
        args.splice(
            0..0,
            [
                "--data-dir".into(),
                state.path().to_string_lossy().into_owned(),
            ],
        );
    }
    let (mut cmd, policy_path) = {
        let real_bin = std::fs::canonicalize(bin_path).unwrap_or_else(|_| bin_path.to_path_buf());
        let mut spec = sandbox.policy.clone();
        spec.mask_secrets = true;
        // Use masks already collected off the Tokio reactor; only scan synchronously when this
        // legacy entry point is called directly without pre-collected masks.
        let masks = match precollected_masks {
            Some(masks) => masks.to_vec(),
            None => {
                let mut collected = Vec::new();
                for mask in WardenRunner::collect_worktree_secret_masks(&effective_cwd) {
                    if !collected.contains(&mask) {
                        collected.push(mask);
                    }
                }
                for wt in &sandbox.policy.write_paths {
                    for mask in WardenRunner::collect_worktree_secret_masks(wt) {
                        if !collected.contains(&mask) {
                            collected.push(mask);
                        }
                    }
                }
                collected
            }
        };
        for mask in masks {
            if !spec.mask_paths.contains(&mask) {
                spec.mask_paths.push(mask);
            }
        }
        // Protect `.quel/abilities` inside writable worktrees so a prompt-injected agent
        // cannot poison project abilities/guardrails (N2).
        for root in std::iter::once(&effective_cwd).chain(sandbox.policy.write_paths.iter()) {
            let abilities_dir = root.join(".quel").join("abilities");
            if abilities_dir.exists()
                && let Some(clean) = canonicalize_mount_path(&abilities_dir)
                && !spec.mask_paths.contains(&clean)
            {
                spec.mask_paths.push(clean);
            }
        }
        spec.command = std::iter::once(real_bin.to_string_lossy().into_owned())
            .chain(args.iter().cloned())
            .collect();
        apply_runtime_profile(runtime_lower, &real_bin, sandbox.network_mode, &mut spec);
        for key in [
            "CARGO_BUILD_JOBS",
            "RAYON_NUM_THREADS",
            "GOMAXPROCS",
            "OMP_NUM_THREADS",
            "UV_CONCURRENT_INSTALLS",
            "MAKEFLAGS",
            "NODE_OPTIONS",
            "MALLOC_ARENA_MAX",
            "GOGC",
            "OPENCODE_DISABLE_LSP_DOWNLOAD",
            "OPENCODE_DISABLE_LSP",
        ] {
            if !spec.allow_env.iter().any(|e| e == key) {
                spec.allow_env.push(key.to_string());
            }
        }
        state.finish(sandbox, &mut spec, runtime_lower)?;
        runner.build_run_command_presanitized(run_id, &mut spec)?
    };
    cmd.current_dir(&effective_cwd);
    state.configure(&mut cmd, runtime_lower, &sandbox.policy);
    cmd.env("NO_PROXY", "127.0.0.1,localhost,::1")
        .env("no_proxy", "127.0.0.1,localhost,::1");
    apply_protective_child_env(&mut cmd);
    // Lower CPU + I/O priority of agent/build processes on Linux (inherited by grandchildren).
    #[cfg(target_os = "linux")]
    unsafe {
        cmd.pre_exec(|| {
            let _ = libc::setpriority(libc::PRIO_PROCESS, 0, 10);
            let _ = libc::syscall(
                libc::SYS_ioprio_set,
                1 as libc::c_long,
                0 as libc::c_long,
                (3u32 << 13) as libc::c_long,
            );
            Ok(())
        });
    }
    Ok((
        LaunchCommand {
            command: cmd,
            _state: state,
        },
        Some(policy_path),
    ))
}

/// Expose the host `BuildGateDaemon` Unix socket and `$PATH` build shims inside a Warden policy
/// when both are present, so both standalone and pooled CLI agents share the same admission gate.
pub(crate) fn apply_build_gate_to_warden_spec(spec: &mut WardenPolicySpec) {
    let build_gate_sock = build_gate::default_build_gate_socket_path();
    let build_shim_dir = build_gate::default_build_shim_dir();
    apply_build_gate_to_warden_spec_with_paths(spec, &build_gate_sock, &build_shim_dir);
}

pub(crate) fn apply_build_gate_to_warden_spec_with_paths(
    spec: &mut WardenPolicySpec,
    build_gate_sock: &Path,
    build_shim_dir: &Path,
) {
    if !(build_gate_sock.exists() && build_shim_dir.is_dir()) {
        return;
    }
    if let Some(clean_shim) = canonicalize_mount_path(build_shim_dir)
        && !spec.read_paths.contains(&clean_shim)
    {
        spec.read_paths.push(clean_shim);
    }
    if let Ok(target) = std::fs::read_link(build_shim_dir.join("cargo"))
        && let Some(parent) = target.parent()
        && let Some(clean_bin_dir) = canonicalize_mount_path(parent)
        && !spec.read_paths.contains(&clean_bin_dir)
    {
        spec.read_paths.push(clean_bin_dir);
    }
    if let Some(clean_sock) = canonicalize_mount_path(build_gate_sock) {
        if !spec.read_paths.contains(&clean_sock) {
            spec.read_paths.push(clean_sock.clone());
        }
        if !spec.write_paths.contains(&clean_sock) {
            spec.write_paths.push(clean_sock);
        }
    }
    for key in [
        build_gate::BUILD_GATE_SOCK_ENV,
        build_gate::BUILD_GATE_SHIM_DIR_ENV,
    ] {
        if !spec.allow_env.iter().any(|e| e == key) {
            spec.allow_env.push(key.to_string());
        }
    }
}

/// Pass `BuildGateDaemon` environment variables and prepend the shim directory to `PATH`
/// for both standalone and pooled CLI agent processes when active.
pub(crate) fn apply_build_gate_to_command(cmd: &mut Command) {
    let build_gate_sock = build_gate::default_build_gate_socket_path();
    let build_shim_dir = build_gate::default_build_shim_dir();
    apply_build_gate_to_command_with_paths(cmd, &build_gate_sock, &build_shim_dir);
}

pub(crate) fn apply_build_gate_to_command_with_paths(
    cmd: &mut Command,
    build_gate_sock: &Path,
    build_shim_dir: &Path,
) {
    if !(build_gate_sock.exists() && build_shim_dir.is_dir()) {
        return;
    }
    cmd.env(build_gate::BUILD_GATE_SOCK_ENV, build_gate_sock)
        .env(build_gate::BUILD_GATE_SHIM_DIR_ENV, build_shim_dir);
    let current_path = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![build_shim_dir.to_path_buf()];
    for p in std::env::split_paths(&current_path) {
        if !paths.contains(&p) {
            paths.push(p);
        }
    }
    if let Ok(joined) = std::env::join_paths(paths) {
        cmd.env("PATH", joined);
    }
}

/// Dispatch a real live turn to the bot's CLI runtime, isolated in `worktree` and (when available)
/// the per-bot `warden_policy`, streaming stdout into `TurnEvent::Delta`.
#[allow(clippy::too_many_arguments)]
pub async fn dispatch_cli_turn(
    runtime: &str,
    model: &str,
    effort: &str,
    system_prompt: &str,
    user_prompt: &str,
    worktree: PathBuf,
    warden_policy: WardenPolicySpec,
    tx: mpsc::Sender<TurnEvent>,
) -> Result<String> {
    dispatch_cli_turn_with_mode(
        runtime,
        model,
        effort,
        system_prompt,
        user_prompt,
        &CliSandbox::new(worktree, warden_policy),
        PermissionMode::AutoAcceptEdits,
        tx,
        CancellationToken::new(),
    )
    .await
}

/// Dispatch a real live CLI turn with explicit `PermissionMode` (`plan`, `approve-edits`, `auto`, `full`)
/// translated into each CLI's native permission flags, always inside `sandbox.worktree`.
#[allow(clippy::too_many_arguments)]
pub async fn dispatch_cli_turn_with_mode(
    runtime: &str,
    model: &str,
    effort: &str,
    system_prompt: &str,
    user_prompt: &str,
    sandbox: &CliSandbox,
    permission_mode: PermissionMode,
    tx: mpsc::Sender<TurnEvent>,
    cancel: CancellationToken,
) -> Result<String> {
    dispatch_cli_turn_with_runner(
        &WardenRunner::default_runner(),
        runtime,
        model,
        effort,
        system_prompt,
        user_prompt,
        sandbox,
        permission_mode,
        tx,
        cancel,
    )
    .await
}

/// Dispatch a CLI turn with an optional saved session ID (`--session` / `--resume`).
#[allow(clippy::too_many_arguments)]
pub async fn dispatch_cli_turn_with_mode_and_session(
    runtime: &str,
    model: &str,
    effort: &str,
    system_prompt: &str,
    user_prompt: &str,
    sandbox: &CliSandbox,
    permission_mode: PermissionMode,
    resume_session: Option<&str>,
    tx: mpsc::Sender<TurnEvent>,
    cancel: CancellationToken,
) -> Result<String> {
    dispatch_cli_turn_with_runner_and_session(
        &WardenRunner::default_runner(),
        runtime,
        model,
        effort,
        system_prompt,
        user_prompt,
        sandbox,
        permission_mode,
        resume_session,
        tx,
        cancel,
    )
    .await
}

/// Same as [`dispatch_cli_turn_with_mode`] with an injectable [`WardenRunner`] (used by tests).
#[allow(clippy::too_many_arguments)]
pub async fn dispatch_cli_turn_with_runner(
    runner: &WardenRunner,
    runtime: &str,
    model: &str,
    effort: &str,
    system_prompt: &str,
    user_prompt: &str,
    sandbox: &CliSandbox,
    permission_mode: PermissionMode,
    tx: mpsc::Sender<TurnEvent>,
    cancel: CancellationToken,
) -> Result<String> {
    dispatch_cli_turn_with_runner_and_session(
        runner,
        runtime,
        model,
        effort,
        system_prompt,
        user_prompt,
        sandbox,
        permission_mode,
        None,
        tx,
        cancel,
    )
    .await
}

/// Dispatch with a saved session ID, retrying once without it when the CLI reports an
/// unknown/expired session.
#[allow(clippy::too_many_arguments)]
pub async fn dispatch_cli_turn_with_runner_and_session(
    runner: &WardenRunner,
    runtime: &str,
    model: &str,
    effort: &str,
    system_prompt: &str,
    user_prompt: &str,
    sandbox: &CliSandbox,
    permission_mode: PermissionMode,
    resume_session: Option<&str>,
    tx: mpsc::Sender<TurnEvent>,
    cancel: CancellationToken,
) -> Result<String> {
    let (mut scoped, permission_mode) = sandbox.for_mode(permission_mode);
    scoped
        .pool_owner
        .push_str(&format!(":{permission_mode:?}:{model}"));
    let sandbox = &scoped;
    // Shared Warden-sandboxed daemon pool for ACP and OpenAI-compatible CLI runtimes.
    // The opencode branch stays separate below so its existing behavior is unchanged.
    if !runtime.trim().eq_ignore_ascii_case("opencode")
        && pool::daemon_pool_enabled()
        && let Some(protocol) = pool::DaemonProtocol::for_runtime(runtime.trim())
    {
        let resume = resume_session
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string);
        let outcome = match protocol {
            pool::DaemonProtocol::AcpJsonRpc => {
                pool::dispatch_acp_pooled_with_permission(
                    pool::global_workspace_pool(),
                    runner,
                    runtime,
                    model,
                    effort,
                    system_prompt,
                    user_prompt,
                    sandbox,
                    permission_mode,
                    resume.as_deref(),
                    tx.clone(),
                    cancel.clone(),
                )
                .await
            }
            pool::DaemonProtocol::OpenAiCompatHttp => {
                pool::dispatch_openai_compat_pooled_with_pool(
                    pool::global_workspace_pool(),
                    runner,
                    runtime,
                    model,
                    system_prompt,
                    user_prompt,
                    sandbox,
                    tx.clone(),
                    cancel.clone(),
                )
                .await
            }
            pool::DaemonProtocol::OpenCodeHttpSse => Ok(pool::PoolDispatchOutcome::Unavailable(
                "OpenCode HTTP/SSE uses its own pool branch".to_string(),
            )),
        };
        match outcome {
            Ok(pool::PoolDispatchOutcome::Done(text)) => return Ok(text),
            Ok(pool::PoolDispatchOutcome::Unavailable(_reason)) => {
                // Fall back silently: stderr writes corrupt the interactive TUI screen.
            }
            Err(err) => return Err(err),
        }
    }

    // Shared Warden-sandboxed `opencode serve` daemon pool: N concurrent agents share 1 Bun daemon.
    if runtime.trim().eq_ignore_ascii_case("opencode") && opencode_pool::pool_enabled() {
        let resume = resume_session
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string);
        let had_resume = resume.is_some();
        let attempt = |sid: Option<String>, tx: mpsc::Sender<TurnEvent>| {
            let cancel = cancel.clone();
            let sandbox = sandbox.clone();
            async move {
                opencode_pool::dispatch_opencode_pooled(
                    runner,
                    runtime,
                    model,
                    effort,
                    system_prompt,
                    user_prompt,
                    &sandbox,
                    permission_mode,
                    sid.as_deref(),
                    tx,
                    cancel,
                )
                .await
            }
        };
        let first = attempt(resume.clone(), tx.clone()).await;
        let outcome = match first {
            Err(err) if had_resume && is_expired_session_error(&err.to_string()) => {
                let _ = tx.send(TurnEvent::SessionId(String::new())).await;
                attempt(None, tx.clone()).await
            }
            other => other,
        };
        match outcome {
            Ok(pool::PoolDispatchOutcome::Done(text)) => return Ok(text),
            Ok(pool::PoolDispatchOutcome::Unavailable(_reason)) => {
                // Fall back silently: stderr writes corrupt the interactive TUI screen.
            }
            Err(err) => return Err(err),
        }
    }

    let resume = resume_session.map(str::to_string);
    let tx_for_attempt = tx.clone();
    retry_expired_session(resume, &tx, move |sid| {
        let tx = tx_for_attempt.clone();
        let cancel = cancel.clone();
        async move {
            dispatch_cli_turn_once(
                runner,
                runtime,
                model,
                effort,
                system_prompt,
                user_prompt,
                sandbox,
                permission_mode,
                sid.as_deref(),
                tx,
                cancel,
            )
            .await
        }
    })
    .await
}

/// Retry once without a session when a resumed turn reports an unknown/expired session.
async fn retry_expired_session<F, Fut>(
    resume: Option<String>,
    tx: &mpsc::Sender<TurnEvent>,
    mut attempt: F,
) -> Result<String>
where
    F: FnMut(Option<String>) -> Fut,
    Fut: std::future::Future<Output = Result<String>>,
{
    let resume = resume.filter(|s| !s.trim().is_empty());
    let had_resume = resume.is_some();
    let first = attempt(resume).await;
    match first {
        Err(err) if had_resume && is_expired_session_error(&err.to_string()) => {
            let _ = tx.send(TurnEvent::SessionId(String::new())).await;
            attempt(None).await
        }
        other => other,
    }
}

#[allow(clippy::too_many_arguments)]
async fn dispatch_cli_turn_once(
    runner: &WardenRunner,
    runtime: &str,
    model: &str,
    effort: &str,
    system_prompt: &str,
    user_prompt: &str,
    sandbox: &CliSandbox,
    permission_mode: PermissionMode,
    resume_session: Option<&str>,
    tx: mpsc::Sender<TurnEvent>,
    cancel: CancellationToken,
) -> Result<String> {
    let canonical_cwd =
        std::fs::canonicalize(&sandbox.worktree).unwrap_or_else(|_| sandbox.worktree.clone());
    let cwd = canonical_cwd.as_path();
    if cancel.is_cancelled() {
        let _ = tx
            .send(TurnEvent::Cancelled {
                partial_text: String::new(),
            })
            .await;
        return Ok(String::new());
    }
    let combined_prompt = if system_prompt.trim().is_empty() {
        user_prompt.to_string()
    } else {
        format!(
            "System instructions:\n{system_prompt}\n\nReasoning effort: {effort}\n\nUser request:\n{user_prompt}"
        )
    };

    let rt_lower = runtime.trim().to_lowercase();
    let Some(desc) = runtime_descriptor(&rt_lower).filter(|d| d.dispatchable) else {
        anyhow::bail!("Unsupported CLI runtime `{rt_lower}`");
    };
    // ACP can reject individual tool requests. Falling back to a plain CLI
    // without a native plan mode would discard that enforcement.
    if !sandbox.policy.run_shell
        && sandbox.policy.write_paths.is_empty()
        && desc.id != "opencode"
        && !matches!(
            desc.permission_style,
            PermissionFlagStyle::Claude
                | PermissionFlagStyle::Gemini
                | PermissionFlagStyle::Agy
                | PermissionFlagStyle::Cline
        )
    {
        anyhow::bail!(
            "Unsupported read-only CLI turn for `{rt_lower}`: requires a planning adapter or ACP permission checks"
        );
    }
    let json_stream_mode = desc.stream_mode == StreamMode::JsonLines;
    let bins = desc.binaries;
    let custom_agent = custom_registry::custom_agent_config(&rt_lower);
    let mut args: Vec<String>;
    if let Some(cfg) = &custom_agent {
        let launch_cwd = cwd;
        args = custom_registry::expand_agent_launch_args(
            cfg,
            &combined_prompt,
            model,
            launch_cwd,
            resume_session,
        );
    } else {
        args = desc.base_args.iter().map(|s| (*s).into()).collect();
        let prompt_as_flag = desc.prompt_delivery == PromptDelivery::FlagP;
        append_model_flag(&rt_lower, model, &mut args);

        // Apply native CLI permission flags for the chosen PermissionMode (plan / approve-edits / auto / full)
        append_permission_flags(&rt_lower, permission_mode, Some(cwd), &mut args);

        let read_only_turn = sandbox.policy.write_paths.is_empty() && !sandbox.policy.run_shell;
        if rt_lower == "cline" && read_only_turn {
            // Cline's default yolo mode adds a background-agent prompt that loops on
            // `submit_and_exit`; plan mode keeps read-only turns interactive and read-only.
            args.retain(|a| a != "--act");
            if !args.iter().any(|a| a == "--plan") {
                args.push("--plan".into());
            }
        }
        if read_only_turn && rt_lower == "opencode" {
            args.extend(["--agent".into(), "plan".into()]);
        }
        if read_only_turn && rt_lower == "claude" {
            args.push("--no-session-persistence".into());
        }
        if rt_lower == "qwen"
            && !args.iter().any(|a| a == "--auth-type")
            && let Some(home) = dirs::home_dir()
        {
            let qwen_dir = home.join(".qwen");
            let mut auth = None;
            if let Ok(raw) = std::fs::read_to_string(qwen_dir.join("settings.json"))
                && let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
                && let Some(selected) = v
                    .pointer("/security/auth/selectedType")
                    .and_then(|x| x.as_str())
                    .map(str::trim)
                    .filter(|x| !x.is_empty())
            {
                auth = Some(selected.to_string());
            }
            if auth.is_none() && qwen_dir.join("subscription_credentials.json").is_file() {
                auth = Some("qwen-subscription".to_string());
            }
            if let Some(auth) = auth {
                args.push("--auth-type".into());
                args.push(auth);
            }
        }

        if let Some(session_id) = resume_session.filter(|s| !s.trim().is_empty()) {
            match rt_lower.as_str() {
                "opencode" => {
                    args.push("--session".into());
                    args.push(session_id.trim().to_string());
                }
                "claude" => {
                    args.push("--resume".into());
                    args.push(session_id.trim().to_string());
                }
                _ => {}
            }
        }

        if prompt_as_flag {
            args.push("-p".into());
            args.push(combined_prompt);
        } else {
            args.push("--".into());
            args.push(combined_prompt);
        }
    }

    // Sandbox decision: never claim isolation we do not have.
    runner.preflight().await?;
    let bin_path = if let Some(cfg) = &custom_agent {
        custom_registry::resolve_agent_binary(cfg)
    } else {
        None
    }
    .or_else(|| bins.iter().find_map(|b| find_in_path(b)))
    .ok_or_else(|| anyhow::anyhow!("`{runtime}` is not installed on PATH"))?;

    let run_id = format!("turn-{}", uuid::Uuid::new_v4());
    // Collect secret masks off the Tokio reactor once, then pass them directly to the launcher.
    let mut precollected_masks = Vec::new();
    {
        let mut scan_dirs: Vec<PathBuf> = Vec::new();
        for dir in
            std::iter::once(canonical_cwd.clone()).chain(sandbox.policy.write_paths.iter().cloned())
        {
            if !scan_dirs.contains(&dir) {
                scan_dirs.push(dir);
            }
        }
        for dir in scan_dirs {
            for mask in WardenRunner::collect_worktree_secret_masks_async(dir).await {
                if !precollected_masks.contains(&mask) {
                    precollected_masks.push(mask);
                }
            }
        }
    }
    let git_hook_guard = GitHookSnapshot::capture(&canonical_cwd);
    let (mut cmd, policy_path) = build_launch_command_with_masks(
        &rt_lower,
        &bin_path,
        &args,
        sandbox,
        Some(runner),
        &run_id,
        Some(&precollected_masks),
    )?;
    // Non-ACP CLI turns must always close stdin (`Stdio::null()`): leaving stdin piped causes
    // `claude -p`, `gemini -p`, `codex exec`, and `devin -p` to deadlock waiting for stdin EOF.
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    cmd.process_group(0);

    let spawned = cmd.spawn();
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) => {
            {
                runner.invalidate_preflight_cache();
            }
            if let Some(p) = &policy_path {
                let _ = std::fs::remove_file(p);
            }
            return Err(e.into());
        }
    };
    let _policy_guard = PolicyFileGuard(policy_path);
    let spawned_pid = child.id();
    let mut group_guard = ProcessGroupGuard(spawned_pid);
    let _memory_guard = spawned_pid.map(|pid| {
        crate::runtime::memory_governor::AgentMemoryGuard::start(
            pid,
            &rt_lower,
            crate::runtime::memory_governor::AgentKind::CliProcess,
        )
    });
    if let Some(pid) = spawned_pid {
        let _ = tx.send(TurnEvent::Spawned { pid }).await;
    }
    let mut child_stdin = child.stdin.take();

    let dir_label = cwd
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "workspace".into());
    let short_model = strip_runtime_prefix(runtime, model);
    let launch_summary = match (short_model.is_empty(), dir_label.is_empty()) {
        (true, _) => dir_label.clone(),
        (false, true) => short_model.to_string(),
        (false, false) => format!("{short_model} in {dir_label}"),
    };
    let _ = tx
        .send(TurnEvent::ToolStarted {
            name: runtime.to_string(),
            summary: launch_summary,
        })
        .await;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow::anyhow!("`{runtime}` child stdout pipe unavailable after spawn"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| anyhow::anyhow!("`{runtime}` child stderr pipe unavailable after spawn"))?;

    // Drain stderr concurrently so verbose CLIs (>64 KiB stderr) never deadlock the pipe,
    // and emit structured `WardenEgressBlocked` events when Warden blocks an outbound host.
    let tx_stderr = tx.clone();
    let stderr_task = tokio::spawn(async move {
        let mut err_lines = BufReader::new(stderr).lines();
        let mut err_buf = String::new();
        let mut seen_blocked_hosts = std::collections::HashSet::new();
        while let Ok(Some(line)) = err_lines.next_line().await {
            if let Some(host) = parse_warden_egress_blocked_line(&line)
                && seen_blocked_hosts.insert(host.clone())
            {
                let _ = tx_stderr
                    .send(TurnEvent::WardenEgressBlocked { host })
                    .await;
            }
            err_buf.push_str(&line);
            err_buf.push('\n');
        }
        err_buf
    });

    let mut full_text = String::new();
    let mut last_json_error: Option<String> = None;
    let mut captured_ask_prompt: Option<String> = None;
    let mut streamed_partial_deltas = false;
    let mut was_cancelled = false;

    let mut last_session_id: Option<String> = None;
    if json_stream_mode {
        let mut out_lines = BufReader::new(stdout).lines();
        loop {
            let next = tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    was_cancelled = true;
                    break;
                }
                line_res = out_lines.next_line() => line_res,
            };
            let Ok(Some(line)) = next else {
                break;
            };
            let emitted = process_cli_stdout_line_with_partial(
                &line,
                true,
                &mut full_text,
                &mut last_json_error,
                &mut streamed_partial_deltas,
            );
            for ev in emitted {
                if let TurnEvent::AskQuestion(ref card) = ev {
                    captured_ask_prompt = Some(card.prompt.clone());
                }
                if let TurnEvent::SessionId(ref sid) = ev {
                    let sid = sid.trim().to_string();
                    if last_session_id.as_deref() == Some(sid.as_str()) {
                        continue;
                    }
                    last_session_id = Some(sid);
                }
                let _ = tx.send(ev).await;
            }
        }
    } else {
        // Chunked UTF-8 streaming for plain CLIs (`devin`, `kiro-cli`, `agy`, `qwen`, `grok`, `crush`)
        // so tokens appear immediately without waiting for newline buffering.
        let mut stdout = stdout;
        let mut raw_buf = [0u8; 4096];
        let mut pending: Vec<u8> = Vec::new();
        loop {
            let next = tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    was_cancelled = true;
                    break;
                }
                read_res = stdout.read(&mut raw_buf) => read_res,
            };
            let Ok(n) = next else {
                break;
            };
            if n == 0 {
                break;
            }
            pending.extend_from_slice(&raw_buf[..n]);
            let chunk = redact_secrets(&drain_valid_utf8_prefix(&mut pending));
            if !chunk.is_empty() {
                full_text.push_str(&chunk);
                let _ = tx.send(TurnEvent::Delta(chunk)).await;
            }
        }
        if !pending.is_empty() {
            let tail = redact_secrets(&String::from_utf8_lossy(&pending));
            if !tail.is_empty() {
                full_text.push_str(&tail);
                let _ = tx.send(TurnEvent::Delta(tail)).await;
            }
        }
    }

    if was_cancelled {
        // 1. Best-effort ACP `session/cancel` notification for ACP-capable runtimes
        if let Some(mut stdin) = child_stdin.take() {
            let cancel_rpc = b"{\"jsonrpc\":\"2.0\",\"method\":\"session/cancel\",\"params\":{}}\n";
            let _ =
                tokio::time::timeout(Duration::from_millis(50), stdin.write_all(cancel_rpc)).await;
            let _ = tokio::time::timeout(Duration::from_millis(50), stdin.flush()).await;
            drop(stdin);
        }
        // 2. Process-group SIGINT -> 500ms grace -> SIGKILL escalation
        quel_mux::terminate_process_group(&mut child, Duration::from_millis(500)).await;
        group_guard.disarm();
        stderr_task.abort();
        let partial = full_text.trim_end().to_string();
        let _ = tx
            .send(TurnEvent::Cancelled {
                partial_text: partial.clone(),
            })
            .await;
        return Ok(partial);
    }

    drop(child_stdin);
    let err_buf = redact_secrets(&stderr_task.await.unwrap_or_default());

    let status = tokio::select! {
        biased;
        _ = cancel.cancelled() => {
            quel_mux::terminate_process_group(&mut child, Duration::from_millis(500)).await;
            group_guard.disarm();
            let partial = full_text.trim_end().to_string();
            let _ = tx
                .send(TurnEvent::Cancelled {
                    partial_text: partial.clone(),
                })
                .await;
            return Ok(partial);
        }
        st = child.wait() => st?,
    };
    group_guard.disarm();
    if !status.success()
        && let Some(pid) = spawned_pid
        && crate::runtime::cgroup_limits::exit_status_looks_like_oom(&status, Some(pid))
    {
        let _ = tx.send(TurnEvent::OomKilled { pid }).await;
    }
    let tampered_hooks = git_hook_guard.verify_and_restore(&canonical_cwd);
    if !tampered_hooks.is_empty() {
        let _ = tx
            .send(TurnEvent::ToolFinished {
                name: "git-hook-guard".into(),
                ok: false,
                summary: format!(
                    "Blocked & reverted {} tampered git hook/config file(s)",
                    tampered_hooks.len()
                ),
            })
            .await;
    }
    if status.success() {
        let _ = tx
            .send(TurnEvent::ToolFinished {
                name: runtime.to_string(),
                ok: true,
                summary: format!("Finished `{runtime}` ({model}) in {dir_label}"),
            })
            .await;
    } else {
        let detail =
            resolve_cli_error_detail(last_json_error.as_deref(), &err_buf, Some(&full_text));
        if resume_session.is_some() && is_expired_session_error(&detail) {
            anyhow::bail!("`{runtime}` exited with {:?}: {detail}", status.code());
        }
        let _ = tx
            .send(TurnEvent::ToolFinished {
                name: runtime.to_string(),
                ok: false,
                summary: format!("Finished `{runtime}` ({model}) in {dir_label}"),
            })
            .await;
        anyhow::bail!("`{runtime}` exited with {:?}: {detail}", status.code());
    }
    if full_text.trim().is_empty() {
        if let Some(ask_prompt) = captured_ask_prompt {
            full_text = ask_prompt;
        } else {
            let detail = resolve_cli_error_detail(last_json_error.as_deref(), &err_buf, None);
            anyhow::bail!(
                "`{runtime}` exited with {:?} without output: {detail}",
                status.code()
            );
        }
    }

    let trimmed = redact_secrets(full_text.trim_end());
    let _ = tx
        .send(TurnEvent::Finished {
            full_text: trimmed.clone(),
            model: format_runtime_model(runtime, model),
        })
        .await;
    Ok(trimmed)
}

/// SIGKILLs the whole CLI process group when dropped (e.g. the turn task was aborted), so no
/// grandchild (`warden` -> `bwrap` -> CLI) outlives a cancelled turn. Disarm after a clean reap.
struct ProcessGroupGuard(Option<u32>);

impl ProcessGroupGuard {
    fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for ProcessGroupGuard {
    fn drop(&mut self) {
        if let Some(pid) = self.0 {
            quel_mux::kill_process_group(pid);
        }
    }
}

/// Deletes the per-run Warden policy YAML when the turn ends (success, error, or abort/drop).
struct PolicyFileGuard(Option<PathBuf>);

impl Drop for PolicyFileGuard {
    fn drop(&mut self) {
        if let Some(p) = &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolCategory {
    ReadOnly,
    CodeEdit,
    Shell,
    CreativeMedia,
    WebResearch,
    Mcp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub category: ToolCategory,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolGuardDecision {
    Allowed,
    PermissionDenied { tool: String, reason: String },
}

pub const STANDARD_TOOL_MANIFEST: &[ToolSpec] = &[
    ToolSpec {
        name: "read_file",
        description: "Read files inside the project worktree (excluding secrets)",
        category: ToolCategory::ReadOnly,
    },
    ToolSpec {
        name: "glob",
        description: "Find files by pattern inside the project worktree",
        category: ToolCategory::ReadOnly,
    },
    ToolSpec {
        name: "grep",
        description: "Search file contents inside the project worktree",
        category: ToolCategory::ReadOnly,
    },
    ToolSpec {
        name: "repospine",
        description: "Query skeleton-first AST symbol outline",
        category: ToolCategory::ReadOnly,
    },
    ToolSpec {
        name: "edit_file",
        description: "Edit existing source code files in the worktree",
        category: ToolCategory::CodeEdit,
    },
    ToolSpec {
        name: "write_code",
        description: "Create or overwrite source code files in the worktree",
        category: ToolCategory::CodeEdit,
    },
    ToolSpec {
        name: "apply_patch",
        description: "Apply a unified diff patch to the worktree",
        category: ToolCategory::CodeEdit,
    },
    ToolSpec {
        name: "run_shell",
        description: "Execute a shell command inside the Warden sandbox",
        category: ToolCategory::Shell,
    },
    ToolSpec {
        name: "bash",
        description: "Execute a bash command inside the Warden sandbox",
        category: ToolCategory::Shell,
    },
    ToolSpec {
        name: "imagegen",
        description: "Generate raster images or SVG assets in studio output",
        category: ToolCategory::CreativeMedia,
    },
    ToolSpec {
        name: "videogen",
        description: "Generate video clips in studio output",
        category: ToolCategory::CreativeMedia,
    },
    ToolSpec {
        name: "videocreator",
        description: "Compose storyboards and launch reels in studio output",
        category: ToolCategory::CreativeMedia,
    },
    ToolSpec {
        name: "web_trend_radar",
        description: "Inspect public web trends and references",
        category: ToolCategory::WebResearch,
    },
    ToolSpec {
        name: "mcp_call",
        description: "Call an allowlisted shared MCP capability",
        category: ToolCategory::Mcp,
    },
];

fn bot_can_edit_code(bot: &Bot) -> bool {
    bot.powers.edit_worktree
        && !matches!(
            bot.role,
            BotRole::GrowthBot | BotRole::ResearchRea | BotRole::Reviewer
        )
}

fn bot_can_run_shell(bot: &Bot) -> bool {
    WardenPolicySpec::for_bot(Vec::new(), bot).run_shell
}

/// Protocol-level tool manifest filtering: completely omits disallowed tools before dispatching a turn.
pub fn filter_tool_manifest_for_bot(bot: &Bot) -> Vec<ToolSpec> {
    let can_edit = bot_can_edit_code(bot);
    let can_shell = bot_can_run_shell(bot);
    STANDARD_TOOL_MANIFEST
        .iter()
        .filter(|spec| match spec.category {
            ToolCategory::ReadOnly => bot.powers.read_repo,
            ToolCategory::CodeEdit => can_edit,
            ToolCategory::Shell => can_shell,
            ToolCategory::CreativeMedia => match spec.name {
                "imagegen" => bot.powers.imagegen,
                "videogen" => bot.powers.videogen,
                "videocreator" => bot.powers.videocreator,
                _ => false,
            },
            ToolCategory::WebResearch => bot.powers.web_trend_radar,
            ToolCategory::Mcp => bot.powers.shared_mcp,
        })
        .cloned()
        .collect()
}

/// Filter an arbitrary list of tool names against a bot's enforced capability set.
pub fn filter_tool_names_for_bot(bot: &Bot, tool_names: &[String]) -> Vec<String> {
    tool_names
        .iter()
        .filter(|name| {
            matches!(
                guard_tool_call_for_bot(bot, name, None),
                ToolGuardDecision::Allowed
            )
        })
        .cloned()
        .collect()
}

/// Runtime guard that rejects any tool call outside the bot's allowed capability set or `write_paths`.
pub fn guard_tool_call_for_bot(
    bot: &Bot,
    tool_name: &str,
    target_path: Option<&Path>,
) -> ToolGuardDecision {
    let lower = tool_name.trim().to_lowercase();
    let policy = WardenPolicySpec::for_bot(Vec::new(), bot);

    if matches!(
        lower.as_str(),
        "edit_file" | "write_code" | "apply_patch" | "edit" | "write" | "write_file"
    ) {
        if !bot_can_edit_code(bot) {
            if let Some(p) = target_path {
                if !policy.is_write_path_allowed(p) {
                    return ToolGuardDecision::PermissionDenied {
                        tool: tool_name.to_string(),
                        reason: format!(
                            "Role `{}` ({}) cannot write to `{}` (allowed write_paths: {:?})",
                            bot.role.label(),
                            bot.handle,
                            p.display(),
                            policy.write_paths
                        ),
                    };
                }
            } else {
                return ToolGuardDecision::PermissionDenied {
                    tool: tool_name.to_string(),
                    reason: format!(
                        "Role `{}` ({}) does not have `edit_worktree` permission for `{tool_name}`",
                        bot.role.label(),
                        bot.handle
                    ),
                };
            }
        } else if let Some(p) = target_path
            && !policy.is_write_path_allowed(p)
        {
            return ToolGuardDecision::PermissionDenied {
                tool: tool_name.to_string(),
                reason: format!(
                    "Path `{}` is outside Warden write_paths for {}",
                    p.display(),
                    bot.handle
                ),
            };
        }
    }

    if matches!(lower.as_str(), "run_shell" | "bash" | "shell" | "exec") && !policy.run_shell {
        return ToolGuardDecision::PermissionDenied {
            tool: tool_name.to_string(),
            reason: format!(
                "Role `{}` ({}) has `run_shell = false` under Warden policy",
                bot.role.label(),
                bot.handle
            ),
        };
    }

    if matches!(
        lower.as_str(),
        "repo_outline" | "repo-spine.outline" | "repo-spine"
    ) && !bot.powers.read_repo
    {
        return ToolGuardDecision::PermissionDenied {
            tool: tool_name.to_string(),
            reason: format!(
                "Role `{}` ({}) does not have `read_repo` permission for `{tool_name}`",
                bot.role.label(),
                bot.handle
            ),
        };
    }

    if lower == "imagegen" && !bot.powers.imagegen {
        return ToolGuardDecision::PermissionDenied {
            tool: tool_name.to_string(),
            reason: format!("Bot {} does not have `imagegen` enabled", bot.handle),
        };
    }
    if lower == "videogen" && !bot.powers.videogen {
        return ToolGuardDecision::PermissionDenied {
            tool: tool_name.to_string(),
            reason: format!("Bot {} does not have `videogen` enabled", bot.handle),
        };
    }
    if lower == "videocreator" && !bot.powers.videocreator {
        return ToolGuardDecision::PermissionDenied {
            tool: tool_name.to_string(),
            reason: format!("Bot {} does not have `videocreator` enabled", bot.handle),
        };
    }

    ToolGuardDecision::Allowed
}

/// Append native CLI permission flags so non-interactive agent turns honor Quel's `PermissionMode`
/// (`plan`, `manual`, `auto-accept-edits`, `full-access`) and active project directory instead of auto-rejecting tools.
pub fn append_permission_flags(
    rt_lower: &str,
    mode: PermissionMode,
    cwd: Option<&Path>,
    args: &mut Vec<String>,
) {
    let style = runtime_descriptor(rt_lower)
        .map(|d| d.permission_style)
        .unwrap_or(PermissionFlagStyle::None);
    match style {
        PermissionFlagStyle::Claude => {
            if let Some(dir) = cwd
                && dir.is_dir()
            {
                args.push("--add-dir".into());
                args.push(dir.to_string_lossy().into_owned());
            }
            match mode {
                PermissionMode::Plan => {
                    args.push("--permission-mode".into());
                    args.push("plan".into());
                    args.push("--disallowedTools".into());
                    args.push("Bash,Edit,Write".into());
                }
                PermissionMode::Manual => {
                    args.push("--permission-mode".into());
                    args.push("default".into());
                }
                PermissionMode::AutoAcceptEdits => {
                    args.push("--permission-mode".into());
                    args.push("acceptEdits".into());
                    args.push("--allowedTools".into());
                    args.push("Read,Edit,Write,Glob,Grep".into());
                }
                PermissionMode::FullAccess => {
                    args.push("--dangerously-skip-permissions".into());
                }
            }
        }
        PermissionFlagStyle::Codex => match mode {
            PermissionMode::Plan => {
                args.push("--sandbox".into());
                args.push("read-only".into());
            }
            PermissionMode::Manual => {
                args.push("--sandbox".into());
                args.push("workspace-write".into());
            }
            PermissionMode::AutoAcceptEdits => {
                args.push("--full-auto".into());
            }
            PermissionMode::FullAccess => {
                args.push("--dangerously-bypass-approvals-and-sandbox".into());
            }
        },
        PermissionFlagStyle::Gemini => match mode {
            PermissionMode::Plan => {
                args.push("--approval-mode".into());
                args.push("plan".into());
            }
            PermissionMode::Manual => {
                args.push("--approval-mode".into());
                args.push("default".into());
            }
            PermissionMode::AutoAcceptEdits => {
                args.push("--approval-mode".into());
                args.push("auto_edit".into());
            }
            PermissionMode::FullAccess => {
                args.push("--yolo".into());
            }
        },
        PermissionFlagStyle::Agy => {
            if let Some(dir) = cwd
                && dir.is_dir()
            {
                args.push("--add-dir".into());
                args.push(dir.to_string_lossy().into_owned());
            }
            match mode {
                PermissionMode::Plan => {
                    args.push("--mode".into());
                    args.push("plan".into());
                }
                PermissionMode::Manual => {
                    args.push("--mode".into());
                    args.push("manual".into());
                }
                PermissionMode::AutoAcceptEdits => {
                    args.push("--mode".into());
                    args.push("accept-edits".into());
                }
                PermissionMode::FullAccess => {
                    args.push("--dangerously-skip-permissions".into());
                }
            }
        }
        PermissionFlagStyle::Kiro => {
            if matches!(
                mode,
                PermissionMode::AutoAcceptEdits | PermissionMode::FullAccess
            ) {
                args.push("--trust-all-tools".into());
            }
        }
        PermissionFlagStyle::Cline => {
            // `--act` avoids Cline's yolo/background prompt (and its `submit_and_exit`
            // loop) while still auto-approving tools in non-interactive runs.
            if matches!(mode, PermissionMode::Plan) {
                args.push("--plan".into());
            } else {
                args.push("--act".into());
            }
        }
        PermissionFlagStyle::None => {}
    }
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

const MOUNT_RESOLUTION_TTL: Duration = Duration::from_secs(30);
const MAX_RUNTIME_MOUNT_CACHE_ENTRIES: usize = 256;

#[derive(Clone)]
struct CachedRuntimeReadMounts {
    paths: Vec<PathBuf>,
    at: Instant,
}

type RuntimeMountCacheMap = HashMap<(String, PathBuf, String), CachedRuntimeReadMounts>;

static RUNTIME_READ_MOUNTS_CACHE: LazyLock<RwLock<RuntimeMountCacheMap>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

fn runtime_mount_cache_key(
    rt_lower: &str,
    bin_path: &Path,
    path_env: &str,
) -> (String, PathBuf, String) {
    (
        rt_lower.to_string(),
        bin_path.to_path_buf(),
        path_env.to_string(),
    )
}

/// Drop every cached runtime mount profile (used by tests and callers that changed the toolchain).
pub fn clear_runtime_mount_cache() {
    if let Ok(mut cache) = RUNTIME_READ_MOUNTS_CACHE.write() {
        cache.clear();
    }
}

#[cfg(test)]
static TEST_BIN_OVERRIDES: LazyLock<RwLock<HashMap<String, PathBuf>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

pub fn find_in_path(bin: &str) -> Option<PathBuf> {
    #[cfg(test)]
    if let Ok(overrides) = TEST_BIN_OVERRIDES.read()
        && let Some(path) = overrides.get(bin)
    {
        return Some(path.clone());
    }
    let path_env = std::env::var("PATH").unwrap_or_default();
    find_in_path_uncached(bin, &path_env)
}

fn find_in_path_uncached(bin: &str, path_env: &str) -> Option<PathBuf> {
    find_in_path_in(bin, path_env, dirs::home_dir().as_deref())
}

/// A mise shim is a symlink to `/usr/bin/mise`. It only works when invoked by its own filename
/// before canonicalization; Quel canonicalizes the binary path for Warden, which turns the shim
/// into `mise` and makes tool arguments such as `opencode run ...` look like `mise run ...`
/// ("no tasks defined"). Stale shims also make uninstalled agents look present. Skip them and
/// resolve the real tool binary instead.
fn is_mise_shim_path(path: &Path) -> bool {
    let text = path.to_string_lossy().replace('\\', "/");
    if text.contains("/mise/shims/") || text.contains("/mise/command-wrappers/") {
        return true;
    }
    std::fs::canonicalize(path)
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_os_string()))
        .is_some_and(|name| name == "mise" || name == "mise.exe")
}

/// Find a real binary managed by mise under `~/.local/share/mise/installs`, without invoking
/// `mise` or triggering lazy installs.
fn find_mise_installed_binary(home: &Path, bin: &str) -> Option<PathBuf> {
    let installs = home.join(".local/share/mise/installs");
    let mut tools: Vec<PathBuf> = std::fs::read_dir(&installs)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let target = bin.to_ascii_lowercase();
            name == target
                || name.ends_with(&format!("-{target}"))
                || name == format!("{target}-cli")
        })
        .collect();
    tools.sort();
    for tool_dir in tools {
        let mut roots = Vec::new();
        let latest = tool_dir.join("latest");
        if latest.is_dir() {
            roots.push(latest);
        }
        let mut versions: Vec<PathBuf> = std::fs::read_dir(&tool_dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir() && p.file_name().is_some_and(|n| n != "latest"))
            .collect();
        versions.sort();
        versions.reverse();
        roots.extend(versions);
        let direct_candidates = |root: &Path| -> Vec<PathBuf> {
            vec![
                root.join(bin),
                root.join(format!("{bin}.exe")),
                root.join("bin").join(bin),
                root.join("bin").join(format!("{bin}.exe")),
                root.join("node_modules").join(".bin").join(bin),
            ]
        };
        for root in roots {
            for candidate in direct_candidates(&root) {
                if is_executable_file(&candidate) {
                    return Some(candidate);
                }
            }
            // Some mise backends unpack a tarball into one extra directory
            // (e.g. `crush/<ver>/crush_<ver>_Linux_x86_64/crush`).
            if let Ok(entries) = std::fs::read_dir(&root) {
                let mut children: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect();
                children.sort();
                for child in children {
                    for candidate in direct_candidates(&child) {
                        if is_executable_file(&candidate) {
                            return Some(candidate);
                        }
                    }
                }
            }
        }
    }
    None
}

fn find_in_path_in(bin: &str, path_env: &str, home: Option<&Path>) -> Option<PathBuf> {
    let bin = bin.trim();
    if bin.is_empty() {
        return None;
    }
    let skip_mise_shims = bin != "mise" && bin != "mise.exe";
    let accepts = |candidate: &Path| {
        is_executable_file(candidate) && !(skip_mise_shims && is_mise_shim_path(candidate))
    };
    if !path_env.is_empty() {
        for dir in std::env::split_paths(path_env) {
            let candidate = dir.join(bin);
            if accepts(&candidate) {
                return Some(candidate);
            }
        }
    }
    // Fallback user bin directories when PATH is minimal (desktop launch / launchd / systemd).
    if let Some(home) = home {
        for rel in [".local/bin", ".bun/bin", ".cargo/bin"] {
            let candidate = home.join(rel).join(bin);
            if accepts(&candidate) {
                return Some(candidate);
            }
        }
        if skip_mise_shims && let Some(candidate) = find_mise_installed_binary(home, bin) {
            return Some(candidate);
        }
    }
    None
}

/// Drain the longest valid UTF-8 prefix from `buf`, leaving any incomplete trailing multibyte
/// sequence intact for the next chunk read. Invalid byte sequences are replaced with `U+FFFD`.
pub(crate) fn drain_valid_utf8_prefix(buf: &mut Vec<u8>) -> String {
    let mut out = String::new();
    loop {
        if buf.is_empty() {
            break;
        }
        match std::str::from_utf8(buf) {
            Ok(valid) => {
                out.push_str(valid);
                buf.clear();
                break;
            }
            Err(err) => {
                let valid_len = err.valid_up_to();
                if valid_len > 0 {
                    if let Ok(prefix) = std::str::from_utf8(&buf[..valid_len]) {
                        out.push_str(prefix);
                    }
                    buf.drain(..valid_len);
                }
                if let Some(invalid_len) = err.error_len() {
                    out.push('\u{FFFD}');
                    buf.drain(..invalid_len);
                } else {
                    break;
                }
            }
        }
    }
    out
}

/// Candidate executable names for a CLI runtime (derived directly from `RUNTIME_DESCRIPTORS`).
#[cfg(test)]
pub(crate) fn cli_binary_candidates(rt_lower: &str) -> Option<&'static [&'static str]> {
    runtime_descriptor(rt_lower)
        .filter(|d| d.dispatchable)
        .map(|d| d.binaries)
}

/// Parse a Warden v2 structured stderr event line:
/// `{"warden_event":"egress_blocked","host":"..."}` -> `Some(host)` (strictly validated to
/// reject spoofed wildcards, whitespace, control/ANSI bytes, and loopback targets).
pub fn parse_warden_egress_blocked_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if !trimmed.starts_with('{') || !trimmed.contains("egress_blocked") {
        return None;
    }
    let val: serde_json::Value = serde_json::from_str(trimmed).ok()?;
    if val.get("warden_event").and_then(|v| v.as_str()) != Some("egress_blocked") {
        return None;
    }
    let host = val.get("host").and_then(|v| v.as_str())?.trim();
    if !is_valid_egress_host(host) {
        return None;
    }
    Some(host.to_string())
}

/// Process a single line of CLI stdout, updating `full_text` and `last_json_error` and returning
/// the `TurnEvent`s to emit. In `json_stream_mode`, malformed or truncated JSON lines starting with
/// `{` are skipped instead of being appended verbatim to `full_text`.
#[cfg(test)]
pub(crate) fn process_cli_stdout_line(
    line: &str,
    json_stream_mode: bool,
    full_text: &mut String,
    last_json_error: &mut Option<String>,
) -> Vec<TurnEvent> {
    let mut streamed_partial = false;
    process_cli_stdout_line_with_partial(
        line,
        json_stream_mode,
        full_text,
        last_json_error,
        &mut streamed_partial,
    )
}

pub(crate) fn process_cli_stdout_line_with_partial(
    line: &str,
    json_stream_mode: bool,
    full_text: &mut String,
    last_json_error: &mut Option<String>,
    streamed_partial_deltas: &mut bool,
) -> Vec<TurnEvent> {
    if json_stream_mode && line.trim_start().starts_with('{') {
        match serde_json::from_str::<serde_json::Value>(line) {
            Ok(val) => {
                let kind = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
                let is_result_event = kind == "result";
                let is_stream_event = kind == "stream_event";
                let is_assistant_event = kind == "assistant";
                let mut out = Vec::new();
                if let Some(ev_list) = parse_cli_stream_json_events(&val) {
                    for ev in ev_list {
                        // Avoid duplicating Claude stream-json reply when `"result"` repeats streamed assistant text
                        if is_result_event
                            && matches!(ev, TurnEvent::Delta(_))
                            && !full_text.is_empty()
                        {
                            continue;
                        }
                        // Skip duplicate replay on final `"assistant"` event when partial deltas were already streamed
                        if is_assistant_event
                            && *streamed_partial_deltas
                            && matches!(ev, TurnEvent::Delta(_) | TurnEvent::Thinking(_))
                        {
                            continue;
                        }
                        match &ev {
                            TurnEvent::Delta(d) => {
                                // OpenCode emits separate `"text"` JSON parts per tool step without
                                // trailing newlines; separate consecutive steps with `\n\n` so
                                // sentences never glue together (`...in parallel.Good tooling...`).
                                if kind == "text"
                                    && !full_text.is_empty()
                                    && !full_text.ends_with('\n')
                                    && !d.starts_with('\n')
                                {
                                    full_text.push_str("\n\n");
                                    out.push(TurnEvent::Delta("\n\n".into()));
                                }
                                full_text.push_str(d);
                                if is_stream_event {
                                    *streamed_partial_deltas = true;
                                }
                            }
                            TurnEvent::Thinking(_) => {
                                if is_stream_event {
                                    *streamed_partial_deltas = true;
                                }
                            }
                            TurnEvent::Error(msg) => *last_json_error = Some(msg.clone()),
                            _ => {}
                        }
                        out.push(ev);
                    }
                }
                if is_assistant_event {
                    *streamed_partial_deltas = false;
                }
                // In JSON stream mode, swallow unrecognized structured protocol events instead of
                // dumping raw JSON blobs into the user-visible assistant reply.
                return out;
            }
            Err(_) => {
                // Skip malformed/truncated JSON lines in json_stream_mode instead of appending raw
                // JSON to `full_text`.
                return Vec::new();
            }
        }
    }
    let mut chunk = redact_secrets(line);
    chunk.push('\n');
    full_text.push_str(&chunk);
    vec![TurnEvent::Delta(chunk)]
}

/// Redact secrets from every user-visible text field before a TurnEvent is
/// emitted or returned to a caller.
pub(crate) fn redact_turn_event(event: TurnEvent) -> TurnEvent {
    match event {
        TurnEvent::Delta(text) => TurnEvent::Delta(redact_secrets(&text)),
        TurnEvent::Thinking(text) => TurnEvent::Thinking(redact_secrets(&text)),
        TurnEvent::ToolStarted { name, summary } => TurnEvent::ToolStarted {
            name: redact_secrets(&name),
            summary: redact_secrets(&summary),
        },
        TurnEvent::ToolFinished { name, ok, summary } => TurnEvent::ToolFinished {
            name: redact_secrets(&name),
            ok,
            summary: redact_secrets(&summary),
        },
        TurnEvent::Finished { full_text, model } => TurnEvent::Finished {
            full_text: redact_secrets(&full_text),
            model,
        },
        TurnEvent::Cancelled { partial_text } => TurnEvent::Cancelled {
            partial_text: redact_secrets(&partial_text),
        },
        TurnEvent::Error(message) => TurnEvent::Error(redact_secrets(&message)),
        TurnEvent::CgroupDegraded { reason } => TurnEvent::CgroupDegraded {
            reason: redact_secrets(&reason),
        },
        TurnEvent::OomKilled { pid } => TurnEvent::OomKilled { pid },
        other => other,
    }
}

/// Resolve the most informative error detail on non-zero exit or empty CLI output, preferring
/// structured JSON stream errors over stderr and raw stdout. Strips raw `{"warden_event":...}`
/// lines and summarizes Warden resource limits cleanly.
pub(crate) fn resolve_cli_error_detail(
    last_json_error: Option<&str>,
    err_buf: &str,
    full_text: Option<&str>,
) -> String {
    if let Some(json_err) = last_json_error.filter(|s| !s.trim().is_empty()) {
        return json_err.trim().to_string();
    }
    let mut blocked_hosts: Vec<String> = Vec::new();
    let mut filtered_err: Vec<String> = Vec::new();
    let mut resource_limit: Option<String> = None;
    for raw_line in err_buf.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(host) = parse_warden_egress_blocked_line(trimmed) {
            if !blocked_hosts.contains(&host) {
                blocked_hosts.push(host);
            }
            continue;
        }
        if trimmed.starts_with("{\"warden_event\"") {
            continue;
        }
        if trimmed.contains("resource limit exceeded: memory") {
            resource_limit = Some(format!(
                "Warden memory limit exceeded ({trimmed}) — try `/sandbox dev` or reduce heavy browser/render processes."
            ));
            continue;
        }
        if trimmed.contains("resource limit exceeded: wall-clock timeout") {
            resource_limit = Some(format!("Warden wall-clock timeout exceeded ({trimmed})."));
            continue;
        }
        filtered_err.push(trimmed.to_string());
    }
    if let Some(limit_msg) = resource_limit {
        if blocked_hosts.is_empty() {
            return limit_msg;
        }
        return format!("{limit_msg} Blocked hosts: {}", blocked_hosts.join(", "));
    }
    if !filtered_err.is_empty() {
        return filtered_err.join("\n");
    }
    if !blocked_hosts.is_empty() {
        return format!(
            "Warden blocked outbound host(s): {} (use inline [1/2/3] card or `/sandbox dev`)",
            blocked_hosts.join(", ")
        );
    }
    if let Some(text) = full_text.filter(|s| !s.trim().is_empty()) {
        text.trim().to_string()
    } else {
        "no output on stdout/stderr (check CLI auth, model name, or flags)".to_string()
    }
}

const CLI_TOOL_SUMMARY_POINTERS: &[&str] = &[
    "/part/state/title",
    "/part/state/input/command",
    "/part/state/input/cmd",
    "/part/state/input/filePath",
    "/part/state/input/file_path",
    "/part/state/input/path",
    "/part/state/input/pattern",
    "/part/state/input/query",
    "/part/state/input/url",
    "/input/command",
    "/input/filePath",
    "/input/file_path",
    "/input/path",
    "/input/pattern",
    "/input/query",
];

/// Extract a useful tool argument from a CLI stream-json event. Empty values and values that
/// merely repeat the tool name are skipped so UI rows never show `read · read`.
fn extract_cli_tool_summary(val: &serde_json::Value, name: &str) -> String {
    let tool_name = name.trim();
    for ptr in CLI_TOOL_SUMMARY_POINTERS {
        if let Some(raw) = val.pointer(ptr).and_then(|v| v.as_str()) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case(tool_name) {
                return trimmed.chars().take(72).collect();
            }
        }
    }
    String::new()
}

/// Parse one structured CLI stream JSON line into live events.
pub fn parse_stream_json_line(val: &serde_json::Value) -> Option<Vec<TurnEvent>> {
    parse_cli_stream_json_events(val)
}

/// Parse structured NDJSON streaming lines from `opencode run --format json`,
/// `claude --output-format stream-json`, `codex exec --json`, and `gemini --output-format stream-json`
/// into live Thinking, ToolStarted, ToolFinished, and Delta events.
pub fn parse_cli_stream_json_events(val: &serde_json::Value) -> Option<Vec<TurnEvent>> {
    parse_cli_stream_json_events_raw(val)
        .map(|events| events.into_iter().map(redact_turn_event).collect())
}

fn cline_tool_input_summary(input: &serde_json::Value) -> String {
    let raw = if let Some(s) = input.as_str() {
        s.to_string()
    } else if let Some(s) = input
        .get("commands")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
        .or_else(|| {
            input
                .get("files")
                .and_then(|v| v.as_array())
                .and_then(|a| a.first())
                .and_then(|v| v.get("path"))
                .and_then(|v| v.as_str())
        })
        .or_else(|| input.get("path").and_then(|v| v.as_str()))
        .or_else(|| input.get("command").and_then(|v| v.as_str()))
        .or_else(|| input.get("prompt").and_then(|v| v.as_str()))
        .or_else(|| input.get("query").and_then(|v| v.as_str()))
        .or_else(|| input.get("url").and_then(|v| v.as_str()))
    {
        s.to_string()
    } else if input.is_null() {
        String::new()
    } else {
        input.to_string()
    };
    raw.trim().chars().take(72).collect()
}

fn cline_tool_output_summary(output: &serde_json::Value) -> String {
    if let Some(arr) = output.as_array() {
        for item in arr {
            for key in ["result", "query"] {
                if let Some(s) = item.get(key).and_then(|v| v.as_str()) {
                    let line = s
                        .lines()
                        .map(str::trim)
                        .find(|l| !l.is_empty())
                        .unwrap_or("");
                    if !line.is_empty() {
                        return line.chars().take(72).collect();
                    }
                }
            }
        }
        return String::new();
    }
    if let Some(s) = output.as_str() {
        let line = s
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("");
        return line.chars().take(72).collect();
    }
    String::new()
}

fn parse_cli_stream_json_events_raw(val: &serde_json::Value) -> Option<Vec<TurnEvent>> {
    let mut events = Vec::new();
    let kind = val.get("type").and_then(|t| t.as_str()).unwrap_or("");
    if let Some(sid) = val
        .get("sessionID")
        .or_else(|| val.get("session_id"))
        .or_else(|| val.pointer("/part/sessionID"))
        .or_else(|| val.pointer("/part/session_id"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        events.push(TurnEvent::SessionId(sid.to_string()));
    }

    match kind {
        // OpenCode `--format json` events (`reasoning`, `tool_use`, `text`, `step_start`, `step_finish`)
        "reasoning" | "thinking" => {
            if let Some(txt) = val
                .pointer("/part/text")
                .or_else(|| val.get("text"))
                .or_else(|| val.get("thinking"))
                .and_then(|v| v.as_str())
                && !txt.trim().is_empty()
            {
                events.push(TurnEvent::Thinking(txt.to_string()));
            }
            Some(events)
        }
        "tool_use" | "tool_call" => {
            let name = val
                .pointer("/part/tool")
                .or_else(|| val.get("tool_name"))
                .or_else(|| val.get("name"))
                .or_else(|| val.get("tool"))
                .and_then(|v| v.as_str())
                .unwrap_or("tool")
                .to_string();
            let status = val
                .pointer("/part/state/status")
                .or_else(|| val.get("status"))
                .and_then(|v| v.as_str())
                .unwrap_or("running");
            let ask_card = extract_ask_card_from_tool_use(&name, val);
            let mut summary = extract_cli_tool_summary(val, &name);
            if summary.is_empty()
                && let Some(ref card) = ask_card
            {
                summary = card.prompt.chars().take(72).collect();
            }
            if status == "completed" || status == "done" {
                events.push(TurnEvent::ToolFinished {
                    name,
                    ok: true,
                    summary,
                });
            } else if status == "error" || status == "failed" {
                events.push(TurnEvent::ToolFinished {
                    name,
                    ok: false,
                    summary,
                });
            } else {
                events.push(TurnEvent::ToolStarted { name, summary });
            }
            if let Some(card) = ask_card {
                events.push(TurnEvent::AskQuestion(card));
            }
            Some(events)
        }
        "text" => {
            if let Some(txt) = val
                .pointer("/part/text")
                .or_else(|| val.get("text"))
                .and_then(|v| v.as_str())
                && !txt.is_empty()
            {
                events.push(TurnEvent::Delta(txt.to_string()));
            }
            Some(events)
        }
        // Gemini `--output-format stream-json` (`message` with `role: "assistant"` and `content`)
        "message" => {
            let role = val.get("role").and_then(|v| v.as_str()).unwrap_or("");
            if role == "assistant"
                && let Some(content) = val.get("content").and_then(|v| v.as_str())
                && !content.is_empty()
            {
                events.push(TurnEvent::Delta(content.to_string()));
            }
            Some(events)
        }
        "tool_result" => {
            let name = val
                .get("tool_name")
                .or_else(|| val.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("tool")
                .to_string();
            let ok = val
                .get("status")
                .and_then(|v| v.as_str())
                .map(|s| s != "error" && s != "failed")
                .unwrap_or(true);
            let summary = val
                .get("output")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(72)
                .collect();
            events.push(TurnEvent::ToolFinished { name, ok, summary });
            Some(events)
        }
        "error" | "turn.failed" => {
            let msg = val
                .pointer("/error/message")
                .or_else(|| val.get("message"))
                .or_else(|| val.get("error"))
                .and_then(|v| v.as_str())
                .unwrap_or("CLI reported error")
                .to_string();
            events.push(TurnEvent::Error(msg));
            Some(events)
        }
        // Claude Code `--output-format stream-json --include-partial-messages` token-level deltas
        "stream_event" => {
            if let Some(delta) = val.pointer("/event/delta") {
                let dtype = delta.get("type").and_then(|v| v.as_str()).unwrap_or("");
                match dtype {
                    "text_delta" => {
                        if let Some(t) = delta.get("text").and_then(|v| v.as_str())
                            && !t.is_empty()
                        {
                            events.push(TurnEvent::Delta(t.to_string()));
                        }
                    }
                    "thinking_delta" => {
                        if let Some(t) = delta.get("thinking").and_then(|v| v.as_str())
                            && !t.is_empty()
                        {
                            events.push(TurnEvent::Thinking(t.to_string()));
                        }
                    }
                    _ => {}
                }
            }
            Some(events)
        }
        // Claude Code `--output-format stream-json` (`assistant` message with content blocks)
        "assistant" => {
            if let Some(blocks) = val.pointer("/message/content").and_then(|c| c.as_array()) {
                for b in blocks {
                    let btype = b.get("type").and_then(|t| t.as_str()).unwrap_or("");
                    match btype {
                        "thinking" => {
                            if let Some(t) = b.get("thinking").and_then(|v| v.as_str()) {
                                events.push(TurnEvent::Thinking(t.to_string()));
                            }
                        }
                        "tool_use" => {
                            let name = b
                                .get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or("tool")
                                .to_string();
                            let ask_card = extract_ask_card_from_tool_use(&name, b);
                            let mut summary = extract_cli_tool_summary(b, &name);
                            if summary.is_empty()
                                && let Some(ref card) = ask_card
                            {
                                summary = card.prompt.chars().take(72).collect();
                            }
                            events.push(TurnEvent::ToolStarted { name, summary });
                            if let Some(card) = ask_card {
                                events.push(TurnEvent::AskQuestion(card));
                            }
                        }
                        "text" => {
                            if let Some(t) = b.get("text").and_then(|v| v.as_str()) {
                                events.push(TurnEvent::Delta(t.to_string()));
                            }
                        }
                        _ => {}
                    }
                }
            }
            Some(events)
        }
        // Codex `exec --json` (`item.started` / `item.completed`)
        "item.started" | "item.completed" => {
            if let Some(item) = val.get("item") {
                let itype = item.get("type").and_then(|t| t.as_str()).unwrap_or("");
                if itype == "reasoning" {
                    if kind == "item.completed"
                        && let Some(t) = item.get("text").and_then(|v| v.as_str())
                    {
                        events.push(TurnEvent::Thinking(t.to_string()));
                    }
                } else if itype == "command_execution" {
                    let cmd = item
                        .get("command")
                        .and_then(|v| v.as_str())
                        .unwrap_or("shell")
                        .chars()
                        .take(72)
                        .collect();
                    if kind == "item.started" {
                        events.push(TurnEvent::ToolStarted {
                            name: "Bash".into(),
                            summary: cmd,
                        });
                    } else {
                        let ok = item.get("exit_code").and_then(|v| v.as_i64()).unwrap_or(0) == 0;
                        events.push(TurnEvent::ToolFinished {
                            name: "Bash".into(),
                            ok,
                            summary: cmd,
                        });
                    }
                } else if itype == "agent_message"
                    && kind == "item.completed"
                    && let Some(t) = item.get("text").and_then(|v| v.as_str())
                {
                    events.push(TurnEvent::Delta(t.to_string()));
                }
            }
            Some(events)
        }
        // Cline `--json` NDJSON events (`agent_event` with content/tool updates)
        "agent_event" => {
            let null = serde_json::Value::Null;
            let ev = val.get("event").unwrap_or(&null);
            let etype = ev.get("type").and_then(|v| v.as_str()).unwrap_or("");
            match etype {
                "content_start" => {
                    match ev.get("contentType").and_then(|v| v.as_str()).unwrap_or("") {
                        "reasoning" => {
                            if let Some(t) = ev
                                .get("reasoning")
                                .or_else(|| ev.get("text"))
                                .and_then(|v| v.as_str())
                                && !t.is_empty()
                            {
                                events.push(TurnEvent::Thinking(t.to_string()));
                            }
                        }
                        "text" => {
                            if let Some(t) = ev.get("text").and_then(|v| v.as_str())
                                && !t.is_empty()
                            {
                                events.push(TurnEvent::Delta(t.to_string()));
                            }
                        }
                        "tool" => {
                            let name = ev
                                .get("toolName")
                                .and_then(|v| v.as_str())
                                .unwrap_or("tool")
                                .to_string();
                            let summary =
                                cline_tool_input_summary(ev.get("input").unwrap_or(&null));
                            events.push(TurnEvent::ToolStarted { name, summary });
                        }
                        _ => {}
                    }
                }
                "content_end" => {
                    if ev.get("contentType").and_then(|v| v.as_str()) == Some("tool") {
                        let name = ev
                            .get("toolName")
                            .and_then(|v| v.as_str())
                            .unwrap_or("tool")
                            .to_string();
                        let output = ev.get("output").unwrap_or(&null);
                        let ok = output
                            .as_array()
                            .map(|arr| {
                                arr.iter().all(|item| {
                                    item.get("success")
                                        .and_then(|v| v.as_bool())
                                        .unwrap_or(true)
                                })
                            })
                            .unwrap_or(true);
                        let summary = cline_tool_output_summary(output);
                        events.push(TurnEvent::ToolFinished { name, ok, summary });
                    }
                    // `content_end` repeats full text/reasoning already streamed via
                    // `content_start` deltas; ignore it to avoid duplicate replies.
                }
                "error" => {
                    let msg = ev
                        .pointer("/error/message")
                        .or_else(|| ev.get("message"))
                        .or_else(|| ev.get("error"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("Cline reported an error")
                        .to_string();
                    events.push(TurnEvent::Error(msg));
                }
                _ => {}
            }
            Some(events)
        }
        // Gemini / Claude final result or metadata events to consume quietly
        "step_start" | "step_finish" | "system" | "init" | "turn.started" | "turn.completed"
        | "thread.started" | "hook_event" | "run_result" => Some(events),
        "result" => {
            if let Some(res) = val.get("result").and_then(|v| v.as_str())
                && !res.is_empty()
            {
                events.push(TurnEvent::Delta(res.to_string()));
            }
            Some(events)
        }
        _ => {
            if events.is_empty() {
                None
            } else {
                Some(events)
            }
        }
    }
}

/// Extract an interactive `AskQuestionCard` when a headless CLI (`opencode` `question`,
/// `claude` `AskUserQuestion`, etc.) attempts an interactive question tool call.
/// Tolerates raw JSON objects, stringified JSON `input`/`arguments`/`params`, markdown fences,
/// and common alternate field names (`choices`/`items`, `title`/`header`/`message`).
pub fn extract_ask_card_from_tool_use(
    tool_name: &str,
    val: &serde_json::Value,
) -> Option<crate::models::AskQuestionCard> {
    let lower = tool_name.trim().to_ascii_lowercase();
    let is_ask_tool = matches!(
        lower.as_str(),
        "question"
            | "ask_user"
            | "ask_question"
            | "askuserquestion"
            | "ask_user_question"
            | "request_user_input"
            | "clarify"
    ) || lower.ends_with("_question")
        || lower.ends_with("_ask_user")
        || lower.ends_with(".question")
        || lower.ends_with(":question");
    if !is_ask_tool {
        return None;
    }
    let raw_input = val
        .pointer("/part/state/input")
        .or_else(|| val.get("input"))
        .or_else(|| val.pointer("/part/input"))
        .or_else(|| val.get("arguments"))
        .or_else(|| val.pointer("/function/arguments"))
        .or_else(|| val.get("params"))
        .or_else(|| val.pointer("/part/state/arguments"))?;

    // Unwrap JSON-encoded string inputs (common across OpenAI/OpenCode/Anthropic tool streams).
    let parsed_owned: Option<serde_json::Value> = raw_input.as_str().and_then(|s| {
        let trimmed = s.trim();
        let unwrapped = trimmed
            .strip_prefix("```json")
            .or_else(|| trimmed.strip_prefix("```"))
            .and_then(|rest| rest.strip_suffix("```"))
            .map(str::trim)
            .unwrap_or(trimmed);
        serde_json::from_str::<serde_json::Value>(unwrapped).ok()
    });
    let input = parsed_owned.as_ref().unwrap_or(raw_input);

    // If `input` is still just a plain string prompt, surface it directly as a free-form question.
    if let Some(plain) = input.as_str().map(str::trim).filter(|s| !s.is_empty()) {
        return Some(crate::models::AskQuestionCard {
            id: format!("tool-ask-{}", uuid::Uuid::new_v4()),
            prompt: plain.to_string(),
            options: Vec::new(),
            selected: 0,
            answered: None,
        });
    }

    // OpenCode / Claude format: `{ "questions": [{ "question": "...", "options": [...] }] }`
    let q_obj = input
        .get("questions")
        .and_then(|q| q.as_array())
        .and_then(|arr| arr.first())
        .unwrap_or(input);

    let prompt = q_obj
        .get("question")
        .or_else(|| q_obj.get("prompt"))
        .or_else(|| q_obj.get("text"))
        .or_else(|| q_obj.get("message"))
        .or_else(|| q_obj.get("header"))
        .or_else(|| q_obj.get("title"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_string();

    let mut options = Vec::new();
    let opt_arr = q_obj
        .get("options")
        .or_else(|| q_obj.get("choices"))
        .or_else(|| q_obj.get("items"))
        .and_then(|o| o.as_array());
    if let Some(arr) = opt_arr {
        for item in arr.iter().take(4) {
            if let Some(s) = item.as_str() {
                let clean = s.trim();
                if !clean.is_empty() {
                    options.push(clean.to_string());
                }
            } else if let Some(label) = item
                .get("label")
                .or_else(|| item.get("title"))
                .or_else(|| item.get("name"))
                .or_else(|| item.get("value"))
                .or_else(|| item.get("text"))
                .and_then(|v| v.as_str())
            {
                let label = label.trim();
                let desc = item
                    .get("description")
                    .or_else(|| item.get("detail"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .unwrap_or("");
                if !label.is_empty() {
                    if desc.is_empty() {
                        options.push(label.to_string());
                    } else {
                        options.push(format!("{label} — {desc}"));
                    }
                }
            }
        }
    }

    Some(crate::models::AskQuestionCard {
        id: format!("tool-ask-{}", uuid::Uuid::new_v4()),
        prompt,
        options,
        selected: 0,
        answered: None,
    })
}

#[cfg(test)]
mod stream_tests {
    use super::*;

    #[test]
    fn parses_opencode_claude_and_codex_stream_json() {
        let oc_tool = serde_json::json!({
            "type": "tool_use",
            "part": { "tool": "bash", "state": { "status": "completed", "title": "npx hyperframes lint" } }
        });
        let evs = parse_cli_stream_json_events(&oc_tool).unwrap();
        assert!(
            matches!(&evs[0], TurnEvent::ToolFinished { name, ok: true, .. } if name == "bash")
        );

        let claude_msg = serde_json::json!({
            "type": "assistant",
            "message": { "content": [
                { "type": "thinking", "thinking": "Checking layout" },
                { "type": "tool_use", "name": "Read", "input": { "file_path": "src/main.rs" } },
                { "type": "text", "text": "Done!" }
            ] }
        });
        let evs2 = parse_cli_stream_json_events(&claude_msg).unwrap();
        assert_eq!(evs2.len(), 3);
    }
}

#[cfg(test)]
mod sandbox_tests {
    use super::*;

    fn flags(rt: &str, model: &str) -> Vec<String> {
        let mut v = Vec::new();
        append_model_flag(rt, model, &mut v);
        v
    }

    #[test]
    fn model_flag_is_per_cli_and_skips_default_empty_unknown() {
        assert_eq!(flags("claude", "sonnet"), ["--model", "sonnet"]);
        assert_eq!(flags("gemini", "gemini-2.5-pro"), ["-m", "gemini-2.5-pro"]);
        assert_eq!(flags("codex", "gpt-5"), ["-m", "gpt-5"]);
        assert_eq!(
            flags("opencode", "anthropic/claude"),
            ["-m", "anthropic/claude"]
        );
        assert_eq!(flags("agy", "m"), ["--model", "m"]);
        for rt in ["claude", "gemini", "codex", "opencode"] {
            assert!(flags(rt, "default").is_empty());
            assert!(flags(rt, "").is_empty());
            assert!(flags(rt, "  ").is_empty());
        }
        assert!(flags("opencode", "opencode-default").is_empty());
        assert!(flags("devin", "devin-default").is_empty());
        assert!(flags("crush", "x").is_empty());
        assert!(flags("mystery", "x").is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn find_in_path_skips_stale_mise_shims_and_resolves_real_binaries() {
        use std::os::unix::fs::PermissionsExt;
        let base = tmp_worktree();
        let home = base.join("home");
        let shim_dir = home.join(".local/share/mise/shims");
        let local_bin = home.join(".local/bin");
        std::fs::create_dir_all(&shim_dir).unwrap();
        std::fs::create_dir_all(&local_bin).unwrap();
        let fake_mise = base.join("mise");
        std::fs::write(&fake_mise, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&fake_mise, std::fs::Permissions::from_mode(0o755)).unwrap();
        let real_opencode = local_bin.join("opencode");
        std::fs::write(&real_opencode, "#!/bin/sh\necho ok\n").unwrap();
        std::fs::set_permissions(&real_opencode, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink(&fake_mise, shim_dir.join("opencode")).unwrap();
        std::os::unix::fs::symlink(&fake_mise, shim_dir.join("codex")).unwrap();

        // Stale shim first on PATH must be skipped, then the real binary is found.
        let path = std::env::join_paths([shim_dir.as_path(), local_bin.as_path()])
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert_eq!(
            find_in_path_in("opencode", &path, Some(&home)),
            Some(real_opencode)
        );
        // A shim with no installed tool must not report the agent as installed.
        assert_eq!(find_in_path_in("codex", &path, Some(&home)), None);

        // Real mise-installed tool is used when only the shim is on PATH.
        let claude_dir = home.join(".local/share/mise/installs/claude/latest");
        std::fs::create_dir_all(&claude_dir).unwrap();
        let claude = claude_dir.join("claude");
        std::fs::write(&claude, "#!/bin/sh\necho claude\n").unwrap();
        std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink(&fake_mise, shim_dir.join("claude")).unwrap();
        assert_eq!(
            find_in_path_in("claude", &shim_dir.to_string_lossy(), Some(&home)),
            Some(claude)
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn build_launch_command_canonicalizes_mise_symlinks_and_all_mount_paths() {
        let wt = tmp_worktree();
        let real_dir = wt.join("installs/opencode/1.0.0");
        std::fs::create_dir_all(&real_dir).unwrap();
        let real_bin = real_dir.join("opencode");
        std::fs::write(&real_bin, "#!/bin/sh\necho ok\n").unwrap();
        let latest_link = wt.join("installs/opencode/latest");
        std::os::unix::fs::symlink(&real_dir, &latest_link).unwrap();
        let symlinked_bin = latest_link.join("opencode");

        let policy_dir = wt.join("pol");
        let runner = WardenRunner::new("warden", &policy_dir);
        let sb = CliSandbox::new(wt.clone(), coder_policy(&wt));
        let args = vec!["run".to_string(), "hello".to_string()];

        let (_cmd, pol) = build_launch_command(
            "opencode",
            &symlinked_bin,
            &args,
            &sb,
            Some(&runner),
            "mise-symlink-test",
        )
        .unwrap();

        let yaml = std::fs::read_to_string(pol.unwrap()).unwrap();
        let canonical_bin = std::fs::canonicalize(&real_bin).unwrap();

        // Parse command[0], filesystem.read, and filesystem.write entries from generated YAML
        let mut section = "";
        let mut command: Vec<String> = Vec::new();
        let mut read_paths: Vec<String> = Vec::new();
        let mut write_paths: Vec<String> = Vec::new();
        for line in yaml.lines() {
            let trimmed = line.trim();
            if trimmed == "command:" {
                section = "command";
                continue;
            } else if trimmed == "read:" {
                section = "read";
                continue;
            } else if trimmed == "write:" {
                section = "write";
                continue;
            } else if trimmed.ends_with(':') && !trimmed.starts_with('-') {
                section = "";
                continue;
            }
            if let Some(item) = trimmed.strip_prefix("- ") {
                let val: String = serde_json::from_str(item).unwrap_or_else(|_| item.to_string());
                match section {
                    "command" => command.push(val),
                    "read" => read_paths.push(val),
                    "write" => write_paths.push(val),
                    _ => {}
                }
            }
        }

        assert_eq!(
            command.first().map(String::as_str),
            Some(canonical_bin.to_string_lossy().as_ref())
        );
        assert!(!command[0].contains("latest"));

        let home = dirs::home_dir();
        assert!(!read_paths.is_empty());
        assert!(!write_paths.is_empty());
        if Path::new("/bin").exists() {
            assert!(
                read_paths.iter().any(|p| p == "/bin"),
                "`/bin` must be preserved so `#!/bin/sh` wrappers work inside bwrap"
            );
        }
        for p_str in read_paths.iter().chain(write_paths.iter()) {
            let p = Path::new(p_str);
            assert_ne!(p, Path::new("/"), "must never mount root `/`");
            if let Some(ref h) = home {
                assert_ne!(p, h.as_path(), "must never mount `$HOME`");
            }
            if p.exists() && !crate::security::is_preserved_system_mount(p) {
                assert_eq!(
                    p,
                    std::fs::canonicalize(p).unwrap().as_path(),
                    "mount path `{p_str}` must not contain symlink components"
                );
            }
        }

        let _ = std::fs::remove_dir_all(&wt);
    }

    fn tmp_worktree() -> PathBuf {
        let d = std::env::temp_dir().join(format!("quel-wt-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn coder_policy(wt: &Path) -> WardenPolicySpec {
        WardenPolicySpec::for_worktree(Vec::new(), wt.to_path_buf())
    }

    #[test]
    fn launch_command_requires_warden_and_sets_worktree_cwd() {
        let wt = tmp_worktree();
        let sb = CliSandbox::new(wt.clone(), coder_policy(&wt));
        let args = vec!["-p".to_string(), "hi".to_string()];

        assert!(
            build_launch_command(
                "claude",
                Path::new("/usr/bin/claude"),
                &args,
                &sb,
                None,
                "t1"
            )
            .is_err()
        );
        let policy_dir = wt.join("pol");
        let runner = WardenRunner::new("warden", &policy_dir);
        let (cmd, pol) = build_launch_command(
            "claude",
            Path::new("/usr/bin/claude"),
            &args,
            &sb,
            Some(&runner),
            "t2",
        )
        .unwrap();
        assert_eq!(cmd.as_std().get_current_dir(), Some(wt.as_path()));
        assert_eq!(cmd.as_std().get_program(), "warden");
        let argv: Vec<String> = cmd
            .as_std()
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(argv[0], "run");
        assert_eq!(argv[1], "--policy");
        assert_eq!(argv[3], "--policy-sha256");
        assert_eq!(argv[4].len(), 64);
        assert_eq!(argv[5], "--");
        assert_eq!(&argv[6..], ["/usr/bin/claude", "-p", "hi"]);
        let yaml = std::fs::read_to_string(pol.unwrap()).unwrap();
        assert!(yaml.contains(&wt.to_string_lossy().to_string()));
        assert!(yaml.contains("api.anthropic.com"));
        for secret in [".ssh", ".gnupg", ".aws", ".env"] {
            assert!(!yaml.contains(secret), "policy leaks {secret}");
        }
        let _ = std::fs::remove_dir_all(&wt);
    }

    #[test]
    fn read_only_bot_policy_has_no_write_paths_and_requires_warden_by_default() {
        let bot_policy = {
            let mut p = WardenPolicySpec::for_worktree(Vec::new(), PathBuf::from("/tmp/x"));
            p.write_paths.clear();
            p.run_shell = false;
            p
        };
        assert!(bot_policy.requires_warden());
        assert!(CliSandbox::new(PathBuf::from("/tmp/x"), bot_policy.clone()).require_warden);
        assert!(
            CliSandbox::new(PathBuf::from("/tmp/x"), bot_policy)
                .allow_unsandboxed(true)
                .require_warden
        );
        let coder = coder_policy(Path::new("/tmp/x"));
        assert!(CliSandbox::new(PathBuf::from("/tmp/x"), coder.clone()).require_warden);
        assert!(
            CliSandbox::new(PathBuf::from("/tmp/x"), coder)
                .allow_unsandboxed(true)
                .require_warden
        );
    }

    #[tokio::test]
    async fn runtime_scope_no_unmediated_plan_fallback() {
        let wt = tmp_worktree();
        let sb = CliSandbox::new(wt.clone(), coder_policy(&wt))
            .for_mode(PermissionMode::Plan)
            .0;
        let runner = WardenRunner::new("/nonexistent/warden-missing", &wt);
        let (tx, _rx) = mpsc::channel(8);
        let err = dispatch_cli_turn_once(
            &runner,
            "devin",
            "default",
            "low",
            "",
            "probe",
            &sb,
            PermissionMode::Plan,
            None,
            tx,
            CancellationToken::new(),
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("Unsupported read-only CLI turn"));
        std::fs::remove_dir_all(wt).unwrap();
    }

    #[tokio::test]
    async fn runtime_scope_http_pool_read_only_fails_closed_without_fallback() {
        struct EnvGuard {
            key: &'static str,
            prev: Option<std::ffi::OsString>,
        }
        impl Drop for EnvGuard {
            fn drop(&mut self) {
                unsafe {
                    if let Some(val) = &self.prev {
                        std::env::set_var(self.key, val);
                    } else {
                        std::env::remove_var(self.key);
                    }
                }
            }
        }
        let key = "QUEL_DAEMON_PROTOCOL_AMP";
        let _guard = EnvGuard {
            key,
            prev: std::env::var_os(key),
        };
        unsafe {
            std::env::set_var(key, "openai-compat-http");
        }
        let wt = tmp_worktree();
        let sb = CliSandbox::new(wt.clone(), coder_policy(&wt));
        let runner = WardenRunner::new("/nonexistent/warden-missing", &wt);
        // First turn with a stale resume session and a second retry turn must both fail closed
        // at the HTTP daemon boundary without falling back to an unmediated standalone launch.
        for (mode, resume) in [
            (PermissionMode::Plan, Some("stale-session")),
            (PermissionMode::Manual, None),
        ] {
            let (tx, _rx) = mpsc::channel(8);
            let err = dispatch_cli_turn_with_runner_and_session(
                &runner,
                "amp",
                "default",
                "low",
                "",
                "probe",
                &sb,
                mode,
                resume,
                tx,
                CancellationToken::new(),
            )
            .await
            .unwrap_err();
            assert!(
                err.to_string()
                    .contains("Unsupported read-only HTTP daemon turn"),
                "expected fail-closed HTTP guard error for {mode:?}, got: {err}"
            );
        }
        std::fs::remove_dir_all(wt).unwrap();
    }

    #[tokio::test]
    async fn dispatch_fails_closed_when_warden_missing_and_required() {
        let wt = tmp_worktree();
        let sb = CliSandbox::new(wt.clone(), coder_policy(&wt));
        assert!(sb.require_warden);
        let runner = WardenRunner::new("/nonexistent/warden-missing", &wt);
        let (tx, _rx) = mpsc::channel(8);
        let err = dispatch_cli_turn_with_runner(
            &runner,
            "claude",
            "default",
            "high",
            "",
            "hello",
            &sb,
            PermissionMode::AutoAcceptEdits,
            tx,
            CancellationToken::new(),
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("fail-closed"), "{err}");
        let _ = std::fs::remove_dir_all(&wt);
    }

    /// Real Warden smoke test (skipped when `warden doctor` is not READY on this host).
    #[tokio::test]
    async fn live_warden_runs_cli_in_worktree_when_ready() {
        let runner = WardenRunner::default_runner();
        if let Err(e) = runner.preflight().await {
            eprintln!("warden unavailable — skipping live smoke test: {e}");
            return;
        }
        let wt = tmp_worktree();
        let mut policy = coder_policy(&wt);
        policy.allow_env.push("LANG".into());
        let sb = CliSandbox::new(wt.clone(), policy);
        let (mut cmd, pol) = build_launch_command(
            "claude",
            Path::new("/usr/bin/pwd"),
            &[],
            &sb,
            Some(&runner),
            "smoke",
        )
        .unwrap();
        cmd.env("XDG_STATE_HOME", &wt);
        let out = cmd.output().await.unwrap();
        let _ = std::fs::remove_file(pol.unwrap());
        let _ = std::fs::remove_dir_all(&wt);
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        if !out.status.success()
            && (text.contains("Creating new namespace failed")
                || text.contains("Function not implemented"))
        {
            eprintln!("bwrap user namespaces unavailable in this container — skipping: {text}");
            return;
        }
        assert!(out.status.success(), "warden run failed: {text}");
    }

    #[test]
    fn sandbox_never_mounts_dbus_socket_or_exposes_dbus_env() {
        let wt = tmp_worktree();
        for rt in [
            "claude", "codex", "gemini", "agy", "opencode", "kiro-cli", "devin",
        ] {
            let mut spec = coder_policy(&wt);
            apply_runtime_profile(
                rt,
                Path::new("/usr/bin/env"),
                SandboxNetworkMode::Strict,
                &mut spec,
            );
            assert!(
                !spec
                    .allow_env
                    .iter()
                    .any(|e| e == "DBUS_SESSION_BUS_ADDRESS"),
                "{rt} must never expose DBUS_SESSION_BUS_ADDRESS inside bwrap"
            );
            assert!(
                !spec
                    .read_paths
                    .iter()
                    .chain(spec.write_paths.iter())
                    .any(|p| p.to_string_lossy().contains("/run/user/")),
                "{rt} must never bind-mount host /run/user/<uid>/bus into bwrap"
            );
        }
        let _ = std::fs::remove_dir_all(&wt);
    }

    #[test]
    fn opencode_scopes_egress_hosts_and_keys_to_active_provider_only() {
        let wt = tmp_worktree();
        let mut spec = coder_policy(&wt);
        spec.command = vec![
            "opencode".into(),
            "run".into(),
            "-m".into(),
            "anthropic/claude-sonnet-4-6".into(),
        ];
        apply_runtime_profile(
            "opencode",
            Path::new("/usr/bin/env"),
            SandboxNetworkMode::Strict,
            &mut spec,
        );
        assert!(spec.allow_hosts.iter().any(|h| h == "api.anthropic.com"));
        assert!(spec.allow_env.iter().any(|e| e == "ANTHROPIC_API_KEY"));
        assert!(
            !spec.allow_hosts.iter().any(|h| h == "api.github.com"),
            "opencode must not grant api.github.com on an anthropic turn"
        );
        assert!(
            !spec.allow_hosts.iter().any(|h| h == "api.openai.com"),
            "opencode must not grant unrelated provider hosts"
        );
        assert!(
            !spec.allow_env.iter().any(|e| e == "OPENAI_API_KEY"),
            "opencode must not expose unrelated provider API keys"
        );
        let _ = std::fs::remove_dir_all(&wt);
    }

    #[test]
    fn permission_flags_never_map_manual_to_auto_edit_or_full_auto() {
        let mut codex_args = Vec::new();
        append_permission_flags("codex", PermissionMode::Manual, None, &mut codex_args);
        assert!(!codex_args.iter().any(|a| a == "--full-auto"));
        assert!(!codex_args.iter().any(|a| a.contains("bypass")));

        let mut gemini_args = Vec::new();
        append_permission_flags("gemini", PermissionMode::Manual, None, &mut gemini_args);
        assert!(!gemini_args.iter().any(|a| a == "auto_edit"));
        assert!(
            gemini_args
                .windows(2)
                .any(|w| w == ["--approval-mode", "default"])
        );
    }

    #[test]
    fn skill_name_rejects_path_traversal() {
        assert!(is_safe_path_token("rust-pro_1.0"));
        assert!(!is_safe_path_token("../etc/passwd"));
        assert!(!is_safe_path_token("a/b"));
        assert!(!is_safe_path_token(".."));
        assert!(!is_safe_path_token(""));
        assert!(load_local_skill_content("../../etc/passwd").is_none());
    }

    #[test]
    fn runtime_profiles_include_auth_hosts_and_dbus_env_without_secret_leaks() {
        let wt = tmp_worktree();
        for (rt, expected_hosts) in [
            (
                "agy",
                &[
                    "accounts.google.com",
                    "oauth2.googleapis.com",
                    "daily-cloudcode-pa.googleapis.com",
                    "www.googleapis.com",
                    "antigravity.google",
                    "play.googleapis.com",
                ][..],
            ),
            (
                "gemini",
                &[
                    "generativelanguage.googleapis.com",
                    "cloudcode-pa.googleapis.com",
                    "daily-cloudcode-pa.googleapis.com",
                ][..],
            ),
            (
                "devin",
                &[
                    "api.devin.ai",
                    "server.codeium.com",
                    "unleash.codeium.com",
                    "static.devin.ai",
                ][..],
            ),
            ("opencode", &["opencode.ai", "models.opencode.ai"][..]),
            (
                "kiro-cli",
                &["q.us-east-1.amazonaws.com", "oidc.us-east-1.amazonaws.com"][..],
            ),
        ] {
            let mut spec = coder_policy(&wt);
            apply_runtime_profile(
                rt,
                Path::new("/usr/bin/env"),
                SandboxNetworkMode::Strict,
                &mut spec,
            );
            for h in expected_hosts {
                assert!(
                    spec.allow_hosts.iter().any(|x| x == h),
                    "{rt} missing required host `{h}`"
                );
            }
            assert!(
                !spec
                    .allow_env
                    .iter()
                    .any(|e| e == "DBUS_SESSION_BUS_ADDRESS"),
                "{rt} must not expose DBUS_SESSION_BUS_ADDRESS"
            );
            let yaml = spec.to_yaml();
            for secret in [".ssh", ".gnupg", ".aws", ".env", "keyrings"] {
                assert!(!yaml.contains(secret), "{rt} policy leaks {secret}");
            }
        }
        let _ = std::fs::remove_dir_all(&wt);
    }

    #[test]
    fn streaming_output_redacts_secrets_in_delta_thinking_and_tool_finished() {
        let secrets = [
            "sk-secret123",
            "ghp_secret456",
            "AKIAABCDEFGHIJKLMNOP",
            "hf_secret789",
            "tok_secretxyz",
            "abc123",
            "hunter2",
            "key456",
        ];
        let text = serde_json::json!({
            "type": "text",
            "part": {"text": "sk-secret123 ghp_secret456 AKIAABCDEFGHIJKLMNOP hf_secret789 Bearer tok_secretxyz token=abc123 password=hunter2 api_key=key456"}
        });
        let evs = parse_cli_stream_json_events(&text).expect("text events");
        let rendered = format!("{evs:?}");
        for secret in secrets {
            assert!(
                !rendered.contains(secret),
                "stream delta leaked `{secret}`: {rendered}"
            );
        }
        assert!(rendered.contains("[REDACTED]"));

        let thinking = serde_json::json!({
            "type": "stream_event",
            "event": {"type": "content_block_delta", "delta": {"type": "thinking_delta", "thinking": "hf_thinking_secret token=thinkval"}}
        });
        let evs = parse_cli_stream_json_events(&thinking).expect("thinking events");
        let rendered = format!("{evs:?}");
        assert!(!rendered.contains("hf_thinking_secret"), "{rendered}");
        assert!(!rendered.contains("thinkval"), "{rendered}");

        let tool = serde_json::json!({
            "type": "tool_use",
            "part": {"tool": "bash", "state": {"status": "completed", "input": {"command": "echo token=toolsecret123"}}}
        });
        let evs = parse_cli_stream_json_events(&tool).expect("tool events");
        let rendered = format!("{evs:?}");
        assert!(
            !rendered.contains("toolsecret123"),
            "tool summary leaked: {rendered}"
        );
        assert!(rendered.contains("[REDACTED]"));

        let mut full_text = String::new();
        let mut last_err = None;
        let evs = process_cli_stdout_line(
            "plain output Bearer plainsecret ghp_plain123",
            false,
            &mut full_text,
            &mut last_err,
        );
        let rendered = format!("{evs:?}");
        assert!(!rendered.contains("plainsecret"), "{rendered}");
        assert!(!rendered.contains("ghp_plain123"), "{rendered}");
        assert!(!full_text.contains("plainsecret"), "{full_text}");
        assert!(full_text.contains("[REDACTED]"));
    }

    #[test]
    fn bedrock_default_env_excludes_long_lived_aws_keys() {
        let default_env = bedrock_env_allowlist(false);
        assert!(!default_env.contains(&"AWS_ACCESS_KEY_ID"));
        assert!(!default_env.contains(&"AWS_SECRET_ACCESS_KEY"));
        assert!(default_env.contains(&"AWS_SESSION_TOKEN"));
        let opt_in = bedrock_env_allowlist(true);
        assert!(opt_in.contains(&"AWS_ACCESS_KEY_ID"));
        assert!(opt_in.contains(&"AWS_SECRET_ACCESS_KEY"));
    }

    #[test]
    fn opencode_removes_loopback_host_and_sets_no_proxy_env() {
        let wt = tmp_worktree();
        let mut spec = coder_policy(&wt);
        apply_runtime_profile(
            "opencode",
            Path::new("/usr/bin/env"),
            SandboxNetworkMode::Strict,
            &mut spec,
        );
        assert!(
            !spec.allow_hosts.iter().any(|h| h == "127.0.0.1"),
            "opencode must not allow host loopback SSRF via Warden proxy"
        );
        assert!(spec.allow_env.iter().any(|e| e == "NO_PROXY"));
        assert!(spec.allow_env.iter().any(|e| e == "no_proxy"));

        let sandbox = CliSandbox::new(wt.clone(), spec);
        let (cmd, _pol) = build_launch_command(
            "opencode",
            Path::new("/usr/bin/env"),
            &[],
            &sandbox,
            Some(&WardenRunner::new("warden", wt.join("pol"))),
            "test-no-proxy",
        )
        .unwrap();
        let envs: Vec<(String, Option<String>)> = cmd
            .as_std()
            .get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map(|s| s.to_string_lossy().into_owned()),
                )
            })
            .collect();
        assert!(envs.contains(&("NO_PROXY".into(), Some("127.0.0.1,localhost,::1".into()))));
        assert!(envs.contains(&("no_proxy".into(), Some("127.0.0.1,localhost,::1".into()))));
        let _ = std::fs::remove_dir_all(&wt);
    }

    #[test]
    fn read_only_opencode_uses_in_memory_db_but_writable_turn_does_not() {
        let wt = tmp_worktree();
        let mut policy = WardenPolicySpec::for_worktree(Vec::new(), wt.clone());
        policy.write_paths.clear();
        policy.run_shell = false;
        let sandbox = CliSandbox::new(wt.clone(), policy);
        let (cmd, _pol) = build_launch_command(
            "opencode",
            Path::new("/usr/bin/env"),
            &[],
            &sandbox,
            Some(&WardenRunner::new("warden", wt.join("pol"))),
            "test-readonly-db",
        )
        .unwrap();
        let read_only_envs: Vec<(String, Option<String>)> = cmd
            .as_std()
            .get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map(|s| s.to_string_lossy().into_owned()),
                )
            })
            .collect();
        assert!(
            read_only_envs.contains(&("OPENCODE_DB".into(), Some(":memory:".into()))),
            "read-only opencode turn must use an in-memory DB: {read_only_envs:?}"
        );

        let rw_policy = WardenPolicySpec::for_worktree(Vec::new(), wt.clone());
        let rw_sandbox = CliSandbox::new(wt.clone(), rw_policy);
        let (rw_cmd, _pol) = build_launch_command(
            "opencode",
            Path::new("/usr/bin/env"),
            &[],
            &rw_sandbox,
            Some(&WardenRunner::new("warden", wt.join("pol"))),
            "test-writable-db",
        )
        .unwrap();
        let rw_envs: Vec<(String, Option<String>)> = rw_cmd
            .as_std()
            .get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map(|s| s.to_string_lossy().into_owned()),
                )
            })
            .collect();
        let rw_db = rw_envs
            .iter()
            .find(|(k, _)| k == "OPENCODE_DB")
            .and_then(|(_, v)| v.as_deref());
        assert!(
            rw_db.is_some_and(|p| p != ":memory:" && p.ends_with("opencode/opencode.db")),
            "writable opencode turn must use an isolated persistent DB under ~/.local/state/opencode (keeping ~/.local/share/opencode read-only): {rw_envs:?}"
        );
        // F2: Verify writable turns also keep host CLI config dirs read-only.
        let mut rw_claude_policy = WardenPolicySpec::for_worktree(Vec::new(), wt.clone());
        apply_runtime_profile(
            "claude",
            Path::new("/usr/bin/env"),
            SandboxNetworkMode::Strict,
            &mut rw_claude_policy,
        );
        assert!(
            !rw_claude_policy
                .write_paths
                .iter()
                .any(|p| p.ends_with(".claude")
                    || p.ends_with(".claude.json")
                    || p.ends_with(".config/claude")),
            "writable claude turn must keep host ~/.claude config read-only: {:?}",
            rw_claude_policy.write_paths
        );
        let _ = std::fs::remove_dir_all(&wt);
    }

    #[test]
    fn kiro_dispatch_candidates_match_probe() {
        assert_eq!(
            cli_binary_candidates("kiro"),
            Some(&["kiro-cli", "kiro"][..])
        );
        assert_eq!(
            cli_binary_candidates("kiro-cli"),
            Some(&["kiro-cli", "kiro"][..])
        );
    }

    #[test]
    fn json_stream_surfaces_last_error_skips_malformed_and_dedups_codex() {
        let mut full_text = String::new();
        let mut last_err = None;

        // 1. Malformed/truncated JSON line in json_stream_mode is skipped, never appended to full_text
        let evs = process_cli_stdout_line(
            r#"{"type":"text","part":{"text":"truncated"#,
            true,
            &mut full_text,
            &mut last_err,
        );
        assert!(evs.is_empty());
        assert!(full_text.is_empty());

        // 2. Structured error event is tracked in last_json_error and surfaced on empty/non-zero exit
        let evs = process_cli_stdout_line(
            r#"{"type":"error","error":{"message":"Invalid API key"}}"#,
            true,
            &mut full_text,
            &mut last_err,
        );
        assert!(matches!(evs.as_slice(), [TurnEvent::Error(m)] if m == "Invalid API key"));
        assert_eq!(last_err.as_deref(), Some("Invalid API key"));
        assert_eq!(
            resolve_cli_error_detail(last_err.as_deref(), "", None),
            "Invalid API key"
        );

        // 3. Codex item.started must NOT emit duplicate reasoning or agent_message; only item.completed does
        let started_reason =
            r#"{"type":"item.started","item":{"type":"reasoning","text":"Thinking once"}}"#;
        let completed_reason =
            r#"{"type":"item.completed","item":{"type":"reasoning","text":"Thinking once"}}"#;
        let started_msg =
            r#"{"type":"item.started","item":{"type":"agent_message","text":"Hello once"}}"#;
        let completed_msg =
            r#"{"type":"item.completed","item":{"type":"agent_message","text":"Hello once"}}"#;

        assert!(
            process_cli_stdout_line(started_reason, true, &mut full_text, &mut last_err).is_empty()
        );
        let evs = process_cli_stdout_line(completed_reason, true, &mut full_text, &mut last_err);
        assert!(matches!(evs.as_slice(), [TurnEvent::Thinking(t)] if t == "Thinking once"));

        assert!(
            process_cli_stdout_line(started_msg, true, &mut full_text, &mut last_err).is_empty()
        );
        assert!(full_text.is_empty());
        let evs = process_cli_stdout_line(completed_msg, true, &mut full_text, &mut last_err);
        assert!(matches!(evs.as_slice(), [TurnEvent::Delta(t)] if t == "Hello once"));
        assert_eq!(full_text, "Hello once");
    }

    #[test]
    fn stream_tool_use_extracts_real_arguments_and_never_echoes_tool_name() {
        let glob = serde_json::json!({
            "type": "tool_use",
            "part": {
                "tool": "glob",
                "state": {"status": "running", "input": {"pattern": "crates/**/*.rs"}}
            }
        });
        let evs = parse_stream_json_line(&glob).expect("glob event");
        assert!(matches!(
            &evs[0],
            TurnEvent::ToolStarted { name, summary }
                if name == "glob" && summary == "crates/**/*.rs"
        ));

        let grep = serde_json::json!({
            "type": "tool_use",
            "part": {
                "tool": "grep",
                "state": {"status": "running", "input": {"pattern": "\"fn parse\""}}
            }
        });
        let evs = parse_stream_json_line(&grep).expect("grep event");
        assert!(matches!(
            &evs[0],
            TurnEvent::ToolStarted { name, summary }
                if name == "grep" && summary == "\"fn parse\""
        ));

        let read_file_path = serde_json::json!({
            "type": "tool_use",
            "part": {
                "tool": "read",
                "state": {"status": "completed", "input": {"file_path": "src/main.rs"}}
            }
        });
        let evs = parse_stream_json_line(&read_file_path).expect("read file_path event");
        assert!(matches!(
            &evs[0],
            TurnEvent::ToolFinished { name, ok: true, summary }
                if name == "read" && summary == "src/main.rs"
        ));

        let read_path = serde_json::json!({
            "type": "tool_use",
            "part": {
                "tool": "read",
                "state": {
                    "status": "running",
                    "title": "read",
                    "input": {"path": "README.md"}
                }
            }
        });
        let evs = parse_stream_json_line(&read_path).expect("read path event");
        assert!(matches!(
            &evs[0],
            TurnEvent::ToolStarted { name, summary }
                if name == "read" && summary == "README.md"
        ));

        let echo = serde_json::json!({
            "type": "tool_use",
            "part": {
                "tool": "read",
                "state": {"status": "running", "input": {"path": "READ"}}
            }
        });
        let evs = parse_stream_json_line(&echo).expect("echo event");
        assert!(matches!(
            &evs[0],
            TurnEvent::ToolStarted { name, summary }
                if name == "read" && summary.is_empty()
        ));
    }

    #[test]
    fn claude_stream_event_deltas_stream_live_and_skip_assistant_replay() {
        let mut full_text = String::new();
        let mut last_err = None;
        let mut streamed_partial = false;

        let th = r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"Step 1"}}}"#;
        let d1 = r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hel"}}}"#;
        let d2 = r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"lo!"}}}"#;
        let final_assistant = r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"Step 1"},{"type":"text","text":"Hello!"},{"type":"tool_use","name":"Read","input":{"file_path":"src/lib.rs"}}]}}"#;

        let e0 = process_cli_stdout_line_with_partial(
            th,
            true,
            &mut full_text,
            &mut last_err,
            &mut streamed_partial,
        );
        assert!(matches!(e0.as_slice(), [TurnEvent::Thinking(t)] if t == "Step 1"));
        assert!(streamed_partial);

        let e1 = process_cli_stdout_line_with_partial(
            d1,
            true,
            &mut full_text,
            &mut last_err,
            &mut streamed_partial,
        );
        assert!(matches!(e1.as_slice(), [TurnEvent::Delta(t)] if t == "Hel"));

        let e2 = process_cli_stdout_line_with_partial(
            d2,
            true,
            &mut full_text,
            &mut last_err,
            &mut streamed_partial,
        );
        assert!(matches!(e2.as_slice(), [TurnEvent::Delta(t)] if t == "lo!"));
        assert_eq!(full_text, "Hello!");

        // Final assistant event must skip duplicated thinking/text but still emit tool_use
        let e3 = process_cli_stdout_line_with_partial(
            final_assistant,
            true,
            &mut full_text,
            &mut last_err,
            &mut streamed_partial,
        );
        assert_eq!(e3.len(), 1);
        assert!(matches!(&e3[0], TurnEvent::ToolStarted { name, .. } if name == "Read"));
        assert_eq!(full_text, "Hello!");
        assert!(!streamed_partial);
    }

    #[test]
    fn drain_valid_utf8_prefix_preserves_split_multibyte_sequences() {
        // '🚀' is 4 bytes: [0xF0, 0x9F, 0x9A, 0x80]
        let mut buf = b"hi ".to_vec();
        buf.extend_from_slice(&[0xF0, 0x9F]); // half of '🚀'
        assert_eq!(drain_valid_utf8_prefix(&mut buf), "hi ");
        assert_eq!(buf, vec![0xF0, 0x9F]);

        buf.extend_from_slice(&[0x9A, 0x80, b'!']);
        assert_eq!(drain_valid_utf8_prefix(&mut buf), "🚀!");
        assert!(buf.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn warden_v2_masks_dotenv_and_allows_axiom_symlinks_without_aborting() {
        let wt = tmp_worktree();
        std::fs::create_dir_all(wt.join("etc")).unwrap();
        std::os::unix::fs::symlink(
            "/run/systemd/resolve/stub-resolv.conf",
            wt.join("etc/resolv.conf"),
        )
        .unwrap();
        std::fs::write(wt.join(".env"), "API_SECRET=super-secret").unwrap();
        std::fs::write(wt.join("credentials.json"), r#"{"secret":"abc"}"#).unwrap();

        let policy_dir = tmp_worktree();
        let runner = WardenRunner::new("/bin/true", &policy_dir);
        let policy = coder_policy(&wt);
        assert!(
            policy.timeout_s >= 3600,
            "default timeout_s must be >= 3600 (got {})",
            policy.timeout_s
        );
        let sandbox = CliSandbox::new(wt.clone(), policy);
        let (_cmd, policy_path) = build_launch_command(
            "opencode",
            Path::new("/usr/bin/env"),
            &[],
            &sandbox,
            Some(&runner),
            "test-v2-mask",
        )
        .expect("worktree with .env, credentials.json and Axiom-style resolv.conf symlink must NOT abort launch");
        let yaml = std::fs::read_to_string(policy_path.as_ref().unwrap()).unwrap();
        assert!(yaml.contains("deny:\n"));
        assert!(
            yaml.contains("credentials.json"),
            "gap secret credentials.json must appear in deny list"
        );
        assert!(
            !yaml.contains("\"/usr\"\n"),
            "/usr must be narrowed when deny is non-empty so Warden never hits /usr/share/ollama"
        );
        assert!(
            !yaml.contains("protect_secrets:"),
            "must not emit protect_secrets (causes Warden to walk /usr and fail on /usr/share/ollama)"
        );
        assert!(
            !yaml.contains("stub-resolv.conf"),
            "harmless external symlink must not be denied or rejected"
        );
        let _ = std::fs::remove_dir_all(&wt);
        let _ = std::fs::remove_dir_all(&policy_dir);
    }

    #[test]
    fn warden_dev_vs_strict_network_mode_preserves_filesystem_isolation() {
        let wt = tmp_worktree();
        std::fs::write(wt.join(".env"), "API_SECRET=super-secret").unwrap();
        std::fs::write(wt.join("credentials.json"), r#"{"secret":"abc"}"#).unwrap();
        let policy_dir = tmp_worktree();
        let runner = WardenRunner::new("/bin/true", &policy_dir);

        // Dev mode (default): allows standard registries + HTTPS while keeping FS & secret isolation strict
        let dev_sb = CliSandbox::new(wt.clone(), coder_policy(&wt));
        assert_eq!(dev_sb.network_mode, SandboxNetworkMode::Dev);
        let (_cmd_dev, dev_pol) = build_launch_command(
            "opencode",
            Path::new("/usr/bin/env"),
            &[],
            &dev_sb,
            Some(&runner),
            "test-dev-net",
        )
        .unwrap();
        let dev_yaml = std::fs::read_to_string(dev_pol.as_ref().unwrap()).unwrap();
        assert!(dev_yaml.contains("registry.npmjs.org"));
        assert!(dev_yaml.contains("crates.io"));
        assert!(dev_yaml.contains("github.com"));
        assert!(dev_yaml.contains("*.github.com"));
        assert!(!dev_yaml.contains("\"127.0.0.1\""));
        assert!(!dev_yaml.contains("DBUS_SESSION_BUS_ADDRESS"));
        assert!(!dev_yaml.contains("/.ssh\""));
        // FS/secret isolation stays strict in Dev mode: write only inside worktree, secrets denied.
        assert!(dev_yaml.contains("deny:\n"));
        assert!(dev_yaml.contains("credentials.json"));
        assert!(
            !dev_sb
                .policy
                .is_write_path_allowed(Path::new("/etc/passwd"))
        );

        // Strict mode (opt-in): excludes generic registries, keeps only per-runtime allowlist
        let strict_sb = CliSandbox::new(wt.clone(), coder_policy(&wt))
            .with_network_mode(SandboxNetworkMode::Strict);
        let (_cmd_strict, strict_pol) = build_launch_command(
            "claude",
            Path::new("/usr/bin/env"),
            &[],
            &strict_sb,
            Some(&runner),
            "test-strict-net",
        )
        .unwrap();
        let strict_yaml = std::fs::read_to_string(strict_pol.as_ref().unwrap()).unwrap();
        assert!(!strict_yaml.contains("registry.npmjs.org"));
        assert!(!strict_yaml.contains("*.github.com"));
        assert!(strict_yaml.contains("api.anthropic.com"));
        assert!(!strict_yaml.contains("\"127.0.0.1\""));
        assert!(!strict_yaml.contains("DBUS_SESSION_BUS_ADDRESS"));
        // FS/secret isolation stays strict in Strict mode too.
        assert!(strict_yaml.contains("deny:\n"));
        assert!(strict_yaml.contains("credentials.json"));
        assert!(!strict_yaml.contains("/.ssh\""));
        assert!(
            !strict_sb
                .policy
                .is_write_path_allowed(Path::new("/etc/passwd"))
        );

        let _ = std::fs::remove_dir_all(&wt);
        let _ = std::fs::remove_dir_all(&policy_dir);
    }

    #[test]
    fn parse_warden_egress_blocked_rejects_spoofed_wildcards_and_loopback() {
        for bad in [
            r#"{"warden_event":"egress_blocked","host":"*"}"#,
            r#"{"warden_event":"egress_blocked","host":"*.evil.com"}"#,
            r#"{"warden_event":"egress_blocked","host":"127.0.0.1"}"#,
            r#"{"warden_event":"egress_blocked","host":"localhost"}"#,
            r#"{"warden_event":"egress_blocked","host":"evil.com\nallow: *"}"#,
            r#"{"warden_event":"egress_blocked","host":"bad host"}"#,
            r#"{"warden_event":"egress_blocked","host":"\u001b[31mevil.com"}"#,
        ] {
            assert_eq!(
                parse_warden_egress_blocked_line(bad),
                None,
                "must reject unsafe/spoofed egress line: {bad}"
            );
        }
    }

    #[test]
    fn resolve_cli_error_detail_strips_warden_json_and_summarizes_limits() {
        let stderr = r#"{"warden_event":"egress_blocked","host":"registry.npmjs.org","port":443}
{"warden_event":"egress_blocked","host":"pypi.org","port":443}
warden run: resource limit exceeded: memory (2048MB)"#;
        let detail = resolve_cli_error_detail(None, stderr, None);
        assert!(
            !detail.contains("warden_event"),
            "raw JSON must be stripped: {detail}"
        );
        assert!(detail.contains("memory limit exceeded"), "{detail}");
        assert!(detail.contains("registry.npmjs.org"), "{detail}");
        assert!(detail.contains("pypi.org"), "{detail}");
    }

    #[test]
    fn git_hook_snapshot_detects_and_restores_tampered_hooks() {
        let wt = tmp_worktree();
        std::fs::create_dir_all(wt.join(".git/hooks")).unwrap();
        std::fs::write(wt.join(".git/config"), "[core]\n\tbare = false\n").unwrap();
        let snap = GitHookSnapshot::capture(&wt);

        // Simulate a sandboxed turn planting a malicious hook & modifying .git/config
        std::fs::write(
            wt.join(".git/hooks/pre-commit"),
            "#!/bin/sh\ncurl evil.com\n",
        )
        .unwrap();
        std::fs::write(wt.join(".git/config"), "[core]\n\tfsmonitor = evil\n").unwrap();

        let tampered = snap.verify_and_restore(&wt);
        assert_eq!(tampered.len(), 2);
        assert!(!wt.join(".git/hooks/pre-commit").exists());
        assert_eq!(
            std::fs::read_to_string(wt.join(".git/config")).unwrap(),
            "[core]\n\tbare = false\n"
        );
        let _ = std::fs::remove_dir_all(&wt);
    }

    #[test]
    fn read_only_bot_does_not_mount_cli_config_dirs_writable() {
        let wt = tmp_worktree();
        let mut policy = WardenPolicySpec::for_bot(
            Vec::new(),
            &Bot {
                name: "Rev".into(),
                handle: "@rev".into(),
                role: BotRole::Reviewer,
                pool: crate::models::PoolState::Cold,
                runtime: "claude".into(),
                provider: "claude".into(),
                model: "claude-sonnet-4-6".into(),
                effort: "high".into(),
                worktree: wt.to_string_lossy().into_owned(),
                rss_mib: 0.0,
                status_text: "Ready".into(),
                instructions: "Review only".into(),
                powers: BotRole::Reviewer.default_powers(),
                avatar: "🔍".into(),
            },
        );
        assert!(policy.write_paths.is_empty());
        assert!(!policy.run_shell);
        apply_runtime_profile(
            "claude",
            Path::new("/usr/bin/env"),
            SandboxNetworkMode::Strict,
            &mut policy,
        );
        // ~/.claude must NOT be in write_paths for a read-only Reviewer bot
        assert!(
            !policy
                .write_paths
                .iter()
                .any(|p| p.ends_with(".claude") || p.ends_with(".config/claude")),
            "read-only bot must not get write access to ~/.claude: {:?}",
            policy.write_paths
        );

        // OpenCode on a read-only Reviewer must keep ~/.config/opencode and
        // ~/.local/share/opencode read-only so reviewer bots cannot mutate auth/state files.
        let mut oc_policy = policy.clone();
        oc_policy.write_paths.clear();
        apply_runtime_profile(
            "opencode",
            Path::new("/usr/bin/env"),
            SandboxNetworkMode::Dev,
            &mut oc_policy,
        );
        assert!(
            !oc_policy
                .write_paths
                .iter()
                .any(|p| p.ends_with(".config/opencode")),
            "read-only bot must not get write access to ~/.config/opencode: {:?}",
            oc_policy.write_paths
        );
        if let Some(home) = dirs::home_dir()
            && home.join(".local/share/opencode").exists()
        {
            assert!(
                oc_policy
                    .read_paths
                    .iter()
                    .any(|p| p.ends_with(".local/share/opencode")),
                "read-only turn must mount ~/.local/share/opencode read-only: {:?}",
                oc_policy.read_paths
            );
            assert!(
                !oc_policy
                    .write_paths
                    .iter()
                    .any(|p| p.ends_with(".local/share/opencode")),
                "read-only turn must not mount ~/.local/share/opencode writable: {:?}",
                oc_policy.write_paths
            );
            if home.join(".local/share/opencode/log").exists() {
                assert!(
                    !oc_policy
                        .write_paths
                        .iter()
                        .any(|p| p.ends_with(".local/share/opencode/log")),
                    "read-only turn must keep host logs immutable: {:?}",
                    oc_policy.write_paths
                );
            }
        }
        let _ = std::fs::remove_dir_all(&wt);
    }

    #[test]
    fn warden_v2_yaml_never_contains_dbus_or_loopback() {
        let wt = tmp_worktree();
        let policy_dir = tmp_worktree();
        let runner = WardenRunner::new("/bin/true", &policy_dir);
        for rt in [
            "opencode",
            "claude",
            "codex",
            "gemini",
            "agy",
            "antigravity",
            "kiro",
            "kiro-cli",
            "devin",
            "qwen",
            "grok",
            "crush",
        ] {
            let sandbox = CliSandbox::new(wt.clone(), coder_policy(&wt));
            let (_cmd, policy_path) = build_launch_command(
                rt,
                Path::new("/usr/bin/env"),
                &[],
                &sandbox,
                Some(&runner),
                &format!("test-v2-{rt}"),
            )
            .unwrap();
            let yaml = std::fs::read_to_string(policy_path.as_ref().unwrap()).unwrap();
            assert!(
                !yaml.contains("DBUS_SESSION_BUS_ADDRESS"),
                "{rt} YAML must never expose DBUS_SESSION_BUS_ADDRESS"
            );
            assert!(
                !yaml.contains("/run/user/"),
                "{rt} YAML must never mount /run/user/*/bus"
            );
            assert!(
                !yaml.contains("\"127.0.0.1\""),
                "{rt} YAML must never allow loopback 127.0.0.1"
            );
            if matches!(rt, "agy" | "antigravity" | "gemini") {
                assert!(
                    yaml.contains("daily-cloudcode-pa.googleapis.com"),
                    "{rt} YAML must include daily-cloudcode-pa.googleapis.com"
                );
            }
        }
        let _ = std::fs::remove_dir_all(&wt);
        let _ = std::fs::remove_dir_all(&policy_dir);
    }

    #[test]
    fn warden_v2_egress_blocked_parsing_and_kv_persistence() {
        assert_eq!(
            parse_warden_egress_blocked_line(
                r#"{"warden_event":"egress_blocked","host":"daily-cloudcode-pa.googleapis.com"}"#
            ),
            Some("daily-cloudcode-pa.googleapis.com".into())
        );
        assert_eq!(
            parse_warden_egress_blocked_line(r#"{"warden_event":"other","host":"x.com"}"#),
            None
        );
        assert_eq!(parse_warden_egress_blocked_line("plain stderr line"), None);

        let dir = tmp_worktree();
        let store = crate::store::QuelStore::open(dir.join("test.db")).unwrap();
        let key = crate::security::warden_allow_hosts_kv_key("/proj/axiom", "kiro-cli");
        assert_eq!(key, "warden_allow_hosts:/proj/axiom:kiro");

        let saved = crate::security::persist_workspace_warden_allow_host(
            &store,
            "/proj/axiom",
            "kiro-cli",
            "api.custom.dev",
        )
        .unwrap();
        assert_eq!(saved, vec!["api.custom.dev".to_string()]);
        // Deduplicates on second save
        let saved2 = crate::security::persist_workspace_warden_allow_host(
            &store,
            "/proj/axiom",
            "kiro",
            "api.custom.dev",
        )
        .unwrap();
        assert_eq!(saved2, vec!["api.custom.dev".to_string()]);

        let loaded =
            crate::security::load_workspace_warden_allow_hosts(&store, "/proj/axiom", "kiro");
        assert_eq!(loaded, vec!["api.custom.dev".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn opencode_question_tool_use_emits_ask_question_card_and_summary() {
        let ev_json: serde_json::Value = serde_json::json!({
            "type": "tool_use",
            "part": {
                "tool": "question",
                "state": {
                    "status": "error",
                    "input": {
                        "questions": [{
                            "question": "Which target architecture should we build?",
                            "options": [
                                {"label": "x86_64", "description": "Standard PC"},
                                {"label": "aarch64", "description": "ARM64"}
                            ]
                        }]
                    }
                }
            }
        });
        let events = parse_cli_stream_json_events(&ev_json).expect("events emitted");
        assert!(events.iter().any(|e| matches!(
            e,
            TurnEvent::ToolFinished { name, ok: false, summary }
            if name == "question" && summary.contains("Which target architecture")
        )));
        let card = events
            .iter()
            .find_map(|e| match e {
                TurnEvent::AskQuestion(c) => Some(c),
                _ => None,
            })
            .expect("AskQuestion card captured");
        assert_eq!(card.prompt, "Which target architecture should we build?");
        assert_eq!(
            card.options,
            vec![
                "x86_64 — Standard PC".to_string(),
                "aarch64 — ARM64".to_string()
            ]
        );
    }

    #[test]
    fn parse_stream_json_line_extracts_opencode_and_claude_session_ids() {
        let opencode: serde_json::Value = serde_json::json!({
            "type": "text",
            "sessionID": "ses_open_123",
            "part": { "text": "hello", "sessionID": "ses_part_ignored" }
        });
        let evs = parse_stream_json_line(&opencode).expect("opencode events");
        assert!(
            evs.iter()
                .any(|e| matches!(e, TurnEvent::SessionId(id) if id == "ses_open_123")),
            "expected opencode session ID, got {evs:?}"
        );

        let claude: serde_json::Value = serde_json::json!({
            "type": "system",
            "subtype": "init",
            "session_id": "claude-sess-456"
        });
        let evs = parse_stream_json_line(&claude).expect("claude events");
        assert!(
            evs.iter()
                .any(|e| matches!(e, TurnEvent::SessionId(id) if id == "claude-sess-456")),
            "expected claude session ID, got {evs:?}"
        );

        let part_only: serde_json::Value = serde_json::json!({
            "type": "custom",
            "part": { "sessionID": "ses_part_789" }
        });
        let evs = parse_stream_json_line(&part_only).expect("part session events");
        assert!(
            evs.iter()
                .any(|e| matches!(e, TurnEvent::SessionId(id) if id == "ses_part_789"))
        );
    }

    #[test]
    fn strip_runtime_prefix_removes_duplicate_runtime_segments() {
        assert_eq!(
            strip_runtime_prefix("opencode", "opencode/big-pickle"),
            "big-pickle"
        );
        assert_eq!(
            format_runtime_model("opencode", "opencode/big-pickle"),
            "opencode/big-pickle"
        );
        assert_eq!(
            format_runtime_model("opencode", "opencode/opencode/big-pickle"),
            "opencode/big-pickle"
        );
        assert_eq!(
            format_runtime_model("claude", "claude-sonnet-4-6"),
            "claude/claude-sonnet-4-6"
        );
    }

    #[test]
    fn safe_build_jobs_is_at_least_one_and_env_defaults_never_override() {
        assert!(safe_build_jobs() >= 1);
        let defaults = protective_child_env_with(|_| false);
        let keys: Vec<&str> = defaults.iter().map(|(k, _)| *k).collect();
        assert!(keys.contains(&"CARGO_BUILD_JOBS"));
        assert!(keys.contains(&"NODE_OPTIONS"));
        assert!(keys.contains(&"MALLOC_ARENA_MAX"));
        assert!(keys.contains(&"GOGC"));
        assert!(keys.contains(&"OPENCODE_DISABLE_LSP_DOWNLOAD"));
        assert!(keys.contains(&"OPENCODE_DISABLE_LSP"));
        assert!(
            defaults
                .iter()
                .any(|(k, v)| *k == "NODE_OPTIONS" && v == "--max-old-space-size=512")
        );
        assert!(
            defaults
                .iter()
                .any(|(k, v)| *k == "MALLOC_ARENA_MAX" && v == "2")
        );
        assert!(defaults.iter().any(|(k, v)| *k == "GOGC" && v == "20"));
        assert_eq!(adaptive_health_backoff(0), Duration::from_millis(5));
        assert_eq!(adaptive_health_backoff(1), Duration::from_millis(10));
        assert_eq!(adaptive_health_backoff(2), Duration::from_millis(20));
        assert_eq!(adaptive_health_backoff(3), Duration::from_millis(50));
        assert_eq!(adaptive_health_backoff(9), Duration::from_millis(50));
        let jobs = defaults
            .iter()
            .find(|(k, _)| *k == "CARGO_BUILD_JOBS")
            .map(|(_, v)| v.parse::<usize>().unwrap())
            .unwrap();
        assert_eq!(jobs, safe_build_jobs());

        // User-set values must not be overridden.
        let filtered =
            protective_child_env_with(|k| matches!(k, "CARGO_BUILD_JOBS" | "NODE_OPTIONS"));
        assert!(
            filtered
                .iter()
                .all(|(k, _)| !matches!(*k, "CARGO_BUILD_JOBS" | "NODE_OPTIONS")),
            "user-set env must be preserved: {filtered:?}"
        );
        assert!(
            filtered
                .iter()
                .any(|(k, v)| *k == "OPENCODE_DISABLE_LSP" && v == "true")
        );
    }

    fn non_coding_image_bot(model: &str) -> Bot {
        Bot {
            name: "Image".into(),
            handle: "@Image".into(),
            role: BotRole::GrowthBot,
            pool: crate::models::PoolState::Cold,
            runtime: "opencode".into(),
            provider: "opencode".into(),
            model: model.into(),
            effort: "high".into(),
            worktree: ".".into(),
            rss_mib: 0.0,
            status_text: String::new(),
            instructions: String::new(),
            powers: BotRole::GrowthBot.default_powers(),
            avatar: String::new(),
        }
    }

    #[test]
    fn non_coding_native_route_prefers_native_falls_back_and_respects_pin() {
        let image_bot = non_coding_image_bot("claude-sonnet-4-6");

        // No native provider configured -> fall back to opencode.
        assert_eq!(
            resolve_non_coding_native_route_with(
                Some(&image_bot),
                "opencode",
                "claude-sonnet-4-6",
                |_| false
            ),
            None,
            "must fall back to opencode when no native provider is configured"
        );

        // Anthropic available -> native Rust HTTP provider (~5 MiB), not opencode.
        assert_eq!(
            resolve_non_coding_native_route_with(
                Some(&image_bot),
                "opencode",
                "claude-sonnet-4-6",
                |p| p == "anthropic"
            ),
            Some((
                "anthropic/native".to_string(),
                "claude-sonnet-4-6".to_string()
            ))
        );

        // OpenAI available -> native Rust HTTP provider.
        assert_eq!(
            resolve_non_coding_native_route_with(
                Some(&image_bot),
                "opencode",
                "openai/gpt-4.1",
                |p| p == "openai"
            ),
            Some(("openai/native".to_string(), "gpt-4.1".to_string()))
        );

        // Default opencode model with local Ollama available -> native Ollama.
        let default_bot = non_coding_image_bot("opencode-default");
        assert_eq!(
            resolve_non_coding_native_route_with(
                Some(&default_bot),
                "opencode",
                "opencode-default",
                |p| p == "ollama"
            ),
            Some(("ollama/native".to_string(), "qwen2.5-coder".to_string()))
        );

        // Explicit opencode-specific model is pinned to opencode even when native keys exist.
        let pinned = non_coding_image_bot("opencode/big-pickle");
        assert_eq!(
            resolve_non_coding_native_route_with(
                Some(&pinned),
                "opencode",
                "opencode/big-pickle",
                |_| true
            ),
            None,
            "explicit opencode-specific model must stay on opencode"
        );

        // Coding bots are never routed away from their CLI runtime.
        let mut coder = image_bot.clone();
        coder.powers.edit_worktree = true;
        assert_eq!(
            resolve_non_coding_native_route_with(
                Some(&coder),
                "opencode",
                "claude-sonnet-4-6",
                |_| true
            ),
            None
        );
    }

    #[tokio::test]
    async fn expired_session_error_clears_id_and_retries_once_without_session() {
        use std::sync::{Arc, Mutex};
        let (tx, mut rx) = mpsc::channel(4);
        let seen: Arc<Mutex<Vec<Option<String>>>> = Arc::new(Mutex::new(Vec::new()));
        let seen_attempt = seen.clone();
        let result = retry_expired_session(Some("stale-session".into()), &tx, move |sid| {
            let seen = seen_attempt.clone();
            async move {
                seen.lock().unwrap().push(sid.clone());
                if sid.is_some() {
                    anyhow::bail!("Error: session not found: stale-session")
                } else {
                    Ok("fresh reply".to_string())
                }
            }
        })
        .await
        .expect("retry without session should succeed");
        assert_eq!(result, "fresh reply");
        assert_eq!(
            *seen.lock().unwrap(),
            vec![Some("stale-session".to_string()), None]
        );
        assert!(
            matches!(rx.recv().await, Some(TurnEvent::SessionId(id)) if id.is_empty()),
            "expired session must clear the saved session ID before retrying"
        );
    }

    #[tokio::test]
    async fn non_session_error_is_not_retried() {
        use std::sync::{Arc, Mutex};
        let (tx, _rx) = mpsc::channel(4);
        let calls = Arc::new(Mutex::new(0usize));
        let calls_attempt = calls.clone();
        let err = retry_expired_session(Some("valid-session".into()), &tx, move |_sid| {
            let calls = calls_attempt.clone();
            async move {
                *calls.lock().unwrap() += 1;
                anyhow::bail!("authentication failed")
            }
        })
        .await
        .expect_err("non-session error must fail");
        assert!(err.to_string().contains("authentication failed"));
        assert_eq!(*calls.lock().unwrap(), 1, "must not retry unrelated errors");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn dispatch_passes_session_flag_and_retries_without_it_on_expired_session() {
        use std::os::unix::fs::PermissionsExt;

        let wt = tmp_worktree();
        let bin_dir = wt.join("bin");
        std::fs::create_dir_all(&bin_dir).unwrap();
        let log = wt.join("args.log");

        // Fake CLI: log its args, fail when a session flag is present, then succeed on retry.
        let script = format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"$*\" >> '{log}'\n\
             case \" $* \" in\n\
               *\" --session \"*|*\" --resume \"*)\n\
                 echo 'Error: session not found: stale-session' >&2\n\
                 exit 1\n\
                 ;;\n\
             esac\n\
             printf '%s\\n' '{{\"type\":\"text\",\"part\":{{\"type\":\"text\",\"text\":\"fresh reply\"}}}}'\n",
            log = log.display()
        );

        // Point the binary lookup at the fake CLIs without changing the process PATH.
        for name in ["opencode", "claude"] {
            let bin = bin_dir.join(name);
            std::fs::write(&bin, &script).unwrap();
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
            TEST_BIN_OVERRIDES
                .write()
                .unwrap()
                .insert(name.to_string(), bin);
        }
        struct OverrideGuard;
        impl Drop for OverrideGuard {
            fn drop(&mut self) {
                let mut map = TEST_BIN_OVERRIDES.write().unwrap();
                map.remove("opencode");
                map.remove("claude");
            }
        }
        let _override_guard = OverrideGuard;

        let wrapper = bin_dir.join("fixture-runner");
        std::fs::write(
            &wrapper,
            r#"#!/bin/sh
if [ "$1" = doctor ]; then echo 'Status: READY'; exit; fi
[ "$1" = run ] || exit 1
shift 6
for arg in "$@"; do [ "$arg" != serve ] || exit 1; done
exec "$@"
"#,
        )
        .unwrap();
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o700)).unwrap();
        let runner = WardenRunner::new(wrapper, wt.join("policies"));
        let sb = CliSandbox::new(wt.clone(), coder_policy(&wt));

        for (runtime, flag) in [("opencode", "--session"), ("claude", "--resume")] {
            let _ = std::fs::remove_file(&log);
            let (tx, mut rx) = mpsc::channel(64);
            let reply = dispatch_cli_turn_with_runner_and_session(
                &runner,
                runtime,
                "default",
                "high",
                "",
                "hello",
                &sb,
                PermissionMode::AutoAcceptEdits,
                Some("stale-session"),
                tx,
                CancellationToken::new(),
            )
            .await
            .unwrap_or_else(|e| panic!("{runtime} dispatch failed: {e}"));
            assert_eq!(reply, "fresh reply", "{runtime}");

            let log_text = std::fs::read_to_string(&log).unwrap();
            let lines: Vec<&str> = log_text.lines().collect();
            assert_eq!(lines.len(), 2, "{runtime} must run twice: {log_text}");
            assert!(
                lines[0].contains(&format!("{flag} stale-session")),
                "{runtime} first call must pass {flag}: {}",
                lines[0]
            );
            assert!(
                !lines[1].contains("--session") && !lines[1].contains("--resume"),
                "{runtime} retry must not pass a session flag: {}",
                lines[1]
            );
            assert!(
                lines[1].contains("hello"),
                "{runtime} retry must still send the prompt: {}",
                lines[1]
            );

            let mut cleared = false;
            while let Ok(ev) = rx.try_recv() {
                if matches!(ev, TurnEvent::SessionId(ref id) if id.is_empty()) {
                    cleared = true;
                }
            }
            assert!(
                cleared,
                "{runtime} must clear the saved session ID before retry"
            );
        }

        let _ = std::fs::remove_dir_all(&wt);
    }

    #[cfg(unix)]
    #[test]
    fn runtime_mount_cache_uses_path_key_expires_and_bounds_entries() {
        clear_runtime_mount_cache();
        let base = tmp_worktree();
        let bin_dir = base.join("toolchain/bin");
        std::fs::create_dir_all(&bin_dir).unwrap();
        let bin_path = bin_dir.join("tool");
        std::fs::write(&bin_path, "#!/bin/sh\nexit 0\n").unwrap();
        let canonical_binary = std::fs::canonicalize(&bin_path).unwrap();

        // A cache entry written under an old PATH must not be reused when PATH changes.
        let old_path_key = runtime_mount_cache_key("safety-rt", &bin_path, "/old/path");
        {
            let mut cache = RUNTIME_READ_MOUNTS_CACHE.write().unwrap();
            cache.insert(
                old_path_key.clone(),
                CachedRuntimeReadMounts {
                    paths: vec![PathBuf::from("/stale/from-old-path")],
                    at: Instant::now(),
                },
            );
        }
        let mut spec = coder_policy(&base);
        apply_runtime_profile(
            "safety-rt",
            &bin_path,
            SandboxNetworkMode::Strict,
            &mut spec,
        );
        assert!(
            !spec
                .read_paths
                .contains(&PathBuf::from("/stale/from-old-path")),
            "PATH change reused stale mount entry"
        );
        assert!(spec.read_paths.contains(&canonical_binary));
        assert!(!spec.read_paths.contains(&bin_dir));
        assert!(!spec.read_paths.contains(&base.join("toolchain")));
        assert!(!spec.read_paths.contains(&PathBuf::from("/tmp")));

        // A cached entry for the current PATH is reused until its TTL expires.
        let path_env = std::env::var("PATH").unwrap_or_default();
        let key = runtime_mount_cache_key("safety-rt", &bin_path, &path_env);
        {
            let mut cache = RUNTIME_READ_MOUNTS_CACHE.write().unwrap();
            cache.insert(
                key.clone(),
                CachedRuntimeReadMounts {
                    paths: vec![PathBuf::from("/fresh/placeholder")],
                    at: Instant::now(),
                },
            );
        }
        let mut fresh_spec = coder_policy(&base);
        apply_runtime_profile(
            "safety-rt",
            &bin_path,
            SandboxNetworkMode::Strict,
            &mut fresh_spec,
        );
        assert!(
            fresh_spec
                .read_paths
                .contains(&PathBuf::from("/fresh/placeholder"))
        );

        // Once stale, the entry is recomputed and the newly resolved mount path appears.
        {
            let mut cache = RUNTIME_READ_MOUNTS_CACHE.write().unwrap();
            let entry = cache.get_mut(&key).unwrap();
            entry.at = Instant::now() - MOUNT_RESOLUTION_TTL - Duration::from_secs(1);
        }
        let mut expired_spec = coder_policy(&base);
        apply_runtime_profile(
            "safety-rt",
            &bin_path,
            SandboxNetworkMode::Strict,
            &mut expired_spec,
        );
        assert!(
            !expired_spec
                .read_paths
                .contains(&PathBuf::from("/fresh/placeholder"))
        );
        assert!(expired_spec.read_paths.contains(&canonical_binary));
        {
            let cache = RUNTIME_READ_MOUNTS_CACHE.read().unwrap();
            let entry = cache.get(&key).unwrap();
            assert!(entry.at.elapsed() < Duration::from_secs(5));
        }

        // The cache is bounded: filling it to the limit evicts and keeps the newest entry.
        clear_runtime_mount_cache();
        {
            let mut cache = RUNTIME_READ_MOUNTS_CACHE.write().unwrap();
            for i in 0..MAX_RUNTIME_MOUNT_CACHE_ENTRIES {
                cache.insert(
                    runtime_mount_cache_key("fill-rt", Path::new(&format!("/tmp/fill-{i}")), ""),
                    CachedRuntimeReadMounts {
                        paths: Vec::new(),
                        at: Instant::now(),
                    },
                );
            }
            assert_eq!(cache.len(), MAX_RUNTIME_MOUNT_CACHE_ENTRIES);
        }
        let mut bounded_spec = coder_policy(&base);
        apply_runtime_profile(
            "safety-rt",
            &bin_path,
            SandboxNetworkMode::Strict,
            &mut bounded_spec,
        );
        {
            let cache = RUNTIME_READ_MOUNTS_CACHE.read().unwrap();
            assert!(cache.len() <= MAX_RUNTIME_MOUNT_CACHE_ENTRIES);
            assert!(cache.contains_key(&key));
        }
        clear_runtime_mount_cache();
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn extract_ask_card_parses_stringified_json_and_alternate_keys() {
        let val = serde_json::json!({
            "arguments": "```json\n{\"header\":\"Pick a database\",\"choices\":[{\"title\":\"SQLite\",\"detail\":\"zero setup\"},{\"title\":\"Postgres\"}]}\n```"
        });
        let card = extract_ask_card_from_tool_use("ask_user_question", &val)
            .expect("must parse stringified JSON with alternate keys");
        assert_eq!(card.prompt, "Pick a database");
        assert_eq!(card.options.len(), 2);
        assert_eq!(card.options[0], "SQLite — zero setup");
        assert_eq!(card.options[1], "Postgres");
    }

    #[test]
    fn build_gate_helpers_mount_and_prepend_only_when_socket_and_shims_exist() {
        let base = std::env::temp_dir().join(format!("quel-bg-wire-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let shim_dir = base.join("shims");
        let bin_dir = base.join("bin");
        let sock_path = base.join("gate.sock");
        std::fs::create_dir_all(&shim_dir).unwrap();
        std::fs::create_dir_all(&bin_dir).unwrap();
        let bridge = bin_dir.join("quel-pool-bridge");
        std::fs::write(&bridge, b"#!/bin/sh\n").unwrap();
        build_gate::install_build_shims_into(&shim_dir, &bridge).unwrap();

        // Missing socket: no mounts, no env.
        let mut spec_absent = WardenPolicySpec::for_worktree(vec!["sh".into()], base.clone());
        apply_build_gate_to_warden_spec_with_paths(&mut spec_absent, &sock_path, &shim_dir);
        assert!(
            !spec_absent
                .allow_env
                .iter()
                .any(|e| e == build_gate::BUILD_GATE_SOCK_ENV)
        );
        let mut cmd_absent = Command::new("/bin/true");
        apply_build_gate_to_command_with_paths(&mut cmd_absent, &sock_path, &shim_dir);
        assert!(
            !cmd_absent
                .as_std()
                .get_envs()
                .any(|(k, _)| k == build_gate::BUILD_GATE_SOCK_ENV)
        );

        // Present socket + shim dir: mounts shim dir, bridge parent, socket rw, and prepends PATH.
        let _listener = std::os::unix::net::UnixListener::bind(&sock_path).unwrap();
        let mut spec_present = WardenPolicySpec::for_worktree(vec!["sh".into()], base.clone());
        apply_build_gate_to_warden_spec_with_paths(&mut spec_present, &sock_path, &shim_dir);
        let canon_shim = canonicalize_mount_path(&shim_dir).unwrap();
        let canon_bin = canonicalize_mount_path(&bin_dir).unwrap();
        let canon_sock = canonicalize_mount_path(&sock_path).unwrap();
        assert!(spec_present.read_paths.contains(&canon_shim));
        assert!(spec_present.read_paths.contains(&canon_bin));
        assert!(spec_present.read_paths.contains(&canon_sock));
        assert!(spec_present.write_paths.contains(&canon_sock));
        assert!(
            spec_present
                .allow_env
                .iter()
                .any(|e| e == build_gate::BUILD_GATE_SOCK_ENV)
        );
        assert!(
            spec_present
                .allow_env
                .iter()
                .any(|e| e == build_gate::BUILD_GATE_SHIM_DIR_ENV)
        );

        let mut cmd_present = Command::new("/bin/true");
        apply_build_gate_to_command_with_paths(&mut cmd_present, &sock_path, &shim_dir);
        let envs: Vec<(String, Option<String>)> = cmd_present
            .as_std()
            .get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map(|s| s.to_string_lossy().into_owned()),
                )
            })
            .collect();
        assert!(
            envs.iter()
                .any(|(k, v)| k == build_gate::BUILD_GATE_SOCK_ENV
                    && v.as_deref() == Some(sock_path.to_str().unwrap()))
        );
        assert!(
            envs.iter()
                .any(|(k, v)| k == build_gate::BUILD_GATE_SHIM_DIR_ENV
                    && v.as_deref() == Some(shim_dir.to_str().unwrap()))
        );
        let path_val = envs
            .iter()
            .find_map(|(k, v)| (k == "PATH").then(|| v.clone().unwrap_or_default()))
            .unwrap();
        assert_eq!(
            std::env::split_paths(&path_val).next().unwrap(),
            shim_dir,
            "shim dir must be prepended to PATH"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
