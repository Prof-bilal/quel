pub mod model_sync;
pub mod slm_boost;
pub mod tier1_http;

use crate::models::{Bot, BotRole, PermissionMode, ProviderEntry, RuntimeStatus, SkillItem};
use crate::security::{WardenError, WardenPolicySpec, WardenRunner};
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
        _ => vec!["default", "fast", "reasoning"],
    }
}

/// Asynchronously sync real available models strictly from locally installed providers on this PC
/// (T3 Code BYOS style — ZERO external internet calls):
/// 1. Local CLI config/cache files (`~/.codex/models_cache.json`, `~/.codex/config.toml`, `~/.claude/settings.json`, `~/.gemini/settings.json`)
/// 2. Direct local CLI/daemon query (`ollama /api/tags`, `opencode models`, `agy models`, `kiro-cli models`)
/// 3. Local ACP stdio handshake (`gemini --acp`, `devin acp`) & `codex app-server` `model/list`
/// 4. Local per-provider snapshot cache (`~/.local/share/quel/provider-models/<key>.json`)
pub async fn sync_models_for_provider(provider: &str) -> Vec<String> {
    model_sync::sync_models_for_provider_live(provider).await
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
    if model.is_empty() || model.eq_ignore_ascii_case("default") {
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
                "statsig.anthropic.com",
                "console.anthropic.com",
            ],
            &["ANTHROPIC_API_KEY"],
            &[".claude", ".claude.json"],
        ),
        "codex" => (
            &["api.openai.com", "chatgpt.com", "auth.openai.com"],
            &["OPENAI_API_KEY"],
            &[".codex"],
        ),
        "gemini" => (
            &[
                "generativelanguage.googleapis.com",
                "oauth2.googleapis.com",
                "cloudcode-pa.googleapis.com",
            ],
            &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
            &[".gemini"],
        ),
        "opencode" => (
            &[
                "opencode.ai",
                "api.anthropic.com",
                "api.openai.com",
                "openrouter.ai",
            ],
            &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENROUTER_API_KEY"],
            &[".config/opencode", ".local/share/opencode"],
        ),
        _ => (&[], &[], &[]),
    };
    for h in hosts {
        if !spec.allow_hosts.iter().any(|x| x == h) {
            spec.allow_hosts.push((*h).into());
        }
    }
    for e in ["LANG", "LC_ALL", "USER"].iter().chain(env.iter()) {
        if !spec.allow_env.iter().any(|x| x == e) {
            spec.allow_env.push((*e).into());
        }
    }
    // Binary + its install prefix (nvm / ~/.local) must be readable; secrets dirs never are.
    let mut readable: Vec<PathBuf> = vec![PathBuf::from("/bin"), PathBuf::from("/sbin")];
    if let Some(parent) = bin_path.parent() {
        readable.push(parent.to_path_buf());
    }
    if let Ok(real) = std::fs::canonicalize(bin_path) {
        for anc in real.ancestors().skip(1).take(3) {
            if anc.parent().is_some() {
                readable.push(anc.to_path_buf());
            }
        }
    }
    for p in readable {
        if !is_secret_dir(&p) && !spec.read_paths.contains(&p) {
            spec.read_paths.push(p);
        }
    }
    if let Some(home) = dirs::home_dir() {
        for rel in home_dirs {
            let p = home.join(rel);
            if p.exists() {
                if !spec.read_paths.contains(&p) {
                    spec.read_paths.push(p.clone());
                }
                if !spec.write_paths.contains(&p) {
                    spec.write_paths.push(p);
                }
            }
        }
    }
}

fn is_secret_dir(p: &Path) -> bool {
    p.components().any(|c| {
        matches!(
            c.as_os_str().to_string_lossy().as_ref(),
            ".ssh" | ".gnupg" | ".aws"
        )
    })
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
    let (mut cmd, policy_path) = match runner {
        Some(runner) => {
            for wt in &sandbox.policy.write_paths {
                WardenRunner::scan_worktree_for_secrets(wt)?;
            }
            let mut spec = sandbox.policy.clone();
            spec.command = std::iter::once(bin_path.to_string_lossy().into_owned())
                .chain(args.iter().cloned())
                .collect();
            apply_runtime_profile(runtime_lower, bin_path, &mut spec);
            let (cmd, path) = runner.build_run_command(run_id, &spec)?;
            (cmd, Some(path))
        }
        None => {
            let mut cmd = Command::new(bin_path);
            cmd.args(args);
            (cmd, None)
        }
    };
    cmd.current_dir(&sandbox.worktree);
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
        PermissionMode::Auto,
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
    let cwd: Option<&Path> = Some(sandbox.worktree.as_path());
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
    let (bins, mut args): (&[&str], Vec<String>) = match rt_lower.as_str() {
        "claude" => (
            &["claude"],
            vec![
                "-p".into(),
                combined_prompt,
                "--output-format".into(),
                "stream-json".into(),
                "--verbose".into(),
            ],
        ),
        "gemini" => (
            &["gemini"],
            vec![
                "-p".into(),
                combined_prompt,
                "--output-format".into(),
                "stream-json".into(),
            ],
        ),
        "codex" => (
            &["codex"],
            vec!["exec".into(), "--json".into(), combined_prompt],
        ),
        "devin" | "devin acp" => (&["devin"], vec!["-p".into(), combined_prompt]),
        "kiro" | "kiro-cli" => (&["kiro-cli", "kiro"], vec!["chat".into(), combined_prompt]),
        "agy" | "antigravity" => (&["agy", "antigravity"], vec!["-p".into(), combined_prompt]),
        "opencode" => (
            &["opencode"],
            vec![
                "run".into(),
                "--format".into(),
                "json".into(),
                combined_prompt,
            ],
        ),
        "qwen" => (&["qwen"], vec!["-p".into(), combined_prompt]),
        "grok" => (&["grok"], vec!["-p".into(), combined_prompt]),
        "crush" => (&["crush"], vec!["-p".into(), combined_prompt]),
        other => anyhow::bail!("Unsupported CLI runtime `{other}`"),
    };

    append_model_flag(&rt_lower, model, &mut args);

    // Apply native CLI permission flags for the chosen PermissionMode (plan / approve-edits / auto / full)
    append_permission_flags(&rt_lower, permission_mode, cwd, &mut args);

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

    let acp_capable = matches!(
        rt_lower.as_str(),
        "claude" | "codex" | "devin" | "devin acp" | "gemini"
    );
    let run_id = format!("turn-{}", uuid::Uuid::new_v4());
    let (mut cmd, policy_path) = build_launch_command(
        &rt_lower,
        &bin_path,
        &args,
        sandbox,
        warden_ready.then_some(runner),
        &run_id,
    )?;
    cmd.stdin(if acp_capable {
        Stdio::piped()
    } else {
        Stdio::null()
    })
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
/// (`plan`, `approve-edits`, `auto`, `full`) and active project directory instead of auto-rejecting tools.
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
                PermissionMode::ApproveEdits => {
                    args.push("--permission-mode".into());
                    args.push("acceptEdits".into());
                }
                PermissionMode::Auto => {
                    args.push("--permission-mode".into());
                    args.push("acceptEdits".into());
                    args.push("--allowedTools".into());
                    args.push("Bash,Read,Edit,Write,Glob,Grep".into());
                }
                PermissionMode::Full => {
                    args.push("--dangerously-skip-permissions".into());
                }
            }
        }
        "codex" => match mode {
            PermissionMode::Plan => {
                args.push("--sandbox".into());
                args.push("read-only".into());
            }
            PermissionMode::ApproveEdits | PermissionMode::Auto => {
                args.push("--full-auto".into());
            }
            PermissionMode::Full => {
                args.push("--dangerously-bypass-approvals-and-sandbox".into());
            }
        },
        "gemini" => match mode {
            PermissionMode::Plan => {}
            PermissionMode::ApproveEdits | PermissionMode::Auto => {
                args.push("--approval-mode".into());
                args.push("auto_edit".into());
            }
            PermissionMode::Full => {
                args.push("--yolo".into());
            }
        },
        _ => {}
    }
}

pub fn find_in_path(bin: &str) -> Option<PathBuf> {
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(bin);
            if Path::new(&candidate).is_file() {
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
            if candidate.is_file() {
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
        assert!(flags("crush", "x").is_empty());
        assert!(flags("mystery", "x").is_empty());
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
            PermissionMode::Auto,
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
        let out = cmd.output().await.unwrap();
        let _ = std::fs::remove_file(pol.unwrap());
        let _ = std::fs::remove_dir_all(&wt);
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "warden run failed: {text}");
    }
}
