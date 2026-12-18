use crate::runtime::{find_in_path, models_for_provider, tier1_http};
use crate::traits::SecretStore;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

const REMOTE_SYNC_TIMEOUT: Duration = Duration::from_secs(6);

/// Normalize provider aliases so cache keys and lookups never mismatch.
pub fn canonical_provider_key(provider: &str) -> String {
    let lower = provider.trim().to_lowercase();
    if let Some(desc) = crate::runtime::runtime_descriptor(&lower) {
        return desc.id.into();
    }
    match lower.as_str() {
        "google-ai-studio" | "google" => "gemini".into(),
        "cloudflare-workers-ai" | "cloudflare" => "cloudflare".into(),
        "openrouter" => "openrouter".into(),
        "openai" => "openai".into(),
        "anthropic" => "anthropic".into(),
        "groq" => "groq".into(),
        "higgsfield" => "higgsfield".into(),
        other => {
            let cleaned: String = other
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
                .collect();
            if cleaned.is_empty() || cleaned == "." || cleaned == ".." || cleaned.contains("..") {
                "unknown".into()
            } else {
                cleaned
            }
        }
    }
}

/// Hybrid Remote + Local Provider Model Discovery:
/// 1. Local CLI config/cache files on this PC
/// 2. Direct local CLI / daemon model query (`ollama /api/tags`, `opencode models`, `agy models`, `kiro-cli models`)
/// 3. Local ACP stdio handshake (`gemini --acp`, `devin acp`) & `codex app-server` `model/list`
/// 4. Remote official provider models API (6s timeout) whenever a key/token exists in `keyring` or env
/// 5. Disk cache fallback if all live sources were empty
/// 6. Built-in fallback catalog always merged (deduplicated, preserving order)
/// 7. Persisted to `~/.local/share/quel/provider-models/<key>.json`
pub async fn sync_models_for_provider_live(provider: &str) -> Vec<String> {
    sync_models_for_provider_with_secrets(provider, None).await
}

pub async fn sync_models_for_provider_with_secrets(
    provider: &str,
    secrets: Option<&dyn SecretStore>,
) -> Vec<String> {
    let key = canonical_provider_key(provider);

    let local_cfg_models = read_local_provider_config_models(&key);
    let cli_models = query_local_cli_models(&key).await;
    let proto_models = query_local_protocol_models(&key).await;
    let remote_models = query_remote_api_models(&key, secrets).await;
    let cached = load_local_provider_cache(&key).unwrap_or_default();
    let fallback: Vec<String> = models_for_provider(&key)
        .into_iter()
        .map(str::to_string)
        .collect();

    let models = merge_provider_model_sources(
        local_cfg_models,
        cli_models,
        proto_models,
        remote_models,
        cached,
        fallback,
    );

    if !models.is_empty() {
        save_local_provider_cache(&key, &models);
    }
    models
}

/// Deterministic merge of all model sources (deduplicated, preserving priority order).
/// Never truncates early when local config has only 1 model.
pub fn merge_provider_model_sources(
    local_cfg: Vec<String>,
    local_cli: Vec<String>,
    local_proto: Vec<String>,
    remote_api: Vec<String>,
    cached: Vec<String>,
    fallback: Vec<String>,
) -> Vec<String> {
    let mut models = Vec::new();
    merge_unique(&mut models, local_cfg);
    merge_unique(&mut models, local_cli);
    merge_unique(&mut models, local_proto);
    merge_unique(&mut models, remote_api);
    if models.is_empty() {
        merge_unique(&mut models, cached);
    }
    merge_unique(&mut models, fallback);
    models
}

async fn resolve_secret(
    secrets: Option<&dyn SecretStore>,
    keychain_alias: &str,
    env_vars: &[&str],
) -> Option<String> {
    if let Some(store) = secrets
        && let Ok(Some(val)) = store.get(keychain_alias).await
    {
        let trimmed = val.trim().to_string();
        if !trimmed.is_empty() {
            return Some(trimmed);
        }
    }
    for var in env_vars {
        if let Ok(val) = std::env::var(var) {
            let trimmed = val.trim().to_string();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

async fn query_remote_api_models(key: &str, secrets: Option<&dyn SecretStore>) -> Vec<String> {
    match key {
        "openrouter" => {
            let Some(token) = resolve_secret(
                secrets,
                crate::auth::OPENROUTER_KEYCHAIN_ALIAS,
                &["OPENROUTER_API_KEY"],
            )
            .await
            else {
                return Vec::new();
            };
            fetch_remote_models_from_endpoint(
                key,
                "https://openrouter.ai",
                Some(&token),
                None,
            )
            .await
        }
        "openai" | "codex" => {
            let Some(token) =
                resolve_secret(secrets, "openai_api_key", &["OPENAI_API_KEY"]).await
            else {
                return Vec::new();
            };
            fetch_remote_models_from_endpoint(
                "openai",
                "https://api.openai.com",
                Some(&token),
                None,
            )
            .await
        }
        "anthropic" | "claude" => {
            let Some(token) =
                resolve_secret(secrets, "anthropic_api_key", &["ANTHROPIC_API_KEY"]).await
            else {
                return Vec::new();
            };
            fetch_remote_models_from_endpoint(
                "anthropic",
                "https://api.anthropic.com",
                Some(&token),
                None,
            )
            .await
        }
        "gemini" => {
            let Some(token) = resolve_secret(
                secrets,
                "gemini_api_key",
                &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
            )
            .await
            else {
                return Vec::new();
            };
            fetch_remote_models_from_endpoint(
                "gemini",
                "https://generativelanguage.googleapis.com",
                Some(&token),
                None,
            )
            .await
        }
        "groq" => {
            let Some(token) = resolve_secret(secrets, "groq_api_key", &["GROQ_API_KEY"]).await
            else {
                return Vec::new();
            };
            fetch_remote_models_from_endpoint(
                "groq",
                "https://api.groq.com",
                Some(&token),
                None,
            )
            .await
        }
        "cloudflare" => {
            let Some(token) = resolve_secret(
                secrets,
                "cloudflare_api_token",
                &["CLOUDFLARE_API_TOKEN", "CF_API_TOKEN"],
            )
            .await
            else {
                return Vec::new();
            };
            let Some(account_id) = resolve_secret(
                secrets,
                "cloudflare_account_id",
                &["CLOUDFLARE_ACCOUNT_ID", "CF_ACCOUNT_ID"],
            )
            .await
            else {
                return Vec::new();
            };
            fetch_remote_models_from_endpoint(
                "cloudflare",
                "https://api.cloudflare.com",
                Some(&token),
                Some(&account_id),
            )
            .await
        }
        "higgsfield" => {
            let Some(token) =
                resolve_secret(secrets, "higgsfield_api_key", &["HIGGSFIELD_API_KEY"]).await
            else {
                return Vec::new();
            };
            fetch_remote_models_from_endpoint(
                "higgsfield",
                "https://platform.higgsfield.ai",
                Some(&token),
                None,
            )
            .await
        }
        "ollama" => {
            let base = std::env::var("OLLAMA_HOST")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "http://127.0.0.1:11434".to_string());
            fetch_remote_models_from_endpoint("ollama", &base, None, None).await
        }
        _ => Vec::new(),
    }
}

/// Fetch and parse models from a provider's official models endpoint (with a 6s timeout).
/// Exposed for unit testing against mocked local HTTP servers.
pub async fn fetch_remote_models_from_endpoint(
    provider_key: &str,
    base_url: &str,
    token: Option<&str>,
    account_id: Option<&str>,
) -> Vec<String> {
    let base = base_url.trim_end_matches('/');
    let client = crate::http::shared_http_client();

    let req = match provider_key {
        "openrouter" => {
            let mut r = client.get(format!("{base}/api/v1/models"));
            if let Some(t) = token {
                r = r.bearer_auth(t);
            }
            r
        }
        "openai" | "codex" => {
            let mut r = client.get(format!("{base}/v1/models"));
            if let Some(t) = token {
                r = r.bearer_auth(t);
            }
            r
        }
        "anthropic" | "claude" => {
            let mut r = client
                .get(format!("{base}/v1/models"))
                .header("anthropic-version", "2023-06-01");
            if let Some(t) = token {
                r = r.header("x-api-key", t);
            }
            r
        }
        "gemini" => {
            let mut r = client.get(format!("{base}/v1beta/models?pageSize=100"));
            if let Some(t) = token {
                r = r.header("x-goog-api-key", t);
            }
            r
        }
        "groq" => {
            let mut r = client.get(format!("{base}/openai/v1/models"));
            if let Some(t) = token {
                r = r.bearer_auth(t);
            }
            r
        }
        "cloudflare" => {
            let Some(acct) = account_id else {
                return Vec::new();
            };
            let mut r = client.get(format!(
                "{base}/client/v4/accounts/{acct}/ai/models/search?per_page=100"
            ));
            if let Some(t) = token {
                r = r.bearer_auth(t);
            }
            r
        }
        "higgsfield" => {
            let mut r = client.get(format!("{base}/v1/models"));
            if let Some(t) = token {
                r = r.bearer_auth(t);
            }
            r
        }
        "ollama" => client.get(format!("{base}/api/tags")),
        _ => return Vec::new(),
    };

    let Ok(resp) = tokio::time::timeout(REMOTE_SYNC_TIMEOUT, req.send()).await else {
        return Vec::new();
    };
    let Ok(resp) = resp else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(payload) = resp.json::<Value>().await else {
        return Vec::new();
    };
    parse_remote_models_payload(provider_key, &payload)
}

/// Parse provider-specific JSON model catalog payloads into canonical model IDs.
pub fn parse_remote_models_payload(provider_key: &str, payload: &Value) -> Vec<String> {
    let mut out = Vec::new();
    match provider_key {
        "openrouter" | "openai" | "codex" | "anthropic" | "claude" | "groq" => {
            if let Some(arr) = payload.get("data").and_then(|v| v.as_array()) {
                for item in arr {
                    if let Some(id) = item.get("id").and_then(|s| s.as_str()) {
                        out.push(id.to_string());
                    }
                }
            }
        }
        "gemini" => {
            if let Some(arr) = payload.get("models").and_then(|v| v.as_array()) {
                for item in arr {
                    if let Some(name) = item.get("name").and_then(|s| s.as_str()) {
                        let clean = name.strip_prefix("models/").unwrap_or(name);
                        out.push(clean.to_string());
                    }
                }
            }
        }
        "cloudflare" => {
            if let Some(arr) = payload.get("result").and_then(|v| v.as_array()) {
                for item in arr {
                    if let Some(name) = item
                        .get("name")
                        .or_else(|| item.get("id"))
                        .and_then(|s| s.as_str())
                    {
                        out.push(name.to_string());
                    }
                }
            }
        }
        "higgsfield" => {
            let arr = payload
                .get("data")
                .or_else(|| payload.get("models"))
                .and_then(|v| v.as_array());
            if let Some(arr) = arr {
                for item in arr {
                    if let Some(id) = item
                        .get("id")
                        .or_else(|| item.get("slug"))
                        .or_else(|| item.get("name"))
                        .and_then(|s| s.as_str())
                    {
                        out.push(id.to_string());
                    }
                }
            }
        }
        "ollama" => {
            if let Some(arr) = payload.get("models").and_then(|v| v.as_array()) {
                for item in arr {
                    if let Some(name) = item.get("name").and_then(|s| s.as_str()) {
                        out.push(name.to_string());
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
            if let Ok(models) = tier1_http::Tier1OllamaClient::localhost()
                .list_models()
                .await
                && !models.is_empty()
            {
                return models;
            }
            if let Some(bin) = find_in_path("ollama")
                && let Some(stdout) = run_cli_with_timeout(&bin, &["list"], 5).await
            {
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
            Vec::new()
        }
        "opencode" => {
            if let Some(bin) = find_in_path("opencode")
                && let Some(stdout) = run_cli_with_timeout(&bin, &["models"], 6).await
            {
                return stdout
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty() && !l.starts_with('─') && l.contains('/'))
                    .take(60)
                    .map(str::to_string)
                    .collect();
            }
            Vec::new()
        }
        "agy" => {
            let bin = find_in_path("agy").or_else(|| find_in_path("antigravity"));
            if let Some(bin) = bin
                && let Some(stdout) = run_cli_with_timeout(&bin, &["models"], 6).await
            {
                let parsed = parse_cli_model_lines(&stdout);
                if !parsed.is_empty() {
                    return parsed;
                }
            }
            Vec::new()
        }
        "kiro" => {
            let bin = find_in_path("kiro-cli").or_else(|| find_in_path("kiro"));
            if let Some(bin) = bin
                && let Some(stdout) = run_cli_with_timeout(&bin, &["models"], 5).await
            {
                let parsed = parse_cli_model_lines(&stdout);
                if !parsed.is_empty() {
                    return parsed;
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

    let _ = stdin
        .write_all(format!("{init_req}\n{sess_req}\n").as_bytes())
        .await;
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

    let _ = stdin
        .write_all(format!("{init_req}\n{list_req}\n").as_bytes())
        .await;
    let _ = stdin.flush().await;

    let mut reader = BufReader::new(stdout).lines();
    let mut found = Vec::new();
    let probe = async {
        while let Ok(Some(line)) = reader.next_line().await {
            if let Ok(val) = serde_json::from_str::<Value>(&line)
                && val.get("id").and_then(|v| v.as_i64()) == Some(2)
            {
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
            if is_model && let Some(choices) = opt.get("options").and_then(|o| o.as_array()) {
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
                    if let Some(rest) = t.strip_prefix("model")
                        && let Some((_, val)) = rest.split_once('=')
                    {
                        let m = val.trim().trim_matches('"').trim_matches('\'');
                        if !m.is_empty() {
                            out.push(m.to_string());
                        }
                    }
                }
            }
            // 2. `~/.codex/models_cache.json` -> Codex CLI's real synced local model cache!
            if let Ok(raw) = std::fs::read_to_string(home.join(".codex/models_cache.json"))
                && let Ok(v) = serde_json::from_str::<Value>(&raw)
                && let Some(arr) = v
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
        "claude" => {
            if let Ok(raw) = std::fs::read_to_string(home.join(".claude/settings.json"))
                && let Ok(v) = serde_json::from_str::<Value>(&raw)
            {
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
        "gemini" => {
            if let Ok(raw) = std::fs::read_to_string(home.join(".gemini/settings.json"))
                && let Ok(v) = serde_json::from_str::<Value>(&raw)
                && let Some(m) = v.get("model").and_then(|m| {
                    m.as_str()
                        .or_else(|| m.get("name").and_then(|n| n.as_str()))
                })
            {
                out.push(m.to_string());
            }
        }
        "opencode" => {
            if let Ok(raw) = std::fs::read_to_string(home.join(".config/opencode/opencode.json"))
                && let Ok(v) = serde_json::from_str::<Value>(&raw)
                && let Some(m) = v.get("model").and_then(|m| m.as_str())
            {
                out.push(m.to_string());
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
                && !out.iter().any(|x| x == clean)
            {
                out.push(clean.to_string());
            }
        }
    }
    out.truncate(50);
    out
}

fn local_cache_path(key: &str) -> Option<PathBuf> {
    if !crate::runtime::is_safe_path_token(key) {
        return None;
    }
    Some(
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("quel")
            .join("provider-models")
            .join(format!("{key}.json")),
    )
}

fn save_local_provider_cache(key: &str, models: &[String]) {
    let Some(path) = local_cache_path(key) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(models) {
        let _ = std::fs::write(path, json);
    }
}

fn load_local_provider_cache(key: &str) -> Option<Vec<String>> {
    let raw = std::fs::read_to_string(local_cache_path(key)?).ok()?;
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

    #[test]
    fn merges_local_remote_and_fallback_without_early_truncation() {
        let local_cfg = vec!["gpt-5-codex".to_string()];
        let remote = vec![
            "gpt-5-codex".to_string(),
            "gpt-5.4".to_string(),
            "o4-mini".to_string(),
            "gpt-4.1".to_string(),
        ];
        let fallback = vec!["o3".to_string(), "default".to_string()];

        let merged = merge_provider_model_sources(
            local_cfg,
            vec![],
            vec![],
            remote,
            vec!["stale-cached".to_string()],
            fallback,
        );

        assert_eq!(
            merged,
            vec![
                "gpt-5-codex",
                "gpt-5.4",
                "o4-mini",
                "gpt-4.1",
                "o3",
                "default"
            ]
        );
    }

    #[test]
    fn parses_all_remote_provider_payloads() {
        let openrouter = json!({
            "data": [
                { "id": "anthropic/claude-sonnet-4" },
                { "id": "google/gemini-2.5-flash" }
            ]
        });
        assert_eq!(
            parse_remote_models_payload("openrouter", &openrouter),
            vec!["anthropic/claude-sonnet-4", "google/gemini-2.5-flash"]
        );

        let gemini = json!({
            "models": [
                { "name": "models/gemini-2.5-pro" },
                { "name": "models/gemini-2.5-flash" }
            ]
        });
        assert_eq!(
            parse_remote_models_payload("gemini", &gemini),
            vec!["gemini-2.5-pro", "gemini-2.5-flash"]
        );

        let cloudflare = json!({
            "result": [
                { "name": "@cf/black-forest-labs/flux-2-klein-4b" },
                { "name": "@cf/myshell-ai/melotts" }
            ]
        });
        assert_eq!(
            parse_remote_models_payload("cloudflare", &cloudflare),
            vec![
                "@cf/black-forest-labs/flux-2-klein-4b",
                "@cf/myshell-ai/melotts"
            ]
        );

        let higgsfield = json!({
            "models": [
                { "id": "soul-2.0" },
                { "slug": "cinema-studio" }
            ]
        });
        assert_eq!(
            parse_remote_models_payload("higgsfield", &higgsfield),
            vec!["soul-2.0", "cinema-studio"]
        );
    }

    #[tokio::test]
    async fn fetches_mocked_remote_v1_models_and_merges_with_single_local_model() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock server");
        let addr = listener.local_addr().expect("local addr");

        let server = tokio::spawn(async move {
            if let Ok((mut stream, _)) = listener.accept().await {
                let mut buf = [0u8; 2048];
                let _ = tokio::io::AsyncReadExt::read(&mut stream, &mut buf).await;
                let body = r#"{"data":[{"id":"gpt-5.4"},{"id":"gpt-5"},{"id":"o4-mini"}]}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            }
        });

        let remote = fetch_remote_models_from_endpoint(
            "openai",
            &format!("http://{addr}"),
            Some("sk-test-token"),
            None,
        )
        .await;
        let _ = server.await;

        assert_eq!(remote, vec!["gpt-5.4", "gpt-5", "o4-mini"]);

        let merged = merge_provider_model_sources(
            vec!["gpt-5-codex".to_string()],
            vec![],
            vec![],
            remote,
            vec![],
            vec!["default".to_string()],
        );
        assert_eq!(
            merged,
            vec!["gpt-5-codex", "gpt-5.4", "gpt-5", "o4-mini", "default"]
        );
    }

    #[test]
    fn provider_cache_key_rejects_path_traversal() {
        assert_eq!(canonical_provider_key("../../etc/passwd"), "unknown");
        assert!(local_cache_path("../escape").is_none());
        assert!(local_cache_path("openai").is_some());
    }
}
