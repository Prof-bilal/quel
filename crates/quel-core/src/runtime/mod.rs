pub mod model_sync;
pub mod slm_boost;
pub mod tier1_http;

use crate::models::{ProviderEntry, RuntimeStatus, SkillItem};
use crate::traits::TurnEvent;
use anyhow::Result;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Instant;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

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
        "kiro" | "kiro-cli" => vec!["kiro-auto", "claude-sonnet-4-6", "claude-haiku-4-5", "default"],
        "agy" | "antigravity" => vec![
            "gemini-4-neon",
            "gemini-2.5-pro",
            "claude-sonnet-4-6",
            "default",
        ],
        "opencode" => vec!["opencode-default", "claude-sonnet-4-6", "gpt-5-codex", "default"],
        "freebuff" => vec!["freebuff-tty (interactive terminal)"],
        "ollama" | "ollama/native" => vec!["qwen2.5-coder:14b", "llama3.3", "deepseek-r1", "default"],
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
        roots.push(("aisskills".into(), home.join("Documents/agent-lean/aisskills")));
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
        if path.is_file() {
            if let Ok(content) = std::fs::read_to_string(path) {
                return Some(content);
            }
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

/// Dispatch a real live turn to the bot's configured CLI runtime streaming stdout into `TurnEvent::Delta`.
pub async fn dispatch_cli_turn(
    runtime: &str,
    model: &str,
    effort: &str,
    system_prompt: &str,
    user_prompt: &str,
    tx: mpsc::Sender<TurnEvent>,
) -> Result<String> {
    let combined_prompt = if system_prompt.trim().is_empty() {
        user_prompt.to_string()
    } else {
        format!(
            "System instructions:\n{system_prompt}\n\nReasoning effort: {effort}\n\nUser request:\n{user_prompt}"
        )
    };

    let rt_lower = runtime.trim().to_lowercase();
    let json_stream_mode = matches!(rt_lower.as_str(), "claude" | "opencode" | "codex" | "gemini");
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

    if !model.is_empty() && model != "default" {
        match rt_lower.as_str() {
            "claude" | "agy" | "antigravity" | "gemini" | "codex" | "opencode" | "kiro"
            | "kiro-cli" | "devin" | "devin acp" | "qwen" | "grok" | "crush" => {
                args.push("--model".into());
                args.push(model.to_string());
            }
            _ => {}
        }
    }

    let bin_path = bins
        .iter()
        .find_map(|b| find_in_path(b))
        .ok_or_else(|| anyhow::anyhow!("`{runtime}` is not installed on PATH"))?;

    let mut child = Command::new(&bin_path)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;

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
    while let Ok(Some(line)) = out_lines.next_line().await {
        if json_stream_mode && line.trim_start().starts_with('{') {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&line) {
                let is_result_event = val.get("type").and_then(|v| v.as_str()) == Some("result");
                if let Some(ev_list) = parse_cli_stream_json_events(&val) {
                    for ev in ev_list {
                        // Avoid duplicating Claude stream-json reply when `"result"` repeats streamed assistant text
                        if is_result_event && matches!(ev, TurnEvent::Delta(_)) && !full_text.is_empty() {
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
        }
        let mut chunk = line;
        chunk.push('\n');
        full_text.push_str(&chunk);
        let _ = tx.send(TurnEvent::Delta(chunk)).await;
    }

    let err_buf = stderr_task.await.unwrap_or_default();

    let status = child.wait().await?;
    if !status.success() && full_text.trim().is_empty() {
        anyhow::bail!(
            "`{runtime}` exited with {:?}: {}",
            status.code(),
            err_buf.trim()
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
            {
                if !txt.trim().is_empty() {
                    events.push(TurnEvent::Thinking(txt.to_string()));
                }
            }
            return Some(events);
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
                events.push(TurnEvent::ToolFinished { name, ok: true, summary });
            } else if status == "error" || status == "failed" {
                events.push(TurnEvent::ToolFinished { name, ok: false, summary });
            } else {
                events.push(TurnEvent::ToolStarted { name, summary });
            }
            return Some(events);
        }
        "text" => {
            if let Some(txt) = val
                .pointer("/part/text")
                .or_else(|| val.get("text"))
                .and_then(|v| v.as_str())
            {
                if !txt.is_empty() {
                    events.push(TurnEvent::Delta(txt.to_string()));
                }
            }
            return Some(events);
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
                            let name = b.get("name").and_then(|v| v.as_str()).unwrap_or("tool").to_string();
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
            return Some(events);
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
                        events.push(TurnEvent::ToolStarted { name: "Bash".into(), summary: cmd });
                    } else {
                        let ok = item.get("exit_code").and_then(|v| v.as_i64()).unwrap_or(0) == 0;
                        events.push(TurnEvent::ToolFinished { name: "Bash".into(), ok, summary: cmd });
                    }
                } else if itype == "agent_message" {
                    if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
                        events.push(TurnEvent::Delta(t.to_string()));
                    }
                }
            }
            return Some(events);
        }
        // Gemini / Claude final result or metadata events to consume quietly
        "step_start" | "step_finish" | "system" | "init" | "turn.started" | "turn.completed" | "thread.started" => {
            return Some(events);
        }
        "result" => {
            if let Some(res) = val.get("result").and_then(|v| v.as_str()) {
                if !res.is_empty() {
                    events.push(TurnEvent::Delta(res.to_string()));
                }
            }
            return Some(events);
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
        assert!(matches!(&evs[0], TurnEvent::ToolFinished { name, ok: true, .. } if name == "bash"));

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
