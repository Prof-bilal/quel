pub mod model_sync;
pub mod slm_boost;
pub mod tier1_http;

use crate::models::{Bot, BotRole, PermissionMode, ProviderEntry, RuntimeStatus, SkillItem};
use crate::security::{WardenError, WardenPolicySpec, WardenRunner, canonicalize_mount_path};
use crate::traits::TurnEvent;
use anyhow::Result;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Comprehensive scanner for installed local AI agents & CLIs on the user's PC.
pub fn probe_local_runtimes() -> Vec<RuntimeStatus> {
    let specs: &[(&str, &[&str], &str)] = &[
        ("claude", &["claude"], "Tier-2 PTY"),
        ("codex", &["codex"], "Tier-2 PTY"),
        ("gemini", &["gemini"], "Tier-2 ACP"),
        ("devin", &["devin"], "Tier-2 ACP"),
        ("kiro", &["kiro-cli", "kiro"], "Tier-2 CLI"),
        ("agy", &["agy", "antigravity"], "Tier-2 CLI"),
        ("opencode", &["opencode"], "Tier-2 CLI"),
        ("copilot", &["copilot", "gh-copilot"], "Tier-2 CLI"),
        ("cursor-agent", &["cursor-agent"], "Tier-2 CLI"),
        ("qwen", &["qwen"], "Tier-2 CLI"),
        ("grok", &["grok"], "Tier-2 CLI"),
        ("crush", &["crush"], "Tier-2 CLI"),
        ("kimi", &["kimi"], "Tier-2 CLI"),
        ("deepseek", &["dsh", "deepseek"], "Tier-2 CLI"),
        ("freebuff", &["freebuff"], "Tier-2 PTY"),
        ("ollama", &["ollama"], "Tier-1 Local"),
    ];

    specs
        .iter()
        .map(|(display_name, bins, tier)| {
            let t0 = Instant::now();
            let found = bins.iter().find_map(|b| find_in_path(b));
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
                name: (*display_name).into(),
                version,
                detected,
                latency_ms,
                tier: (*tier).into(),
            }
        })
        .collect()
}

/// Build real `/providers` entries from detected local runtimes + Ollama.
pub fn build_live_providers(runtimes: &[RuntimeStatus]) -> Vec<ProviderEntry> {
    runtimes
        .iter()
        .filter(|r| r.detected)
        .map(|r| ProviderEntry {
            name: r.name.clone(),
            key_status: if r.name == "ollama" {
                "Local daemon".into()
            } else {
                "CLI Ready".into()
            },
            storage: r.tier.clone(),
            default_model: default_model_for_provider(&r.name).into(),
            healthy: true,
        })
        .collect()
}

pub fn default_model_for_provider(provider: &str) -> &'static str {
    match provider.to_lowercase().as_str() {
        "claude" => "claude-sonnet-4-6",
        "codex" => "gpt-5-codex",
        "gemini" => "gemini-2.5-pro",
        "devin" | "devin acp" => "devin-default",
        "kiro" | "kiro-cli" => "kiro-auto",
        "agy" | "antigravity" => "gemini-4-neon",
        "opencode" => "opencode-default",
        "freebuff" => "freebuff-tty",
        "ollama" | "ollama/native" => "qwen2.5-coder",
        _ => "default",
    }
}

pub fn models_for_provider(provider: &str) -> Vec<&'static str> {
    match provider.to_lowercase().as_str() {
        "claude" => vec![
            "claude-sonnet-4-6",
            "claude-opus-4-6",
            "claude-haiku-4-5",
            "claude-sonnet-4",
            "claude-opus-4",
            "default",
        ],
        "codex" => vec![
            "gpt-5-codex",
            "gpt-5.4",
            "gpt-5",
            "o3",
            "o4-mini",
            "default",
        ],
        "gemini" => vec![
            "gemini-2.5-pro",
            "gemini-2.5-flash",
            "gemini-2.5-flash-lite",
            "default",
        ],
        "devin" | "devin acp" => vec!["devin-default", "claude-sonnet-4-6", "gpt-5", "default"],
        "kiro" | "kiro-cli" => vec![
            "kiro-auto",
            "claude-sonnet-4-6",
            "claude-haiku-4-5",
            "default",
        ],
        "agy" | "antigravity" => vec![
            "gemini-4-neon",
            "gemini-2.5-pro",
            "claude-sonnet-4-6",
            "default",
        ],
        "opencode" => vec![
            "opencode-default",
            "claude-sonnet-4-6",
            "gpt-5-codex",
            "default",
        ],
        "freebuff" => vec!["freebuff-tty (interactive terminal)"],
        "ollama" | "ollama/native" => {
            vec!["qwen2.5-coder:14b", "llama3.3", "deepseek-r1", "default"]
        }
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

/// Read the raw `SKILL.md` contents for a `$skill-name` mention to inject on demand.
pub fn load_local_skill_content(skill_name: &str) -> Option<String> {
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
    /// `true` => fail closed when `warden doctor` is not READY. `false` => run on the host with a
    /// visible `[UNSANDBOXED — install warden]` banner.
    pub require_warden: bool,
}

impl CliSandbox {
    /// `require_warden` defaults to `true` for policies that can write the worktree or run a shell.
    pub fn new(worktree: PathBuf, policy: WardenPolicySpec) -> Self {
        let require_warden = policy.requires_warden();
        Self {
            worktree,
            policy,
            require_warden,
        }
    }

    /// Explicit user opt-in (`--allow-unsandboxed`) to run without Warden when it is unavailable.
    pub fn allow_unsandboxed(mut self, allow: bool) -> Self {
        if allow {
            self.require_warden = false;
        }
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
    let flag = match rt_lower {
        "claude" | "agy" | "antigravity" | "devin" | "devin acp" | "kiro" | "kiro-cli" => "--model",
        "gemini" | "codex" | "opencode" | "qwen" | "grok" => "-m",
        _ => return,
    };
    args.push(flag.into());
    args.push(model.to_string());
}

/// Network hosts, env vars and config dirs each CLI needs to reach its own login/API.
fn apply_runtime_profile(rt_lower: &str, bin_path: &Path, spec: &mut WardenPolicySpec) {
    let (hosts, env, home_dirs): (&[&str], &[&str], &[&str]) = match rt_lower {
        "claude" => (
            &[
                "api.anthropic.com",
                "claude.ai",
                "platform.claude.com",
                "statsig.anthropic.com",
                "console.anthropic.com",
            ],
            &[
                "ANTHROPIC_API_KEY",
                "ANTHROPIC_BASE_URL",
                "ANTHROPIC_AUTH_TOKEN",
                "CLAUDE_CODE_OAUTH_TOKEN",
                "CLAUDE_CONFIG_DIR",
            ],
            &[
                ".claude",
                ".claude.json",
                ".config/claude",
                ".cache/claude",
                ".local/share/claude",
                ".local/state/claude",
            ],
        ),
        "codex" => (
            &["api.openai.com", "chatgpt.com", "auth.openai.com"],
            &[
                "OPENAI_API_KEY",
                "OPENAI_BASE_URL",
                "OPENAI_ORG_ID",
                "OPENAI_PROJECT_ID",
                "CODEX_HOME",
            ],
            &[
                ".codex",
                ".config/codex",
                ".cache/codex",
                ".local/share/codex",
                ".local/state/codex",
            ],
        ),
        "gemini" => (
            &[
                "generativelanguage.googleapis.com",
                "oauth2.googleapis.com",
                "cloudcode-pa.googleapis.com",
                "www.googleapis.com",
                "accounts.google.com",
                "aiplatform.googleapis.com",
                "play.googleapis.com",
            ],
            &[
                "GEMINI_API_KEY",
                "GOOGLE_API_KEY",
                "GOOGLE_CLOUD_PROJECT",
                "GOOGLE_CLOUD_LOCATION",
                "GOOGLE_GENAI_USE_VERTEXAI",
                "GEMINI_MODEL",
            ],
            &[
                ".gemini",
                ".config/gemini",
                ".cache/gemini",
                ".local/share/gemini",
                ".local/state/gemini",
            ],
        ),
        "opencode" => (
            &[
                // `opencode run --standalone` talks to its own private loopback server on a
                // random port; Warden's proxy answers 403 for hosts not allowed.
                "127.0.0.1",
                "opencode.ai",
                "api.opencode.ai",
                "models.opencode.ai",
                "models.dev",
                "api.anthropic.com",
                "claude.ai",
                "console.anthropic.com",
                "api.openai.com",
                "chatgpt.com",
                "auth.openai.com",
                "openrouter.ai",
                "generativelanguage.googleapis.com",
                "oauth2.googleapis.com",
                "api.groq.com",
                "api.deepseek.com",
                "api.x.ai",
                "api.mistral.ai",
                "api.githubcopilot.com",
                "api.github.com",
            ],
            &[
                "ANTHROPIC_API_KEY",
                "ANTHROPIC_BASE_URL",
                "OPENAI_API_KEY",
                "OPENAI_BASE_URL",
                "OPENROUTER_API_KEY",
                "GEMINI_API_KEY",
                "GOOGLE_API_KEY",
                "GROQ_API_KEY",
                "DEEPSEEK_API_KEY",
                "XAI_API_KEY",
                "MISTRAL_API_KEY",
                "OPENCODE_API_KEY",
                "OPENCODE_CONFIG",
                "OPENCODE_CONFIG_DIR",
            ],
            &[
                ".config/opencode",
                ".local/share/opencode",
                ".cache/opencode",
                ".local/state/opencode",
            ],
        ),
        "agy" | "antigravity" => (
            &[
                "generativelanguage.googleapis.com",
                "oauth2.googleapis.com",
                "cloudcode-pa.googleapis.com",
                "daily-cloudcode-pa.sandbox.googleapis.com",
                "accounts.google.com",
                "www.googleapis.com",
                "antigravity.google",
                "play.googleapis.com",
            ],
            &[
                "GEMINI_API_KEY",
                "GOOGLE_API_KEY",
                "ANTIGRAVITY_API_KEY",
                "GOOGLE_CLOUD_PROJECT",
            ],
            &[
                ".gemini",
                ".config/antigravity",
                ".cache/antigravity",
                ".local/share/antigravity",
                ".local/state/antigravity",
            ],
        ),
        "kiro" | "kiro-cli" => (
            &[
                "q.us-east-1.amazonaws.com",
                "oidc.us-east-1.amazonaws.com",
                "sso.us-east-1.amazonaws.com",
                "codewhisperer.us-east-1.amazonaws.com",
                "cognito-idp.us-east-1.amazonaws.com",
            ],
            &[],
            &[
                ".kiro",
                ".config/kiro",
                ".config/kiro-cli",
                ".local/share/kiro-cli",
                ".cache/kiro-cli",
                ".local/state/kiro-cli",
                ".local/share/amazon-q",
            ],
        ),
        "devin" | "devin acp" => (
            &[
                "api.devin.ai",
                "app.devin.ai",
                "static.devin.ai",
                "server.codeium.com",
                "api.codeium.com",
                "unleash.codeium.com",
            ],
            &["DEVIN_API_KEY", "CODEIUM_API_KEY"],
            &[
                ".devin",
                ".config/devin",
                ".local/share/devin",
                ".cache/devin",
                ".local/state/devin",
            ],
        ),
        "qwen" => (
            &[
                "dashscope.aliyuncs.com",
                "dashscope-intl.aliyuncs.com",
                "portal.qwen.ai",
                "api.openai.com",
            ],
            &["DASHSCOPE_API_KEY", "OPENAI_API_KEY"],
            &[".qwen", ".config/qwen"],
        ),
        "grok" => (&["api.x.ai"], &["XAI_API_KEY"], &[".grok", ".config/grok"]),
        "crush" => (
            &[
                "api.anthropic.com",
                "api.openai.com",
                "openrouter.ai",
                "generativelanguage.googleapis.com",
            ],
            &[
                "ANTHROPIC_API_KEY",
                "OPENAI_API_KEY",
                "OPENROUTER_API_KEY",
                "GEMINI_API_KEY",
            ],
            &[".config/crush", ".local/share/crush"],
        ),
        _ => (&[], &[], &[]),
    };
    for h in hosts {
        if !spec.allow_hosts.iter().any(|x| x == h) {
            spec.allow_hosts.push((*h).into());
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
        "DBUS_SESSION_BUS_ADDRESS",
        "NO_COLOR",
        "SSL_CERT_FILE",
        "SSL_CERT_DIR",
        "NODE_EXTRA_CA_CERTS",
    ]
    .iter()
    .chain(env.iter())
    {
        if !spec.allow_env.iter().any(|x| x == e) {
            spec.allow_env.push((*e).into());
        }
    }

    let home = dirs::home_dir();

    // Binary + its install prefix (mise / nvm / bun / pnpm / ~/.local) + runtime interpreters
    // (node / bun / python3) must be readable; `$HOME` itself and secret dirs never are.
    let mut readable: Vec<PathBuf> = vec![
        PathBuf::from("/bin"),
        PathBuf::from("/sbin"),
        PathBuf::from("/etc/ssl"),
        PathBuf::from("/etc/ca-certificates"),
        PathBuf::from("/etc/resolv.conf"),
        PathBuf::from("/etc/hosts"),
        PathBuf::from("/etc/nsswitch.conf"),
    ];

    let push_canonical_ancestors = |target: &Path, out: &mut Vec<PathBuf>| {
        let resolved = std::fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
        for anc in resolved.ancestors().skip(1).take(5) {
            if anc.parent().is_none() || anc == Path::new("/home") || anc == Path::new("/Users") {
                break;
            }
            // Never over-mount `$HOME` or broad XDG roots (`~/.local`, `~/.local/share`, `~/.config`, `~/.cache`)
            // which could expose unrelated user secrets such as `~/.local/share/keyrings`.
            if let Some(ref h) = home
                && (anc == h.as_path()
                    || anc == h.join(".local").as_path()
                    || anc == h.join(".local/share").as_path()
                    || anc == h.join(".config").as_path()
                    || anc == h.join(".cache").as_path())
            {
                break;
            }
            if anc.exists()
                && let Some(clean) = canonicalize_mount_path(anc)
            {
                out.push(clean);
            }
        }
    };

    // Only mount canonicalized existing ancestors of `real_bin` (never raw symlinked paths, `/` or `$HOME`).
    push_canonical_ancestors(bin_path, &mut readable);

    // Mount common user toolchain prefixes read-only (never `$HOME` itself, never secret dirs)
    // so `#!/usr/bin/env node`, `bun`, `mise` shims, `nvm`, and `cargo` binaries work inside bwrap.
    if let Some(ref h) = home {
        for rel in [
            ".local/share/mise",
            ".config/mise",
            ".cache/mise",
            ".config/nvm",
            ".nvm",
            ".bun",
            ".local/bin",
            ".local/share/pnpm",
            ".npm-global",
            ".cargo/bin",
            ".fnm",
            ".volta",
            ".asdf",
        ] {
            let p = h.join(rel);
            if p.exists()
                && let Some(clean) = canonicalize_mount_path(&p)
            {
                readable.push(clean);
            }
        }
    }

    // Also include canonicalized install prefixes of core script interpreters found on PATH
    for interp in ["node", "bun", "python3"] {
        if let Some(interp_bin) = find_in_path(interp) {
            push_canonical_ancestors(&interp_bin, &mut readable);
        }
    }

    for p in readable {
        if p.exists()
            && let Some(clean) = canonicalize_mount_path(&p)
            && !spec.read_paths.contains(&clean)
        {
            spec.read_paths.push(clean);
        }
    }
    if let Some(home) = home {
        for rel in home_dirs {
            let p = home.join(rel);
            // File entries (like `.claude.json`) are only mounted if they already exist as files.
            // Directory entries are pre-created when missing so fresh CLI installs never hit `EROFS`
            // trying to `mkdir` their config/cache/state dir inside bwrap.
            let is_file_entry = rel.ends_with(".json") || rel.ends_with(".toml");
            if is_file_entry && !p.is_file() {
                continue;
            }
            if !is_file_entry && !p.exists() {
                let _ = std::fs::create_dir_all(&p);
            }
            if p.exists()
                && let Some(clean) = canonicalize_mount_path(&p)
            {
                if !spec.read_paths.contains(&clean) {
                    spec.read_paths.push(clean.clone());
                }
                if !spec.write_paths.contains(&clean) {
                    spec.write_paths.push(clean);
                }
            }
        }
    }

    // Bind ONLY the single D-Bus session bus Unix socket (e.g. `/run/user/1000/bus`) so Linux
    // Secret Service / OS keyring-backed OAuth tokens (`agy`, `claude`, `codex`, `devin`, `kiro`)
    // stay logged in inside Warden without mounting `$XDG_RUNTIME_DIR` (Wayland/SSH agent sockets)
    // or `~/.local/share/keyrings`.
    if let Ok(addr) = std::env::var("DBUS_SESSION_BUS_ADDRESS")
        && let Some(sock) = parse_dbus_session_socket(&addr)
        && sock.exists()
        && let Some(clean) = canonicalize_mount_path(&sock)
    {
        if !spec.read_paths.contains(&clean) {
            spec.read_paths.push(clean.clone());
        }
        if !spec.write_paths.contains(&clean) {
            spec.write_paths.push(clean);
        }
    }
}

/// Extract a safe Unix socket path from `DBUS_SESSION_BUS_ADDRESS` (e.g. `unix:path=/run/user/1000/bus`).
/// Only allows paths under `/run/user/` or `/tmp/` with no parent traversal.
fn parse_dbus_session_socket(addr: &str) -> Option<PathBuf> {
    for entry in addr.split(';') {
        let Some(rest) = entry.trim().strip_prefix("unix:") else {
            continue;
        };
        for part in rest.split(',') {
            let Some(raw) = part.trim().strip_prefix("path=") else {
                continue;
            };
            if raw.is_empty() || raw.contains("..") {
                continue;
            }
            let p = PathBuf::from(raw);
            if p.starts_with("/run/user") || p.starts_with("/tmp") {
                return Some(p);
            }
        }
    }
    None
}

/// Build the process to spawn. With a runner the CLI is launched through
/// `warden run --policy <per-run yaml> -- <cli …>`; without one it is launched directly.
/// Either way `.current_dir(worktree)` is set. Returns the policy file to delete after the turn.
pub fn build_launch_command(
    runtime_lower: &str,
    bin_path: &Path,
    args: &[String],
    sandbox: &CliSandbox,
    runner: Option<&WardenRunner>,
    run_id: &str,
) -> Result<(Command, Option<PathBuf>), WardenError> {
    let effective_cwd =
        std::fs::canonicalize(&sandbox.worktree).unwrap_or_else(|_| sandbox.worktree.clone());
    let (mut cmd, policy_path) = match runner {
        Some(runner) => {
            for wt in &sandbox.policy.write_paths {
                WardenRunner::scan_worktree_for_secrets(wt)?;
            }
            let real_bin = std::fs::canonicalize(bin_path).unwrap_or_else(|_| bin_path.to_path_buf());
            let mut spec = sandbox.policy.clone();
            spec.command = std::iter::once(real_bin.to_string_lossy().into_owned())
                .chain(args.iter().cloned())
                .collect();
            apply_runtime_profile(runtime_lower, &real_bin, &mut spec);
            spec.sanitize_mount_paths();
            let (cmd, path) = runner.build_run_command(run_id, &spec)?;
            (cmd, Some(path))
        }
        None => {
            let mut cmd = Command::new(bin_path);
            cmd.args(args);
            (cmd, None)
        }
    };
    cmd.current_dir(&effective_cwd);
    Ok((cmd, policy_path))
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
    let canonical_cwd =
        std::fs::canonicalize(&sandbox.worktree).unwrap_or_else(|_| sandbox.worktree.clone());
    let cwd: Option<&Path> = Some(canonical_cwd.as_path());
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
    let json_stream_mode = matches!(
        rt_lower.as_str(),
        "claude" | "opencode" | "codex" | "gemini"
    );
    // Build subcommand + flags BEFORE the positional prompt so flag parsers (Go's `flag` in `agy`,
    // variadic `opencode run`, `codex exec`, `claude -p`, `kiro-cli chat`) never misparse flags or
    // prompts starting with `-`.
    let (bins, mut args, prompt_as_flag): (&[&str], Vec<String>, bool) = match rt_lower.as_str() {
        "claude" => (
            &["claude"],
            vec![
                "-p".into(),
                "--output-format".into(),
                "stream-json".into(),
                "--verbose".into(),
            ],
            false,
        ),
        "gemini" => (
            &["gemini"],
            vec!["--output-format".into(), "stream-json".into()],
            true,
        ),
        "codex" => (&["codex"], vec!["exec".into(), "--json".into()], false),
        "devin" | "devin acp" => (&["devin"], vec![], true),
        "kiro" | "kiro-cli" => (
            &["kiro-cli"],
            vec!["chat".into(), "--no-interactive".into()],
            false,
        ),
        "agy" | "antigravity" => (&["agy", "antigravity"], vec![], true),
        "opencode" => (
            &["opencode"],
            vec![
                "run".into(),
                "--standalone".into(),
                "--format".into(),
                "json".into(),
            ],
            false,
        ),
        "qwen" => (&["qwen"], vec![], true),
        "grok" => (&["grok"], vec![], true),
        "crush" => (&["crush"], vec!["run".into()], false),
        other => anyhow::bail!("Unsupported CLI runtime `{other}`"),
    };

    append_model_flag(&rt_lower, model, &mut args);

    // Apply native CLI permission flags for the chosen PermissionMode (plan / approve-edits / auto / full)
    append_permission_flags(&rt_lower, permission_mode, cwd, &mut args);

    if prompt_as_flag {
        args.push("-p".into());
        args.push(combined_prompt);
    } else {
        args.push("--".into());
        args.push(combined_prompt);
    }

    // Sandbox decision: never claim isolation we do not have.
    let warden_ready = match runner.preflight().await {
        Ok(()) => true,
        Err(e) => {
            if sandbox.require_warden {
                anyhow::bail!(
                    "refusing to run `{runtime}` unsandboxed (fail-closed): {e}. Install/repair \
                     `warden` (`warden doctor`) or restart Quel with --allow-unsandboxed"
                );
            }
            false
        }
    };

    let bin_path = bins
        .iter()
        .find_map(|b| find_in_path(b))
        .ok_or_else(|| anyhow::anyhow!("`{runtime}` is not installed on PATH"))?;

    let run_id = format!("turn-{}", uuid::Uuid::new_v4());
    let (mut cmd, policy_path) = build_launch_command(
        &rt_lower,
        &bin_path,
        &args,
        sandbox,
        warden_ready.then_some(runner),
        &run_id,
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
            if let Some(p) = &policy_path {
                let _ = std::fs::remove_file(p);
            }
            return Err(e.into());
        }
    };
    let _policy_guard = PolicyFileGuard(policy_path);
    let mut group_guard = ProcessGroupGuard(child.id());
    if let Some(pid) = child.id() {
        let _ = tx.send(TurnEvent::Spawned { pid }).await;
    }
    if !warden_ready {
        let _ = tx
            .send(TurnEvent::ToolStarted {
                name: "warden".into(),
                summary: format!(
                    "{UNSANDBOXED_BANNER} `{runtime}` runs on the host with cwd {}",
                    sandbox.worktree.display()
                ),
            })
            .await;
    }
    let mut child_stdin = child.stdin.take();

    let dir_label = cwd
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "workspace".into());
    let _ = tx
        .send(TurnEvent::ToolStarted {
            name: runtime.to_string(),
            summary: format!("Running `{runtime}` ({model}) in {dir_label}"),
        })
        .await;

    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");

    // Drain stderr concurrently so verbose CLIs (>64 KiB stderr) never deadlock the pipe
    let stderr_task = tokio::spawn(async move {
        let mut err_lines = BufReader::new(stderr).lines();
        let mut err_buf = String::new();
        while let Ok(Some(line)) = err_lines.next_line().await {
            err_buf.push_str(&line);
            err_buf.push('\n');
        }
        err_buf
    });

    let mut out_lines = BufReader::new(stdout).lines();
    let mut full_text = String::new();
    let mut was_cancelled = false;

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
        if json_stream_mode
            && line.trim_start().starts_with('{')
            && let Ok(val) = serde_json::from_str::<serde_json::Value>(&line)
        {
            let is_result_event = val.get("type").and_then(|v| v.as_str()) == Some("result");
            if let Some(ev_list) = parse_cli_stream_json_events(&val) {
                for ev in ev_list {
                    // Avoid duplicating Claude stream-json reply when `"result"` repeats streamed assistant text
                    if is_result_event && matches!(ev, TurnEvent::Delta(_)) && !full_text.is_empty()
                    {
                        continue;
                    }
                    if let TurnEvent::Delta(ref d) = ev {
                        full_text.push_str(d);
                    }
                    let _ = tx.send(ev).await;
                }
                continue;
            }
            // In JSON stream mode, swallow unrecognized structured protocol events instead of
            // dumping raw JSON blobs into the user-visible assistant reply.
            continue;
        }
        let mut chunk = line;
        chunk.push('\n');
        full_text.push_str(&chunk);
        let _ = tx.send(TurnEvent::Delta(chunk)).await;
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
    let err_buf = stderr_task.await.unwrap_or_default();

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
    let _ = tx
        .send(TurnEvent::ToolFinished {
            name: runtime.to_string(),
            ok: status.success(),
            summary: format!("Finished `{runtime}` ({model}) in {dir_label}"),
        })
        .await;
    if !status.success() {
        let detail = if !err_buf.trim().is_empty() {
            err_buf.trim().to_string()
        } else if !full_text.trim().is_empty() {
            full_text.trim().to_string()
        } else {
            "no output on stdout/stderr (check CLI auth, model name, or flags)".to_string()
        };
        anyhow::bail!("`{runtime}` exited with {:?}: {detail}", status.code());
    }
    if full_text.trim().is_empty() {
        let detail = if err_buf.trim().is_empty() {
            "no output on stdout/stderr (check CLI auth, model name, or flags)".to_string()
        } else {
            err_buf.trim().to_string()
        };
        anyhow::bail!(
            "`{runtime}` exited with {:?} without output: {detail}",
            status.code()
        );
    }

    let trimmed = full_text.trim_end().to_string();
    let _ = tx
        .send(TurnEvent::Finished {
            full_text: trimmed.clone(),
            model: format!("{runtime}/{model}"),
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
    match rt_lower {
        "claude" => {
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
        "codex" => match mode {
            PermissionMode::Plan => {
                args.push("--sandbox".into());
                args.push("read-only".into());
            }
            PermissionMode::Manual | PermissionMode::AutoAcceptEdits => {
                args.push("--full-auto".into());
            }
            PermissionMode::FullAccess => {
                args.push("--dangerously-bypass-approvals-and-sandbox".into());
            }
        },
        "gemini" => match mode {
            PermissionMode::Plan => {
                args.push("--approval-mode".into());
                args.push("plan".into());
            }
            PermissionMode::Manual | PermissionMode::AutoAcceptEdits => {
                args.push("--approval-mode".into());
                args.push("auto_edit".into());
            }
            PermissionMode::FullAccess => {
                args.push("--yolo".into());
            }
        },
        "agy" | "antigravity" => {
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
        "kiro" | "kiro-cli" => {
            if matches!(mode, PermissionMode::AutoAcceptEdits | PermissionMode::FullAccess) {
                args.push("--trust-all-tools".into());
            }
        }
        _ => {}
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

pub fn find_in_path(bin: &str) -> Option<PathBuf> {
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(bin);
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
        }
    }
    // Also check common user shim directories (mise, local bin, bun, cargo)
    if let Some(home) = dirs::home_dir() {
        let extra = [
            home.join(".local/share/mise/shims"),
            home.join(".local/bin"),
            home.join(".bun/bin"),
            home.join(".cargo/bin"),
        ];
        for dir in extra {
            let candidate = dir.join(bin);
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

/// Parse structured NDJSON streaming lines from `opencode run --format json`,
/// `claude --output-format stream-json`, `codex exec --json`, and `gemini --output-format stream-json`
/// into live Thinking, ToolStarted, ToolFinished, and Delta events.
pub fn parse_cli_stream_json_events(val: &serde_json::Value) -> Option<Vec<TurnEvent>> {
    let mut events = Vec::new();
    let kind = val.get("type").and_then(|t| t.as_str()).unwrap_or("");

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
            let summary = val
                .pointer("/part/state/title")
                .or_else(|| val.pointer("/part/state/input/command"))
                .or_else(|| val.pointer("/part/state/input/filePath"))
                .or_else(|| val.pointer("/input/command"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .chars()
                .take(72)
                .collect::<String>();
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
                            let summary = b
                                .pointer("/input/command")
                                .or_else(|| b.pointer("/input/file_path"))
                                .or_else(|| b.pointer("/input/path"))
                                .or_else(|| b.pointer("/input/query"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .chars()
                                .take(72)
                                .collect();
                            events.push(TurnEvent::ToolStarted { name, summary });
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
                    if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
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
                    && let Some(t) = item.get("text").and_then(|v| v.as_str())
                {
                    events.push(TurnEvent::Delta(t.to_string()));
                }
            }
            Some(events)
        }
        // Gemini / Claude final result or metadata events to consume quietly
        "step_start" | "step_finish" | "system" | "init" | "turn.started" | "turn.completed"
        | "thread.started" => Some(events),
        "result" => {
            if let Some(res) = val.get("result").and_then(|v| v.as_str())
                && !res.is_empty()
            {
                events.push(TurnEvent::Delta(res.to_string()));
            }
            Some(events)
        }
        _ => None,
    }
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

        assert_eq!(command.first().map(String::as_str), Some(canonical_bin.to_string_lossy().as_ref()));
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
    fn launch_command_sets_worktree_cwd_unsandboxed_and_through_warden() {
        let wt = tmp_worktree();
        let sb = CliSandbox::new(wt.clone(), coder_policy(&wt));
        let args = vec!["-p".to_string(), "hi".to_string()];

        let (cmd, pol) = build_launch_command(
            "claude",
            Path::new("/usr/bin/claude"),
            &args,
            &sb,
            None,
            "t1",
        )
        .unwrap();
        assert_eq!(cmd.as_std().get_current_dir(), Some(wt.as_path()));
        assert_eq!(cmd.as_std().get_program(), "/usr/bin/claude");
        assert!(pol.is_none());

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
        assert_eq!(argv[3], "--");
        assert_eq!(&argv[4..], ["/usr/bin/claude", "-p", "hi"]);
        let yaml = std::fs::read_to_string(pol.unwrap()).unwrap();
        assert!(yaml.contains(&wt.to_string_lossy().to_string()));
        assert!(yaml.contains("api.anthropic.com"));
        for secret in [".ssh", ".gnupg", ".aws", ".env"] {
            assert!(!yaml.contains(secret), "policy leaks {secret}");
        }
        let _ = std::fs::remove_dir_all(&wt);
    }

    #[test]
    fn read_only_bot_policy_has_no_write_paths_and_no_warden_requirement_flag_off() {
        let bot_policy = {
            let mut p = WardenPolicySpec::for_worktree(Vec::new(), PathBuf::from("/tmp/x"));
            p.write_paths.clear();
            p.run_shell = false;
            p
        };
        assert!(!bot_policy.requires_warden());
        assert!(!CliSandbox::new(PathBuf::from("/tmp/x"), bot_policy).require_warden);
        let coder = coder_policy(Path::new("/tmp/x"));
        assert!(CliSandbox::new(PathBuf::from("/tmp/x"), coder.clone()).require_warden);
        assert!(
            !CliSandbox::new(PathBuf::from("/tmp/x"), coder)
                .allow_unsandboxed(true)
                .require_warden
        );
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
    fn parse_dbus_session_socket_accepts_only_safe_unix_paths() {
        assert_eq!(
            parse_dbus_session_socket("unix:path=/run/user/1000/bus"),
            Some(PathBuf::from("/run/user/1000/bus"))
        );
        assert_eq!(
            parse_dbus_session_socket("unix:path=/run/user/1000/bus,guid=abcdef"),
            Some(PathBuf::from("/run/user/1000/bus"))
        );
        assert_eq!(
            parse_dbus_session_socket("unix:path=/tmp/dbus-12345"),
            Some(PathBuf::from("/tmp/dbus-12345"))
        );
        assert_eq!(parse_dbus_session_socket("tcp:host=127.0.0.1,port=1234"), None);
        assert_eq!(parse_dbus_session_socket("unix:path=/etc/passwd"), None);
        assert_eq!(parse_dbus_session_socket("unix:path=/run/user/1000/../../etc/shadow"), None);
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
                    "www.googleapis.com",
                    "antigravity.google",
                    "play.googleapis.com",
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
            ("opencode", &["127.0.0.1", "opencode.ai", "models.opencode.ai"][..]),
            (
                "kiro-cli",
                &["q.us-east-1.amazonaws.com", "oidc.us-east-1.amazonaws.com"][..],
            ),
        ] {
            let mut spec = coder_policy(&wt);
            apply_runtime_profile(rt, Path::new("/usr/bin/env"), &mut spec);
            for h in expected_hosts {
                assert!(
                    spec.allow_hosts.iter().any(|x| x == h),
                    "{rt} missing required host `{h}`"
                );
            }
            assert!(
                spec.allow_env.iter().any(|e| e == "DBUS_SESSION_BUS_ADDRESS"),
                "{rt} missing DBUS_SESSION_BUS_ADDRESS for keyring auth"
            );
            let yaml = spec.to_yaml();
            for secret in [".ssh", ".gnupg", ".aws", ".env", "keyrings"] {
                assert!(!yaml.contains(secret), "{rt} policy leaks {secret}");
            }
        }
        let _ = std::fs::remove_dir_all(&wt);
    }
}
