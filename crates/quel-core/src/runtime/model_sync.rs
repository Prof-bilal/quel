use crate::runtime::{find_in_path, models_for_provider, tier1_http};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

/// Normalize provider aliases so cache keys and lookups never mismatch.
pub fn canonical_provider_key(provider: &str) -> String {
    match provider.trim().to_lowercase().as_str() {
        "devin acp" | "devin" => "devin".into(),
        "kiro-cli" | "kiro" => "kiro".into(),
        "antigravity" | "agy" => "agy".into(),
        "ollama/native" | "ollama" => "ollama".into(),
        "gh-copilot" | "copilot" => "copilot".into(),
        "dsh" | "deepseek" => "deepseek".into(),
        other => other.to_string(),
    }
}

/// T3 Code-style 100% Local Installed-Provider Model Discovery (ZERO remote internet API calls):
/// 1. Local CLI config/cache files on this PC (`~/.codex/models_cache.json`, `~/.codex/config.toml`,
///    `~/.claude/settings.json`, `~/.gemini/settings.json`, `~/.config/opencode/opencode.json`)
/// 2. Direct local CLI / daemon model query (`ollama /api/tags`, `opencode models`, `agy models`, `kiro-cli models`)
/// 3. Local ACP stdio handshake (`initialize` -> `session/new`) for ACP-native CLIs (`gemini --acp`, `devin acp`)
///    and `codex app-server` JSON-RPC `model/list`
/// 4. Local per-provider snapshot cache (`~/.local/share/quel/provider-models/<key>.json`)
/// 5. Built-in manifest fallback only if the installed CLI exposes no local model list
pub async fn sync_models_for_provider_live(provider: &str) -> Vec<String> {
    let key = canonical_provider_key(provider);
    let mut models: Vec<String> = Vec::new();

    // 1. Read local installed CLI config & cache files on the user's PC
    let local_cfg_models = read_local_provider_config_models(&key);
    merge_unique(&mut models, local_cfg_models);

    // 2. Query installed local CLI / daemon directly (never hits external internet)
    let cli_models = query_local_cli_models(&key).await;
    if !cli_models.is_empty() {
        merge_unique(&mut models, cli_models);
        save_local_provider_cache(&key, &models);
        return models;
    }

    // 3. Local ACP stdio handshake (`initialize` -> `session/new`) or `codex app-server` `model/list`
    let proto_models = query_local_protocol_models(&key).await;
    if !proto_models.is_empty() {
        merge_unique(&mut models, proto_models);
        save_local_provider_cache(&key, &models);
        return models;
    }

    // 4. If we already found real models in local CLI config/cache files, persist & return them
    if !models.is_empty() {
        save_local_provider_cache(&key, &models);
        return models;
    }

    // 5. Try previously scanned local provider snapshot cache on disk
    if let Some(cached) = load_local_provider_cache(&key) {
        merge_unique(&mut models, cached);
        if !models.is_empty() {
            return models;
        }
    }

    // 6. Final built-in manifest fallback (only when installed CLI exposes no queryable list)
    let fallback: Vec<String> = models_for_provider(&key)
        .into_iter()
        .map(str::to_string)
        .collect();
    merge_unique(&mut models, fallback);
    models
}

fn merge_unique(target: &mut Vec<String>, incoming: Vec<String>) {
    for item in incoming {
        let trimmed = item.trim();
        if !trimmed.is_empty() && !target.iter().any(|x| x == trimmed) {
            target.push(trimmed.to_string());
        }
    }
}

fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for nc in chars.by_ref() {
                    if nc.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

async fn run_cli_with_timeout(bin: &PathBuf, args: &[&str], timeout_secs: u64) -> Option<String> {
    let mut cmd = Command::new(bin);
    cmd.args(args).stdin(Stdio::null()).kill_on_drop(true);
    let out = tokio::time::timeout(Duration::from_secs(timeout_secs), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(strip_ansi(&String::from_utf8_lossy(&out.stdout)))
}

async fn query_local_cli_models(key: &str) -> Vec<String> {
    match key {
        "ollama" => {
            if let Ok(models) = tier1_http::Tier1OllamaClient::localhost().list_models().await {
                if !models.is_empty() {
                    return models;
                }
            }
            if let Some(bin) = find_in_path("ollama") {
                if let Some(stdout) = run_cli_with_timeout(&bin, &["list"], 5).await {
                    let parsed: Vec<String> = stdout
                        .lines()
                        .skip(1)
                        .filter_map(|l| l.split_whitespace().next())
                        .map(str::to_string)
                        .collect();
                    if !parsed.is_empty() {
                        return parsed;
                    }
                }
            }
            Vec::new()
        }
        "opencode" => {
            if let Some(bin) = find_in_path("opencode") {
                if let Some(stdout) = run_cli_with_timeout(&bin, &["models"], 6).await {
                    return stdout
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty() && !l.starts_with('─') && l.contains('/'))
                        .take(60)
                        .map(str::to_string)
                        .collect();
                }
            }
            Vec::new()
        }
        "agy" => {
            let bin = find_in_path("agy").or_else(|| find_in_path("antigravity"));
            if let Some(bin) = bin {
                if let Some(stdout) = run_cli_with_timeout(&bin, &["models"], 6).await {
                    let parsed = parse_cli_model_lines(&stdout);
                    if !parsed.is_empty() {
                        return parsed;
                    }
                }
            }
            Vec::new()
        }
        "kiro" => {
            let bin = find_in_path("kiro-cli").or_else(|| find_in_path("kiro"));
            if let Some(bin) = bin {
                if let Some(stdout) = run_cli_with_timeout(&bin, &["models"], 5).await {
                    let parsed = parse_cli_model_lines(&stdout);
                    if !parsed.is_empty() {
                        return parsed;
                    }
                }
            }
            Vec::new()
        }
        _ => Vec::new(),
    }
}

/// T3 Code-style local stdio protocol handshake:
/// - ACP (`gemini --acp`, `devin acp`): `initialize` -> `session/new` -> parse `availableModels` / `configOptions`
/// - Codex (`codex app-server`): `initialize` -> `model/list` -> parse `result.data[].id`
async fn query_local_protocol_models(key: &str) -> Vec<String> {
    match key {
        "gemini" => {
            if let Some(bin) = find_in_path("gemini") {
                return probe_acp_session_models(&bin, &["--acp"]).await;
            }
            Vec::new()
        }
        "devin" => {
            if let Some(bin) = find_in_path("devin") {
                return probe_acp_session_models(&bin, &["acp"]).await;
            }
            Vec::new()
        }
        "codex" => {
            if let Some(bin) = find_in_path("codex") {
                return probe_codex_app_server_models(&bin).await;
            }
            Vec::new()
        }
        _ => Vec::new(),
    }
}

/// Perform a short-lived ACP `initialize` + `session/new` handshake on a locally installed CLI
/// and extract `models.availableModels` or `configOptions` (matching T3 Code's ACP driver).
async fn probe_acp_session_models(bin: &PathBuf, args: &[&str]) -> Vec<String> {
    let Ok(mut child) = Command::new(bin)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
    else {
        return Vec::new();
    };

    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        return Vec::new();
    };

    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": 1,
            "clientInfo": { "name": "quel", "version": "0.1.0" }
        }
    });
    let cwd = std::env::current_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| ".".into());
    let sess_req = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "session/new",
        "params": { "cwd": cwd, "mcpServers": [] }
    });

    let _ = stdin.write_all(format!("{init_req}\n{sess_req}\n").as_bytes()).await;
    let _ = stdin.flush().await;

    let mut reader = BufReader::new(stdout).lines();
    let mut found = Vec::new();
    let probe = async {
        while let Ok(Some(line)) = reader.next_line().await {
            if let Ok(val) = serde_json::from_str::<Value>(&line) {
                let extracted = extract_models_from_acp_payload(&val);
                if !extracted.is_empty() {
                    merge_unique(&mut found, extracted);
                }
                if val.get("id").and_then(|v| v.as_i64()) == Some(2) {
                    break;
                }
            }
        }
    };
    let _ = tokio::time::timeout(Duration::from_secs(5), probe).await;
    let _ = child.kill().await;
    found
}

/// Probe `codex app-server` over local stdio JSON-RPC (`initialize` -> `model/list`).
async fn probe_codex_app_server_models(bin: &PathBuf) -> Vec<String> {
    let Ok(mut child) = Command::new(bin)
        .args(["app-server"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
    else {
        return Vec::new();
    };

    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        return Vec::new();
    };

    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": { "clientInfo": { "name": "quel", "version": "0.1.0" } }
    });
    let list_req = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "model/list",
        "params": {}
    });

    let _ = stdin.write_all(format!("{init_req}\n{list_req}\n").as_bytes()).await;
    let _ = stdin.flush().await;

    let mut reader = BufReader::new(stdout).lines();
    let mut found = Vec::new();
    let probe = async {
        while let Ok(Some(line)) = reader.next_line().await {
            if let Ok(val) = serde_json::from_str::<Value>(&line) {
                if val.get("id").and_then(|v| v.as_i64()) == Some(2) {
                    if let Some(arr) = val
                        .get("result")
                        .and_then(|r| r.get("data").or_else(|| r.get("models")))
                        .and_then(|d| d.as_array())
                    {
                        for item in arr {
                            if let Some(id) = item
                                .get("id")
                                .or_else(|| item.get("model"))
                                .or_else(|| item.get("slug"))
                                .and_then(|v| v.as_str())
                            {
                                found.push(id.to_string());
                            }
                        }
                    }
                    break;
                }
            }
        }
    };
    let _ = tokio::time::timeout(Duration::from_secs(4), probe).await;
    let _ = child.kill().await;
    found
}

/// Extract model IDs from an ACP `session/new` JSON-RPC response (`models.availableModels` or `configOptions`).
pub fn extract_models_from_acp_payload(val: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let Some(res) = val.get("result") else {
        return out;
    };
    // Pattern 1: result.models.availableModels[].modelId (or .id)
    if let Some(arr) = res
        .get("models")
        .and_then(|m| m.get("availableModels"))
        .and_then(|a| a.as_array())
    {
        for item in arr {
            if let Some(id) = item
                .get("modelId")
                .or_else(|| item.get("id"))
                .and_then(|s| s.as_str())
            {
                out.push(id.to_string());
            }
        }
    }
    // Pattern 2: result.configOptions[] where id/category == "model" -> options[].value
    if let Some(opts) = res.get("configOptions").and_then(|c| c.as_array()) {
        for opt in opts {
            let is_model = opt
                .get("category")
                .or_else(|| opt.get("id"))
                .and_then(|s| s.as_str())
                .map(|s| s.to_lowercase().contains("model"))
                .unwrap_or(false);
            if is_model {
                if let Some(choices) = opt.get("options").and_then(|o| o.as_array()) {
                    for ch in choices {
                        if let Some(v) = ch
                            .get("value")
                            .or_else(|| ch.get("id"))
                            .and_then(|s| s.as_str())
                        {
                            out.push(v.to_string());
                        }
                    }
                }
            }
        }
    }
    out
}

/// Scan local CLI config & cache files already on the user's PC (100% offline, zero network).
fn read_local_provider_config_models(key: &str) -> Vec<String> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let mut out = Vec::new();

    match key {
        "codex" => {
            // 1. `~/.codex/config.toml` -> active `model = "..."`
            if let Ok(raw) = std::fs::read_to_string(home.join(".codex/config.toml")) {
                for line in raw.lines() {
                    let t = line.trim();
                    if let Some(rest) = t.strip_prefix("model") {
                        if let Some((_, val)) = rest.split_once('=') {
                            let m = val.trim().trim_matches('"').trim_matches('\'');
                            if !m.is_empty() {
                                out.push(m.to_string());
                            }
                        }
                    }
                }
            }
            // 2. `~/.codex/models_cache.json` -> Codex CLI's real synced local model cache!
            if let Ok(raw) = std::fs::read_to_string(home.join(".codex/models_cache.json")) {
                if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                    if let Some(arr) = v
                        .get("models")
                        .and_then(|m| m.as_array())
                        .or_else(|| v.as_array())
                    {
                        for item in arr {
                            if let Some(slug) = item
                                .get("slug")
                                .or_else(|| item.get("id"))
                                .and_then(|s| s.as_str())
                            {
                                out.push(slug.to_string());
                            }
                        }
                    }
                }
            }
        }
        "claude" => {
            if let Ok(raw) = std::fs::read_to_string(home.join(".claude/settings.json")) {
                if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                    if let Some(m) = v.get("model").and_then(|m| m.as_str()) {
                        out.push(m.to_string());
                    }
                    if let Some(arr) = v.get("availableModels").and_then(|a| a.as_array()) {
                        for m in arr.iter().filter_map(|x| x.as_str()) {
                            out.push(m.to_string());
                        }
                    }
                }
            }
        }
        "gemini" => {
            if let Ok(raw) = std::fs::read_to_string(home.join(".gemini/settings.json")) {
                if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                    if let Some(m) = v
                        .get("model")
                        .and_then(|m| m.as_str().or_else(|| m.get("name").and_then(|n| n.as_str())))
                    {
                        out.push(m.to_string());
                    }
                }
            }
        }
        "opencode" => {
            if let Ok(raw) = std::fs::read_to_string(home.join(".config/opencode/opencode.json")) {
                if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                    if let Some(m) = v.get("model").and_then(|m| m.as_str()) {
                        out.push(m.to_string());
                    }
                }
            }
        }
        _ => {}
    }

    let mut dedup = Vec::new();
    merge_unique(&mut dedup, out);
    dedup
}

fn parse_cli_model_lines(stdout: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in stdout.lines() {
        let line = raw
            .trim()
            .trim_start_matches(['•', '-', '*', '▸', '●', ' '])
            .trim();
        if line.is_empty()
            || line.starts_with('─')
            || line.starts_with('=')
            || line.to_lowercase().starts_with("available")
            || line.to_lowercase().starts_with("name")
            || line.to_lowercase().starts_with("model")
            || line.to_lowercase().starts_with("usage:")
        {
            continue;
        }
        if let Some(tok) = line.split_whitespace().next() {
            let clean = tok.trim_matches(|c: char| c == '`' || c == ',' || c == ':');
            if clean.len() >= 3
                && clean
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':'))
                && (clean.contains('-') || clean.contains('/') || clean.contains('.'))
            {
                if !out.iter().any(|x| x == clean) {
                    out.push(clean.to_string());
                }
            }
        }
    }
    out.truncate(50);
    out
}

fn local_cache_path(key: &str) -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("quel")
        .join("provider-models")
        .join(format!("{key}.json"))
}

fn save_local_provider_cache(key: &str, models: &[String]) {
    let path = local_cache_path(key);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(models) {
        let _ = std::fs::write(path, json);
    }
}

fn load_local_provider_cache(key: &str) -> Option<Vec<String>> {
    let raw = std::fs::read_to_string(local_cache_path(key)).ok()?;
    serde_json::from_str::<Vec<String>>(&raw).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalizes_provider_aliases() {
        assert_eq!(canonical_provider_key("devin acp"), "devin");
        assert_eq!(canonical_provider_key("kiro-cli"), "kiro");
        assert_eq!(canonical_provider_key("antigravity"), "agy");
        assert_eq!(canonical_provider_key("ollama/native"), "ollama");
    }

    #[test]
    fn extracts_acp_session_models_and_cli_lines() {
        let acp_payload = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "result": {
                "models": {
                    "availableModels": [
                        { "modelId": "gemini-2.5-pro" },
                        { "modelId": "gemini-2.5-flash" }
                    ]
                },
                "configOptions": [
                    {
                        "id": "model",
                        "options": [{ "value": "gemini-4-neon" }]
                    }
                ]
            }
        });
        let parsed = extract_models_from_acp_payload(&acp_payload);
        assert!(parsed.contains(&"gemini-2.5-pro".to_string()));
        assert!(parsed.contains(&"gemini-4-neon".to_string()));

        let cli = "Available models:\n  • gemini-4-neon (default)\n  • claude-sonnet-4-6\n";
        let cli_parsed = parse_cli_model_lines(cli);
        assert_eq!(cli_parsed, vec!["gemini-4-neon", "claude-sonnet-4-6"]);
    }
}
