use crate::runtime::custom_registry::{self, CustomApiFormat, CustomProviderConfig};
use crate::runtime::{find_in_path, models_for_provider, tier1_http};
use crate::traits::SecretStore;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

const REMOTE_SYNC_TIMEOUT: Duration = Duration::from_secs(6);
const LOCAL_CLI_SYNC_TIMEOUT: Duration = Duration::from_secs(6);
const LOCAL_PROTO_SYNC_TIMEOUT: Duration = Duration::from_secs(7);
const PROTOCOL_STEP_TIMEOUT: Duration = Duration::from_secs(3);

/// Structured model discovery result for one provider. The TUI shows `warning` in `/providers`
/// so failed credentials, timeouts, or missing CLIs are never silent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSyncReport {
    pub provider: String,
    pub models: Vec<String>,
    /// Concise counts per source, e.g. `local=1 cli=12 proto=0 remote=40 cached=0 fallback=5`.
    pub source_summary: String,
    /// Exact concise reason when a source failed or a credential is missing.
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Default)]
enum SourceOutcome {
    #[default]
    Skipped,
    Ok(Vec<String>),
    SkippedReason(String),
    Failed(String),
}

impl SourceOutcome {
    fn models(&self) -> &[String] {
        match self {
            Self::Ok(v) => v,
            _ => &[],
        }
    }

    fn problem(&self) -> Option<String> {
        match self {
            Self::Failed(e) => Some(e.clone()),
            Self::SkippedReason(r) if !r.trim().is_empty() => Some(r.clone()),
            _ => None,
        }
    }
}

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
        "deepseek" => "deepseek".into(),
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

/// Hybrid Remote + Local Provider Model Discovery (compatibility wrapper returning model IDs).
pub async fn sync_models_for_provider_live(provider: &str) -> Vec<String> {
    sync_models_for_provider_with_secrets(provider, None).await
}

pub async fn sync_models_for_provider_with_secrets(
    provider: &str,
    secrets: Option<&dyn SecretStore>,
) -> Vec<String> {
    sync_models_for_provider_report_with_secrets(provider, secrets)
        .await
        .models
}

/// Structured discovery: local config, local CLI, local protocol handshake, and remote API run
/// concurrently with tight per-source timeouts. Custom providers from `providers.toml` plug into
/// the exact same report path.
pub async fn sync_models_for_provider_report_with_secrets(
    provider: &str,
    secrets: Option<&dyn SecretStore>,
) -> ModelSyncReport {
    let key = canonical_provider_key(provider);
    if let Some(cfg) = custom_registry::custom_provider_config(&key) {
        return sync_custom_provider_report_with_timeout(&cfg, secrets, REMOTE_SYNC_TIMEOUT).await;
    }
    sync_builtin_provider_report(&key, secrets).await
}

pub async fn sync_models_for_provider_report_live(provider: &str) -> ModelSyncReport {
    sync_models_for_provider_report_with_secrets(provider, None).await
}

async fn sync_builtin_provider_report(
    key: &str,
    secrets: Option<&dyn SecretStore>,
) -> ModelSyncReport {
    let local_fut = async { SourceOutcome::Ok(read_local_provider_config_models(key)) };
    let cli_fut = async {
        match tokio::time::timeout(LOCAL_CLI_SYNC_TIMEOUT, query_local_cli_models_result(key)).await
        {
            Ok(outcome) => outcome,
            Err(_) => SourceOutcome::Failed(format!(
                "CLI model query timed out after {}s",
                LOCAL_CLI_SYNC_TIMEOUT.as_secs()
            )),
        }
    };
    let proto_fut = async {
        match tokio::time::timeout(
            LOCAL_PROTO_SYNC_TIMEOUT,
            query_local_protocol_models_result(key),
        )
        .await
        {
            Ok(outcome) => outcome,
            Err(_) => SourceOutcome::Failed(format!(
                "protocol handshake timed out after {}s",
                LOCAL_PROTO_SYNC_TIMEOUT.as_secs()
            )),
        }
    };
    let remote_fut = async {
        match tokio::time::timeout(
            Duration::from_secs(8),
            query_remote_api_models_result(key, secrets),
        )
        .await
        {
            Ok(outcome) => outcome,
            Err(_) => SourceOutcome::Failed("remote API timed out after 8s".into()),
        }
    };
    let (local, cli, proto, remote) = tokio::join!(local_fut, cli_fut, proto_fut, remote_fut);
    let local_models = local.models().to_vec();
    let cli_models = cli.models().to_vec();
    let proto_models = proto.models().to_vec();
    let remote_models = remote.models().to_vec();
    let cached = load_local_provider_cache(key).unwrap_or_default();
    let fallback: Vec<String> = models_for_provider(key)
        .into_iter()
        .map(str::to_string)
        .collect();
    let mut live_models = Vec::new();
    merge_unique(&mut live_models, local_models.clone());
    merge_unique(&mut live_models, cli_models.clone());
    merge_unique(&mut live_models, proto_models.clone());
    merge_unique(&mut live_models, remote_models.clone());
    let live_succeeded = !live_models.is_empty();

    let models = merge_provider_model_sources(
        local_models.clone(),
        cli_models.clone(),
        proto_models.clone(),
        remote_models.clone(),
        cached.clone(),
        fallback.clone(),
    );
    let source_summary = format!(
        "local={} cli={} proto={} remote={} cached={} fallback={}",
        local_models.len(),
        cli_models.len(),
        proto_models.len(),
        remote_models.len(),
        cached.len(),
        fallback.len()
    );
    let mut warnings = Vec::new();
    for (label, outcome) in [("CLI", &cli), ("protocol", &proto), ("remote API", &remote)] {
        if let Some(problem) = outcome.problem() {
            warnings.push(format!("{label}: {problem}"));
        }
    }
    let warning = warnings_to_option(warnings);
    if live_succeeded {
        save_local_provider_cache(key, &live_models);
    }
    ModelSyncReport {
        provider: key.to_string(),
        models,
        source_summary,
        warning,
    }
}

fn warnings_to_option(warnings: Vec<String>) -> Option<String> {
    if warnings.is_empty() {
        return None;
    }
    let mut unique = Vec::new();
    for w in warnings {
        let w = w.trim().to_string();
        if !w.is_empty() && !unique.iter().any(|x| x == &w) {
            unique.push(w);
        }
    }
    if unique.is_empty() {
        return None;
    }
    let mut out = unique.join("; ");
    if out.chars().count() > 240 {
        out = out.chars().take(237).collect::<String>() + "...";
    }
    Some(out)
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

/// Resolve a credential from OS keychain, standard env vars, AND read-only CLI auth files.
async fn resolve_provider_credential(
    key: &str,
    secrets: Option<&dyn SecretStore>,
    keychain_alias: &str,
    env_vars: &[&str],
) -> Option<String> {
    if let Some(v) = resolve_secret(secrets, keychain_alias, env_vars).await {
        return Some(v);
    }
    read_cli_auth_token(key)
}

fn provider_auth_aliases(key: &str) -> Vec<String> {
    match key {
        "openai" | "codex" => vec!["openai".into(), "codex".into()],
        "anthropic" | "claude" => vec!["anthropic".into(), "claude".into()],
        "gemini" | "agy" => vec!["gemini".into(), "google".into()],
        other => vec![other.to_string()],
    }
}

fn token_from_entry(entry: &Value) -> Option<String> {
    if let Some(s) = entry.as_str() {
        let t = s.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    for field in [
        "key",
        "api_key",
        "apiKey",
        "token",
        "access",
        "access_token",
    ] {
        if let Some(s) = entry.get(field).and_then(|v| v.as_str()) {
            let t = s.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    None
}

/// Read-only CLI auth discovery. Never logs or returns secrets to callers other than the model
/// API request itself.
fn read_cli_auth_token(key: &str) -> Option<String> {
    let home = dirs::home_dir()?;
    read_cli_auth_token_from_home(&home, key)
}

fn read_cli_auth_token_from_home(home: &Path, key: &str) -> Option<String> {
    let aliases = provider_auth_aliases(key);

    // 2. Codex CLI auth (`~/.codex/auth.json`).
    if (key == "openai" || key == "codex")
        && let Ok(raw) = std::fs::read_to_string(home.join(".codex/auth.json"))
        && let Ok(val) = serde_json::from_str::<Value>(&raw)
    {
        if let Some(token) = val
            .get("OPENAI_API_KEY")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(token.to_string());
        }
        if let Some(token) = val
            .pointer("/tokens/access_token")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(token.to_string());
        }
    }

    // 3. Claude CLI auth (`~/.claude/.credentials.json`).
    if key == "anthropic" || key == "claude" {
        for rel in [
            ".claude/.credentials.json",
            ".config/claude/.credentials.json",
        ] {
            if let Ok(raw) = std::fs::read_to_string(home.join(rel))
                && let Ok(val) = serde_json::from_str::<Value>(&raw)
            {
                for pointer in [
                    "/claudeAiOauth/accessToken",
                    "/accessToken",
                    "/oauth/access_token",
                ] {
                    if let Some(token) = val
                        .pointer(pointer)
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        return Some(token.to_string());
                    }
                }
            }
        }
    }

    // 4. Gemini CLI auth (`~/.gemini/oauth_creds.json`, `~/.gemini/settings.json`).
    if key == "gemini" || key == "agy" {
        for rel in [
            ".gemini/oauth_creds.json",
            ".config/gemini/oauth_creds.json",
        ] {
            if let Ok(raw) = std::fs::read_to_string(home.join(rel))
                && let Ok(val) = serde_json::from_str::<Value>(&raw)
                && let Some(token) = val
                    .get("access_token")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            {
                return Some(token.to_string());
            }
        }
        for rel in [".gemini/settings.json", ".config/gemini/settings.json"] {
            if let Ok(raw) = std::fs::read_to_string(home.join(rel))
                && let Ok(val) = serde_json::from_str::<Value>(&raw)
            {
                for field in ["apiKey", "api_key"] {
                    if let Some(token) = val
                        .get(field)
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        return Some(token.to_string());
                    }
                }
            }
        }
    }

    // 5. OpenCode / shared auth.json files (api key or oauth access token per provider).
    for rel in [
        ".config/opencode/auth.json",
        ".local/share/opencode/auth.json",
    ] {
        if let Ok(raw) = std::fs::read_to_string(home.join(rel))
            && let Ok(val) = serde_json::from_str::<Value>(&raw)
            && let Some(obj) = val.as_object()
        {
            for alias in &aliases {
                if let Some(entry) = obj.get(alias)
                    && let Some(token) = token_from_entry(entry)
                {
                    return Some(token);
                }
            }
            if let Some(token) = token_from_entry(&val) {
                return Some(token);
            }
        }
    }

    None
}

async fn query_remote_api_models_result(
    key: &str,
    secrets: Option<&dyn SecretStore>,
) -> SourceOutcome {
    let need_key = "no API key found (checked OS keychain, env, CLI auth)";
    match key {
        "openrouter" => {
            let Some(token) = resolve_provider_credential(
                key,
                secrets,
                crate::auth::OPENROUTER_KEYCHAIN_ALIAS,
                &["OPENROUTER_API_KEY"],
            )
            .await
            else {
                return SourceOutcome::SkippedReason(need_key.into());
            };
            remote_outcome("openrouter", "https://openrouter.ai", Some(&token), None).await
        }
        "openai" | "codex" => {
            let Some(token) =
                resolve_provider_credential(key, secrets, "openai_api_key", &["OPENAI_API_KEY"])
                    .await
            else {
                return SourceOutcome::SkippedReason(need_key.into());
            };
            remote_outcome("openai", "https://api.openai.com", Some(&token), None).await
        }
        "anthropic" | "claude" => {
            let Some(token) = resolve_provider_credential(
                key,
                secrets,
                "anthropic_api_key",
                &["ANTHROPIC_API_KEY"],
            )
            .await
            else {
                return SourceOutcome::SkippedReason(need_key.into());
            };
            remote_outcome("anthropic", "https://api.anthropic.com", Some(&token), None).await
        }
        "gemini" => {
            let Some(token) = resolve_provider_credential(
                key,
                secrets,
                "gemini_api_key",
                &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
            )
            .await
            else {
                return SourceOutcome::SkippedReason(need_key.into());
            };
            remote_outcome(
                "gemini",
                "https://generativelanguage.googleapis.com",
                Some(&token),
                None,
            )
            .await
        }
        "groq" => {
            let Some(token) =
                resolve_provider_credential(key, secrets, "groq_api_key", &["GROQ_API_KEY"]).await
            else {
                return SourceOutcome::SkippedReason(need_key.into());
            };
            remote_outcome("groq", "https://api.groq.com", Some(&token), None).await
        }
        "deepseek" => {
            let Some(token) = resolve_provider_credential(
                key,
                secrets,
                "deepseek_api_key",
                &["DEEPSEEK_API_KEY"],
            )
            .await
            else {
                return SourceOutcome::SkippedReason(need_key.into());
            };
            remote_outcome("deepseek", "https://api.deepseek.com", Some(&token), None).await
        }
        "cloudflare" => {
            let Some(token) = resolve_provider_credential(
                key,
                secrets,
                "cloudflare_api_token",
                &["CLOUDFLARE_API_TOKEN", "CF_API_TOKEN"],
            )
            .await
            else {
                return SourceOutcome::SkippedReason(need_key.into());
            };
            let Some(account_id) = resolve_secret(
                secrets,
                "cloudflare_account_id",
                &["CLOUDFLARE_ACCOUNT_ID", "CF_ACCOUNT_ID"],
            )
            .await
            else {
                return SourceOutcome::SkippedReason(
                    "no Cloudflare account ID found (set CLOUDFLARE_ACCOUNT_ID)".into(),
                );
            };
            remote_outcome(
                "cloudflare",
                "https://api.cloudflare.com",
                Some(&token),
                Some(&account_id),
            )
            .await
        }
        "higgsfield" => {
            let Some(token) = resolve_provider_credential(
                key,
                secrets,
                "higgsfield_api_key",
                &["HIGGSFIELD_API_KEY"],
            )
            .await
            else {
                return SourceOutcome::SkippedReason(need_key.into());
            };
            remote_outcome(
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
            remote_outcome("ollama", &base, None, None).await
        }
        _ => SourceOutcome::Skipped,
    }
}

async fn remote_outcome(
    provider_key: &str,
    base_url: &str,
    token: Option<&str>,
    account_id: Option<&str>,
) -> SourceOutcome {
    match fetch_remote_models_from_endpoint_result(
        provider_key,
        base_url,
        token,
        account_id,
        REMOTE_SYNC_TIMEOUT,
    )
    .await
    {
        Ok(models) if models.is_empty() => SourceOutcome::Failed("returned no models".into()),
        Ok(models) => SourceOutcome::Ok(models),
        Err(e) => SourceOutcome::Failed(e),
    }
}

async fn send_json_request(
    req: reqwest::RequestBuilder,
    timeout: Duration,
) -> Result<Value, String> {
    let resp = tokio::time::timeout(timeout, req.send())
        .await
        .map_err(|_| format!("timed out after {}", fmt_timeout(timeout)))?
        .map_err(|e| {
            if e.is_timeout() {
                format!("timed out after {}", fmt_timeout(timeout))
            } else if e.is_connect() {
                "connection failed (is the endpoint reachable?)".to_string()
            } else {
                format!("request failed: {}", truncate_reason(&e.to_string()))
            }
        })?;
    let status = resp.status();
    if !status.is_success() {
        let reason = status.canonical_reason().unwrap_or("");
        let hint = match status.as_u16() {
            401 | 403 => " (check API key)",
            429 => " (rate limited)",
            _ => "",
        };
        return Err(if reason.is_empty() {
            format!("HTTP {}{}", status.as_u16(), hint)
        } else {
            format!("HTTP {} {}{}", status.as_u16(), reason, hint)
        });
    }
    resp.json::<Value>()
        .await
        .map_err(|_| "returned invalid JSON".to_string())
}

fn redact_secret(text: &str, secret: Option<&str>) -> String {
    match secret.map(str::trim).filter(|s| !s.is_empty()) {
        Some(secret) => text.replace(secret, "[redacted]"),
        None => text.to_string(),
    }
}

fn fmt_timeout(d: Duration) -> String {
    let secs = d.as_secs_f32();
    if secs >= 1.0 && (secs.fract() == 0.0) {
        format!("{}s", secs as u64)
    } else if secs >= 1.0 {
        format!("{secs:.1}s")
    } else {
        format!("{}ms", d.as_millis())
    }
}

fn truncate_reason(s: &str) -> String {
    let one_line = s.lines().next().unwrap_or("").trim();
    if one_line.chars().count() > 140 {
        one_line.chars().take(137).collect::<String>() + "..."
    } else {
        one_line.to_string()
    }
}

/// Fetch and parse models from a provider's official models endpoint with a tight timeout.
pub async fn fetch_remote_models_from_endpoint_result(
    provider_key: &str,
    base_url: &str,
    token: Option<&str>,
    account_id: Option<&str>,
    timeout: Duration,
) -> Result<Vec<String>, String> {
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
                if t.starts_with("sk-ant-oat") {
                    r = r
                        .bearer_auth(t)
                        .header("anthropic-beta", "oauth-2025-04-20");
                } else {
                    r = r.header("x-api-key", t);
                }
            }
            r
        }
        "gemini" => {
            let mut r = client.get(format!("{base}/v1beta/models?pageSize=100"));
            if let Some(t) = token {
                if t.starts_with("AIza") {
                    r = r.header("x-goog-api-key", t);
                } else {
                    r = r.bearer_auth(t);
                }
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
        "deepseek" => {
            let mut r = client.get(format!("{base}/models"));
            if let Some(t) = token {
                r = r.bearer_auth(t);
            }
            r
        }
        "cloudflare" => {
            let Some(acct) = account_id else {
                return Err("no Cloudflare account ID".into());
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
        _ => return Err("unsupported provider endpoint".into()),
    };

    let payload = send_json_request(req, timeout).await?;
    let models = parse_remote_models_payload(provider_key, &payload);
    if models.is_empty() {
        Err("returned no models".into())
    } else {
        Ok(models)
    }
}

/// Compatibility wrapper returning an empty list on failure (existing callers/tests).
pub async fn fetch_remote_models_from_endpoint(
    provider_key: &str,
    base_url: &str,
    token: Option<&str>,
    account_id: Option<&str>,
) -> Vec<String> {
    fetch_remote_models_from_endpoint_result(
        provider_key,
        base_url,
        token,
        account_id,
        REMOTE_SYNC_TIMEOUT,
    )
    .await
    .unwrap_or_default()
}

fn collect_openai_style_models(payload: &Value, out: &mut Vec<String>) {
    if let Some(arr) = payload.get("data").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(id) = item
                .get("id")
                .or_else(|| item.get("name"))
                .or_else(|| item.get("model"))
                .and_then(|s| s.as_str())
            {
                out.push(id.to_string());
            } else if let Some(s) = item.as_str() {
                out.push(s.to_string());
            }
        }
    } else if let Some(arr) = payload.get("models").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(id) = item
                .get("id")
                .or_else(|| item.get("name"))
                .or_else(|| item.get("slug"))
                .and_then(|s| s.as_str())
            {
                out.push(id.to_string());
            } else if let Some(s) = item.as_str() {
                out.push(s.to_string());
            }
        }
    } else if let Some(arr) = payload.as_array() {
        for item in arr {
            if let Some(s) = item.as_str() {
                out.push(s.to_string());
            } else if let Some(id) = item.get("id").and_then(|s| s.as_str()) {
                out.push(id.to_string());
            }
        }
    }
}

fn collect_gemini_style_models(payload: &Value, out: &mut Vec<String>) {
    if let Some(arr) = payload.get("models").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(name) = item.get("name").and_then(|s| s.as_str()) {
                out.push(name.strip_prefix("models/").unwrap_or(name).to_string());
            } else if let Some(id) = item.get("id").and_then(|s| s.as_str()) {
                out.push(id.to_string());
            }
        }
    } else {
        collect_openai_style_models(payload, out);
    }
}

fn parse_custom_models_payload(format: CustomApiFormat, payload: &Value) -> Vec<String> {
    let mut raw = Vec::new();
    match format {
        CustomApiFormat::Gemini => collect_gemini_style_models(payload, &mut raw),
        CustomApiFormat::OpenAiCompat | CustomApiFormat::Anthropic => {
            collect_openai_style_models(payload, &mut raw)
        }
    }
    let mut dedup = Vec::new();
    merge_unique(&mut dedup, raw);
    dedup
}

/// Parse provider-specific JSON model catalog payloads into canonical model IDs.
pub fn parse_remote_models_payload(provider_key: &str, payload: &Value) -> Vec<String> {
    let mut out = Vec::new();
    match provider_key {
        "openrouter" | "openai" | "codex" | "anthropic" | "claude" | "groq" | "deepseek" => {
            collect_openai_style_models(payload, &mut out);
        }
        "gemini" => {
            collect_gemini_style_models(payload, &mut out);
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

// ---------------------------------------------------------------------------------------------
// Custom API provider sync (providers.toml)
// ---------------------------------------------------------------------------------------------

/// Sync one custom provider. `openai_compat` uses `GET {base_url}/models` by default, or the
/// configured `models_endpoint`, with the key from `custom_provider:<id>` keychain alias,
/// `api_key_env`, or read-only CLI auth files.
pub async fn sync_custom_provider_report(
    cfg: &CustomProviderConfig,
    secrets: Option<&dyn SecretStore>,
) -> ModelSyncReport {
    sync_custom_provider_report_with_timeout(cfg, secrets, REMOTE_SYNC_TIMEOUT).await
}

pub async fn sync_custom_provider_report_with_timeout(
    cfg: &CustomProviderConfig,
    secrets: Option<&dyn SecretStore>,
    timeout: Duration,
) -> ModelSyncReport {
    let alias = cfg.keychain_alias();
    let mut token = resolve_secret(secrets, &alias, &[]).await;
    if token.is_none()
        && let Some(env_name) = cfg.api_key_env.as_deref()
        && let Ok(v) = std::env::var(env_name)
    {
        let t = v.trim().to_string();
        if !t.is_empty() {
            token = Some(t);
        }
    }
    if token.is_none() {
        token = read_cli_auth_token(&cfg.id);
    }

    let remote = if token.is_none() && cfg.api_key_env.is_some() && !cfg.is_local_endpoint() {
        SourceOutcome::SkippedReason(format!(
            "no API key found (set {} or save key in OS keychain alias {})",
            cfg.api_key_env.as_deref().unwrap_or("API_KEY"),
            alias
        ))
    } else {
        match tokio::time::timeout(
            timeout,
            fetch_custom_models_result(cfg, token.as_deref(), timeout),
        )
        .await
        {
            Ok(Ok(models)) if models.is_empty() => {
                SourceOutcome::Failed("returned no models".into())
            }
            Ok(Ok(models)) => SourceOutcome::Ok(models),
            Ok(Err(e)) => SourceOutcome::Failed(e),
            Err(_) => SourceOutcome::Failed(format!("timed out after {}", fmt_timeout(timeout))),
        }
    };

    let mut static_models = Vec::new();
    if let Some(default_model) = &cfg.default_model {
        merge_unique(&mut static_models, vec![default_model.clone()]);
    }
    for model in &cfg.models {
        merge_unique(&mut static_models, vec![model.clone()]);
    }
    let mut models = Vec::new();
    merge_unique(&mut models, remote.models().to_vec());
    merge_unique(&mut models, static_models.clone());
    let cached = load_local_provider_cache(&cfg.id).unwrap_or_default();
    if models.is_empty() {
        merge_unique(&mut models, cached.clone());
    }
    let mut warning = remote
        .problem()
        .map(|p| format!("remote API: {}", redact_secret(&p, token.as_deref())));
    if models.is_empty() && warning.is_none() {
        warning = Some("remote API returned no models and no static models are configured".into());
    }
    let endpoint = redact_secret(&cfg.resolved_models_endpoint(), token.as_deref());
    let source_summary = format!(
        "remote={} static={} cached={} endpoint={}",
        remote.models().len(),
        static_models.len(),
        cached.len(),
        endpoint
    );
    let live_remote_models = remote.models().to_vec();
    if !live_remote_models.is_empty() {
        save_local_provider_cache(&cfg.id, &live_remote_models);
    }
    ModelSyncReport {
        provider: cfg.id.clone(),
        models,
        source_summary,
        warning,
    }
}

async fn fetch_custom_models_result(
    cfg: &CustomProviderConfig,
    token: Option<&str>,
    timeout: Duration,
) -> Result<Vec<String>, String> {
    let endpoint = cfg.resolved_models_endpoint();
    let client = crate::http::shared_http_client();
    let mut req = match cfg.api_format {
        CustomApiFormat::OpenAiCompat => {
            let mut r = client.get(&endpoint);
            if let Some(t) = token {
                r = r.bearer_auth(t);
            }
            r
        }
        CustomApiFormat::Anthropic => {
            let mut r = client
                .get(&endpoint)
                .header("anthropic-version", "2023-06-01");
            if let Some(t) = token {
                if t.starts_with("sk-ant-oat") {
                    r = r
                        .bearer_auth(t)
                        .header("anthropic-beta", "oauth-2025-04-20");
                } else {
                    r = r.header("x-api-key", t);
                }
            }
            r
        }
        CustomApiFormat::Gemini => {
            let mut r = client.get(&endpoint);
            if let Some(t) = token {
                if t.starts_with("AIza") {
                    r = r.header("x-goog-api-key", t);
                } else {
                    r = r.bearer_auth(t);
                }
            }
            r
        }
    };
    req = req.header("accept", "application/json");
    let payload = send_json_request(req, timeout).await?;
    let models = parse_custom_models_payload(cfg.api_format, &payload);
    if models.is_empty() {
        Err("returned no models".into())
    } else {
        Ok(models)
    }
}

// ---------------------------------------------------------------------------------------------
// Local CLI / protocol discovery
// ---------------------------------------------------------------------------------------------

fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            out.push(c);
            continue;
        }
        match chars.peek().copied() {
            Some('[') => {
                // CSI: parameter/intermediate bytes 0x20..=0x3F, final byte 0x40..=0x7E.
                chars.next();
                for nc in chars.by_ref() {
                    if ('@'..='~').contains(&nc) {
                        break;
                    }
                }
            }
            Some(']') => {
                // OSC: terminated by BEL or ST (ESC \\ or C1 ST).
                chars.next();
                while let Some(nc) = chars.next() {
                    if nc == '\x07' || nc == '\u{009c}' {
                        break;
                    }
                    if nc == '\x1b' && chars.peek() == Some(&'\\') {
                        chars.next();
                        break;
                    }
                }
            }
            Some('P') | Some('X') | Some('^') | Some('_') => {
                // DCS/SOS/PM/APC string control sequences, terminated by ST.
                chars.next();
                while let Some(nc) = chars.next() {
                    if nc == '\x07' || nc == '\u{009c}' {
                        break;
                    }
                    if nc == '\x1b' && chars.peek() == Some(&'\\') {
                        chars.next();
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

async fn run_cli_with_timeout_result(
    bin: &PathBuf,
    args: &[&str],
    timeout_secs: u64,
) -> Result<String, String> {
    let bin_label = bin
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| bin.display().to_string());
    let cmd_label = if args.is_empty() {
        format!("`{bin_label}`")
    } else {
        format!("`{bin_label} {}`", args.join(" "))
    };
    let mut cmd = Command::new(bin);
    cmd.args(args).stdin(Stdio::null()).kill_on_drop(true);
    let out = tokio::time::timeout(Duration::from_secs(timeout_secs), cmd.output())
        .await
        .map_err(|_| format!("{cmd_label} timed out after {timeout_secs}s"))?
        .map_err(|e| format!("{cmd_label} failed to start: {e}"))?;
    if !out.status.success() {
        let code = out
            .status
            .code()
            .map(|c| c.to_string())
            .unwrap_or_else(|| "signal".into());
        return Err(format!("{cmd_label} exited {code}"));
    }
    Ok(strip_ansi(&String::from_utf8_lossy(&out.stdout)))
}

fn resolve_cli_bin(bin: &str) -> Option<PathBuf> {
    let expanded = custom_registry::expand_tilde(bin);
    if (expanded.components().count() > 1 || expanded.is_absolute()) && expanded.is_file() {
        return Some(expanded);
    }
    find_in_path(bin.trim())
}

async fn query_local_cli_models_result(key: &str) -> SourceOutcome {
    match key {
        "ollama" => {
            if let Ok(Ok(models)) = tokio::time::timeout(
                Duration::from_secs(4),
                tier1_http::Tier1OllamaClient::localhost().list_models(),
            )
            .await
                && !models.is_empty()
            {
                return SourceOutcome::Ok(models);
            }
            let Some(bin) = find_in_path("ollama") else {
                return SourceOutcome::Failed("`ollama` CLI not found on PATH".into());
            };
            match run_cli_with_timeout_result(&bin, &["list"], 5).await {
                Ok(stdout) => {
                    let parsed: Vec<String> = stdout
                        .lines()
                        .skip(1)
                        .filter_map(|l| l.split_whitespace().next())
                        .map(str::to_string)
                        .collect();
                    if parsed.is_empty() {
                        SourceOutcome::Failed("`ollama list` returned no models".into())
                    } else {
                        SourceOutcome::Ok(parsed)
                    }
                }
                Err(e) => SourceOutcome::Failed(e),
            }
        }
        "opencode" => {
            let Some(bin) = find_in_path("opencode") else {
                return SourceOutcome::Failed("`opencode` CLI not found on PATH".into());
            };
            match run_cli_with_timeout_result(&bin, &["models"], 6).await {
                Ok(stdout) => {
                    let parsed = parse_opencode_model_lines(&stdout);
                    if parsed.is_empty() {
                        SourceOutcome::Failed("`opencode models` returned no models".into())
                    } else {
                        SourceOutcome::Ok(parsed)
                    }
                }
                Err(e) => SourceOutcome::Failed(e),
            }
        }
        "agy" => {
            let bin = find_in_path("agy").or_else(|| find_in_path("antigravity"));
            let Some(bin) = bin else {
                return SourceOutcome::Failed("`agy` CLI not found on PATH".into());
            };
            match run_cli_with_timeout_result(&bin, &["models"], 6).await {
                Ok(stdout) => {
                    let parsed = parse_cli_model_lines(&stdout);
                    if parsed.is_empty() {
                        SourceOutcome::Failed("`agy models` returned no models".into())
                    } else {
                        SourceOutcome::Ok(parsed)
                    }
                }
                Err(e) => SourceOutcome::Failed(e),
            }
        }
        "kiro" => {
            let bin = find_in_path("kiro-cli").or_else(|| find_in_path("kiro"));
            let Some(bin) = bin else {
                return SourceOutcome::Failed("`kiro-cli` CLI not found on PATH".into());
            };
            match run_cli_with_timeout_result(&bin, &["models"], 5).await {
                Ok(stdout) => {
                    let parsed = parse_cli_model_lines(&stdout);
                    if parsed.is_empty() {
                        SourceOutcome::Failed("`kiro-cli models` returned no models".into())
                    } else {
                        SourceOutcome::Ok(parsed)
                    }
                }
                Err(e) => SourceOutcome::Failed(e),
            }
        }
        other => {
            // Custom agent CLI live model sync via `models_cmd`.
            if let Some(cfg) = custom_registry::custom_agent_config(other)
                && let Some((cmd, args)) = cfg.effective_models_cmd()
            {
                let Some(bin) = resolve_cli_bin(&cmd) else {
                    return SourceOutcome::Failed(format!("`{cmd}` not found on PATH"));
                };
                let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
                match run_cli_with_timeout_result(&bin, &arg_refs, 6).await {
                    Ok(stdout) => {
                        let mut parsed = parse_cli_model_lines(&stdout);
                        if parsed.is_empty() {
                            parsed = parse_ndjson_model_lines(&stdout);
                        }
                        if parsed.is_empty() {
                            SourceOutcome::Failed(format!(
                                "`{cmd}` models command returned no models"
                            ))
                        } else {
                            SourceOutcome::Ok(parsed)
                        }
                    }
                    Err(e) => SourceOutcome::Failed(e),
                }
            } else {
                SourceOutcome::Skipped
            }
        }
    }
}

fn parse_opencode_model_lines(stdout: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in stdout.lines() {
        let line = raw
            .trim()
            .trim_start_matches(['•', '-', '*', '▸', '●', ' '])
            .trim();
        if line.is_empty()
            || line.starts_with('─')
            || line.starts_with('=')
            || line.starts_with('┌')
            || line.starts_with('│')
            || line.starts_with('└')
        {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("available")
            || lower.starts_with("usage:")
            || lower == "provider"
            || lower == "providers"
            || lower == "name"
            || lower == "model"
            || lower == "models"
        {
            continue;
        }
        let token = line.split_whitespace().next().unwrap_or("");
        let clean = token.trim_matches(['`', ',', '"', '\'']);
        if clean.is_empty()
            || !clean.chars().all(|c| {
                c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':' | '@' | '+')
            })
        {
            continue;
        }
        if !out.iter().any(|x| x == clean) {
            out.push(clean.to_string());
        }
    }
    out
}

fn parse_ndjson_model_lines(stdout: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<Value>(line) {
            if let Some(id) = val
                .get("id")
                .or_else(|| val.get("model"))
                .or_else(|| val.get("name"))
                .or_else(|| val.get("slug"))
                .and_then(|v| v.as_str())
            {
                merge_unique(&mut out, vec![id.to_string()]);
            } else if let Some(models) = val.get("models").and_then(|v| v.as_array()) {
                for item in models {
                    let id = item
                        .get("id")
                        .or_else(|| item.get("name"))
                        .and_then(|v| v.as_str())
                        .or_else(|| item.as_str());
                    if let Some(id) = id {
                        merge_unique(&mut out, vec![id.to_string()]);
                    }
                }
            }
        }
    }
    out
}

async fn send_jsonrpc_message(stdin: &mut tokio::process::ChildStdin, message: &Value) -> bool {
    let mut line = message.to_string();
    line.push('\n');
    if stdin.write_all(line.as_bytes()).await.is_err() {
        return false;
    }
    stdin.flush().await.is_ok()
}

async fn await_jsonrpc_response(
    reader: &mut tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
    id: i64,
    timeout: Duration,
    found: &mut Vec<String>,
    extractor: Option<fn(&Value) -> Vec<String>>,
) -> bool {
    let wait = async {
        while let Ok(Some(line)) = reader.next_line().await {
            if let Ok(val) = serde_json::from_str::<Value>(&line) {
                if let Some(extract) = extractor {
                    let extracted = extract(&val);
                    if !extracted.is_empty() {
                        merge_unique(found, extracted);
                    }
                }
                if val.get("id").and_then(Value::as_i64) == Some(id) {
                    return val.get("error").is_none();
                }
            }
        }
        false
    };
    matches!(tokio::time::timeout(timeout, wait).await, Ok(true))
}

/// T3 Code-style local stdio protocol handshake result:
/// - ACP (`gemini --acp`, `devin acp`): `initialize` response -> `session/new` response -> parse models
/// - Codex (`codex app-server`): `initialize` response -> `initialized` -> `model/list` -> parse IDs
async fn query_local_protocol_models_result(key: &str) -> SourceOutcome {
    match key {
        "gemini" => {
            let Some(bin) = find_in_path("gemini") else {
                return SourceOutcome::Failed("`gemini` CLI not found on PATH".into());
            };
            let models = probe_acp_session_models(&bin, &["--acp"]).await;
            if models.is_empty() {
                SourceOutcome::Failed(
                    "`gemini --acp` returned no models (handshake failed or timed out)".into(),
                )
            } else {
                SourceOutcome::Ok(models)
            }
        }
        "devin" => {
            let Some(bin) = find_in_path("devin") else {
                return SourceOutcome::Failed("`devin` CLI not found on PATH".into());
            };
            let models = probe_acp_session_models(&bin, &["acp"]).await;
            if models.is_empty() {
                SourceOutcome::Failed(
                    "`devin acp` returned no models (handshake failed or timed out)".into(),
                )
            } else {
                SourceOutcome::Ok(models)
            }
        }
        "codex" => {
            let Some(bin) = find_in_path("codex") else {
                return SourceOutcome::Failed("`codex` CLI not found on PATH".into());
            };
            let models = probe_codex_app_server_models(&bin).await;
            if models.is_empty() {
                SourceOutcome::Failed(
                    "`codex app-server` returned no models (handshake failed or timed out)".into(),
                )
            } else {
                SourceOutcome::Ok(models)
            }
        }
        other => {
            if let Some(cfg) = custom_registry::custom_agent_config(other)
                && cfg.output_mode == custom_registry::CustomOutputMode::Acp
            {
                let Some(bin) = resolve_cli_bin(&cfg.binary) else {
                    return SourceOutcome::Failed(format!(
                        "`{}` CLI not found on PATH",
                        cfg.binary
                    ));
                };
                let models = probe_acp_session_models(&bin, &[]).await;
                if models.is_empty() {
                    SourceOutcome::Failed(format!("`{}` ACP handshake returned no models", cfg.id))
                } else {
                    SourceOutcome::Ok(models)
                }
            } else {
                SourceOutcome::Skipped
            }
        }
    }
}

/// Perform a short-lived ACP `initialize` -> `session/new` handshake on a locally installed CLI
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
        let _ = child.kill().await;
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

    let mut reader = BufReader::new(stdout).lines();
    let mut found = Vec::new();
    if !send_jsonrpc_message(&mut stdin, &init_req).await {
        let _ = child.kill().await;
        return found;
    }
    if !await_jsonrpc_response(
        &mut reader,
        1,
        PROTOCOL_STEP_TIMEOUT,
        &mut found,
        Some(extract_models_from_acp_payload),
    )
    .await
    {
        let _ = child.kill().await;
        return found;
    }
    if !send_jsonrpc_message(&mut stdin, &sess_req).await {
        let _ = child.kill().await;
        return found;
    }
    let _ = await_jsonrpc_response(
        &mut reader,
        2,
        PROTOCOL_STEP_TIMEOUT,
        &mut found,
        Some(extract_models_from_acp_payload),
    )
    .await;
    let _ = child.kill().await;
    found
}

/// Probe `codex app-server` over local stdio JSON-RPC (`initialize` -> `initialized` -> `model/list`).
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
        let _ = child.kill().await;
        return Vec::new();
    };

    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": { "clientInfo": { "name": "quel", "version": "0.1.0" } }
    });
    let initialized = json!({
        "jsonrpc": "2.0",
        "method": "initialized",
        "params": {}
    });
    let list_req = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "model/list",
        "params": {}
    });

    let mut reader = BufReader::new(stdout).lines();
    let mut ignored = Vec::new();
    if !send_jsonrpc_message(&mut stdin, &init_req).await {
        let _ = child.kill().await;
        return Vec::new();
    }
    if !await_jsonrpc_response(&mut reader, 1, PROTOCOL_STEP_TIMEOUT, &mut ignored, None).await {
        let _ = child.kill().await;
        return Vec::new();
    }
    if !send_jsonrpc_message(&mut stdin, &initialized).await {
        let _ = child.kill().await;
        return Vec::new();
    }
    if !send_jsonrpc_message(&mut stdin, &list_req).await {
        let _ = child.kill().await;
        return Vec::new();
    }

    let mut found = Vec::new();
    let probe = async {
        while let Ok(Some(line)) = reader.next_line().await {
            if let Ok(val) = serde_json::from_str::<Value>(&line)
                && val.get("id").and_then(|v| v.as_i64()) == Some(2)
            {
                if val.get("error").is_some() {
                    break;
                }
                if let Some(arr) = val
                    .get("result")
                    .and_then(|r| r.get("data").or_else(|| r.get("models")))
                    .and_then(|d| d.as_array())
                {
                    let mut ids = Vec::new();
                    for item in arr {
                        if let Some(id) = item
                            .get("id")
                            .or_else(|| item.get("model"))
                            .or_else(|| item.get("slug"))
                            .and_then(|v| v.as_str())
                        {
                            ids.push(id.to_string());
                        }
                    }
                    merge_unique(&mut found, ids);
                }
                break;
            }
        }
    };
    let _ = tokio::time::timeout(PROTOCOL_STEP_TIMEOUT, probe).await;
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
            // 1. `~/.codex/config.toml` -> active `model = "..."` (exact key only; never
            // `model_provider` or `model_reasoning_effort`).
            if let Ok(raw) = std::fs::read_to_string(home.join(".codex/config.toml")) {
                out.extend(parse_codex_config_models(&raw));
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
        "ollama" => {
            if let Ok(raw) = std::fs::read_to_string(home.join(".ollama/history")) {
                for line in raw.lines().take(5) {
                    if let Some(id) = line.split_whitespace().next()
                        && id.contains(':')
                    {
                        out.push(id.to_string());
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

fn parse_codex_config_models(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let Some((key, value)) = t.split_once('=') else {
            continue;
        };
        if key.trim() != "model" {
            continue;
        }
        let value = value.split('#').next().unwrap_or("");
        let m = value.trim().trim_matches('"').trim_matches('\'');
        if !m.is_empty() {
            out.push(m.to_string());
        }
    }
    out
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
    fn codex_config_only_reads_exact_model_key() {
        let raw = "\
model = \"gpt-5-codex\"\n\
model_provider = \"openai\"\n\
model_reasoning_effort = \"high\"\n\
# model = \"commented-out\"\n";
        assert_eq!(parse_codex_config_models(raw), vec!["gpt-5-codex"]);
    }

    #[test]
    fn opencode_models_allow_non_slash_ids_and_no_take_cap() {
        let mut stdout = String::from("Available models:\nnon-slash-model\n");
        for i in 0..80 {
            stdout.push_str(&format!("provider/model-{i}\n"));
        }
        let parsed = parse_opencode_model_lines(&stdout);
        assert_eq!(parsed.len(), 81);
        assert!(parsed.contains(&"non-slash-model".to_string()));
        assert!(parsed.contains(&"provider/model-79".to_string()));
    }

    #[test]
    fn strip_ansi_handles_csi_final_bytes_and_osc_sequences() {
        let raw = "\x1b[38;5;208mhello\x1b[0m \x1b]0;window title\x07world\x1b]8;;https://x\x1b\\ a\x1b[2~b\x1b[1;2@c";
        assert_eq!(strip_ansi(raw), "hello world abc");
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

        let deepseek =
            json!({ "data": [{ "id": "deepseek-chat" }, { "id": "deepseek-reasoner" }] });
        assert_eq!(
            parse_remote_models_payload("deepseek", &deepseek),
            vec!["deepseek-chat", "deepseek-reasoner"]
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

    #[test]
    fn reads_readonly_cli_auth_tokens_for_all_auth_formats() {
        let home = std::env::temp_dir().join(format!("quel-auth-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(home.join(".config/opencode")).unwrap();
        std::fs::write(
            home.join(".config/opencode/auth.json"),
            r#"{"openai":{"type":"api","key":"sk-opencode-test"},"groq":{"key":"gsk-test"}}"#,
        )
        .unwrap();
        assert_eq!(
            read_cli_auth_token_from_home(&home, "openai").as_deref(),
            Some("sk-opencode-test")
        );
        assert_eq!(
            read_cli_auth_token_from_home(&home, "groq").as_deref(),
            Some("gsk-test")
        );
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        std::fs::write(
            home.join(".codex/auth.json"),
            r#"{"OPENAI_API_KEY":"sk-codex-test"}"#,
        )
        .unwrap();
        assert_eq!(
            read_cli_auth_token_from_home(&home, "codex").as_deref(),
            Some("sk-codex-test")
        );
        std::fs::create_dir_all(home.join(".claude")).unwrap();
        std::fs::write(
            home.join(".claude/.credentials.json"),
            r#"{"claudeAiOauth":{"accessToken":"claude-oauth-test"}}"#,
        )
        .unwrap();
        assert_eq!(
            read_cli_auth_token_from_home(&home, "claude").as_deref(),
            Some("claude-oauth-test")
        );
        std::fs::create_dir_all(home.join(".gemini")).unwrap();
        std::fs::write(
            home.join(".gemini/oauth_creds.json"),
            r#"{"access_token":"ya29-test"}"#,
        )
        .unwrap();
        assert_eq!(
            read_cli_auth_token_from_home(&home, "gemini").as_deref(),
            Some("ya29-test")
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    async fn spawn_http_once(
        status_line: &'static str,
        body: &'static str,
        delay: Duration,
    ) -> (u16, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock");
        let port = listener.local_addr().unwrap().port();
        let handle = tokio::spawn(async move {
            if let Ok((mut stream, _)) = listener.accept().await {
                let mut buf = [0u8; 4096];
                let _ = tokio::io::AsyncReadExt::read(&mut stream, &mut buf).await;
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                let resp = format!(
                    "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            }
        });
        (port, handle)
    }

    fn custom_openai_cfg(port: u16) -> CustomProviderConfig {
        CustomProviderConfig {
            id: format!("mock-provider-{}", uuid::Uuid::new_v4().simple()),
            name: "Mock Provider".into(),
            api_format: CustomApiFormat::OpenAiCompat,
            base_url: format!("http://127.0.0.1:{port}/v1"),
            api_key_env: None,
            default_model: None,
            models: vec![],
            models_endpoint: None,
        }
    }

    fn custom_cfg_for(port: u16, format: CustomApiFormat) -> CustomProviderConfig {
        let suffix = match format {
            CustomApiFormat::OpenAiCompat | CustomApiFormat::Anthropic => "v1",
            CustomApiFormat::Gemini => "v1beta",
        };
        CustomProviderConfig {
            id: format!("mock-provider-{}", uuid::Uuid::new_v4().simple()),
            name: "Mock Provider".into(),
            api_format: format,
            base_url: format!("http://127.0.0.1:{port}/{suffix}"),
            api_key_env: None,
            default_model: None,
            models: vec![],
            models_endpoint: None,
        }
    }

    async fn spawn_http_capture_once(
        status_line: &'static str,
        body: &'static str,
    ) -> (
        u16,
        tokio::sync::oneshot::Receiver<String>,
        tokio::task::JoinHandle<()>,
    ) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock");
        let port = listener.local_addr().unwrap().port();
        let (req_tx, req_rx) = tokio::sync::oneshot::channel();
        let handle = tokio::spawn(async move {
            if let Ok((mut stream, _)) = listener.accept().await {
                let mut read = Vec::new();
                let mut buf = [0u8; 4096];
                while let Ok(n) = stream.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    read.extend_from_slice(&buf[..n]);
                    if read.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                let _ = req_tx.send(String::from_utf8_lossy(&read).into_owned());
                let resp = format!(
                    "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            }
        });
        (port, req_rx, handle)
    }

    #[tokio::test]
    async fn custom_provider_formats_send_expected_auth_headers_and_parse_models() {
        let store = crate::KeychainSecretStore::session_ram_only();

        // OpenAI-compatible: Bearer token, /v1/models, data[].id parsing.
        let (port, req_rx, server) = spawn_http_capture_once(
            "HTTP/1.1 200 OK",
            r#"{"data":[{"id":"oa-fast"},{"id":"oa-pro"}]}"#,
        )
        .await;
        let cfg = custom_cfg_for(port, CustomApiFormat::OpenAiCompat);
        let secret = "sk-openai-compat-secret";
        store
            .set(
                &cfg.keychain_alias(),
                zeroize::Zeroizing::new(secret.into()),
            )
            .await
            .unwrap();
        let report =
            sync_custom_provider_report_with_timeout(&cfg, Some(&store), Duration::from_secs(2))
                .await;
        let request = req_rx.await.unwrap().to_ascii_lowercase();
        let _ = server.await;
        assert_eq!(report.models, vec!["oa-fast", "oa-pro"]);
        assert!(report.warning.is_none(), "{:?}", report.warning);
        assert!(request.starts_with("get /v1/models http/1.1"), "{request}");
        assert!(
            request.contains(&format!("authorization: bearer {secret}")),
            "{request}"
        );

        // Anthropic API key: x-api-key + anthropic-version.
        let (port, req_rx, server) =
            spawn_http_capture_once("HTTP/1.1 200 OK", r#"{"data":[{"id":"claude-api-model"}]}"#)
                .await;
        let cfg = custom_cfg_for(port, CustomApiFormat::Anthropic);
        let secret = "sk-ant-api-secret";
        store
            .set(
                &cfg.keychain_alias(),
                zeroize::Zeroizing::new(secret.into()),
            )
            .await
            .unwrap();
        let report =
            sync_custom_provider_report_with_timeout(&cfg, Some(&store), Duration::from_secs(2))
                .await;
        let request = req_rx.await.unwrap().to_ascii_lowercase();
        let _ = server.await;
        assert_eq!(report.models, vec!["claude-api-model"]);
        assert!(report.warning.is_none(), "{:?}", report.warning);
        assert!(request.starts_with("get /v1/models http/1.1"), "{request}");
        assert!(
            request.contains(&format!("x-api-key: {secret}")),
            "{request}"
        );
        assert!(
            request.contains("anthropic-version: 2023-06-01"),
            "{request}"
        );
        assert!(!request.contains("authorization:"), "{request}");

        // Anthropic OAuth token: Bearer + anthropic-beta, no x-api-key.
        let (port, req_rx, server) = spawn_http_capture_once(
            "HTTP/1.1 200 OK",
            r#"{"data":[{"id":"claude-oauth-model"}]}"#,
        )
        .await;
        let cfg = custom_cfg_for(port, CustomApiFormat::Anthropic);
        let secret = "sk-ant-oat-secret";
        store
            .set(
                &cfg.keychain_alias(),
                zeroize::Zeroizing::new(secret.into()),
            )
            .await
            .unwrap();
        let report =
            sync_custom_provider_report_with_timeout(&cfg, Some(&store), Duration::from_secs(2))
                .await;
        let request = req_rx.await.unwrap().to_ascii_lowercase();
        let _ = server.await;
        assert_eq!(report.models, vec!["claude-oauth-model"]);
        assert!(report.warning.is_none(), "{:?}", report.warning);
        assert!(
            request.contains(&format!("authorization: bearer {secret}")),
            "{request}"
        );
        assert!(
            request.contains("anthropic-beta: oauth-2025-04-20"),
            "{request}"
        );
        assert!(!request.contains("x-api-key:"), "{request}");

        // Gemini Google API key: x-goog-api-key, models[].name parsing strips `models/`.
        let (port, req_rx, server) = spawn_http_capture_once(
            "HTTP/1.1 200 OK",
            r#"{"models":[{"name":"models/gemini-mock"}]}"#,
        )
        .await;
        let cfg = custom_cfg_for(port, CustomApiFormat::Gemini);
        let secret = "AIza-gemini-test-secret";
        store
            .set(
                &cfg.keychain_alias(),
                zeroize::Zeroizing::new(secret.into()),
            )
            .await
            .unwrap();
        let report =
            sync_custom_provider_report_with_timeout(&cfg, Some(&store), Duration::from_secs(2))
                .await;
        let request = req_rx.await.unwrap().to_ascii_lowercase();
        let _ = server.await;
        assert_eq!(report.models, vec!["gemini-mock"]);
        assert!(report.warning.is_none(), "{:?}", report.warning);
        assert!(
            request.starts_with("get /v1beta/models http/1.1"),
            "{request}"
        );
        assert!(
            request.contains(&format!("x-goog-api-key: {}", secret.to_ascii_lowercase())),
            "{request}"
        );
        assert!(!request.contains("authorization:"), "{request}");

        // Gemini OAuth token: Bearer auth instead of x-goog-api-key.
        let (port, req_rx, server) = spawn_http_capture_once(
            "HTTP/1.1 200 OK",
            r#"{"models":[{"name":"models/gemini-oauth"}]}"#,
        )
        .await;
        let cfg = custom_cfg_for(port, CustomApiFormat::Gemini);
        let secret = "oauth-gemini-secret";
        store
            .set(
                &cfg.keychain_alias(),
                zeroize::Zeroizing::new(secret.into()),
            )
            .await
            .unwrap();
        let report =
            sync_custom_provider_report_with_timeout(&cfg, Some(&store), Duration::from_secs(2))
                .await;
        let request = req_rx.await.unwrap().to_ascii_lowercase();
        let _ = server.await;
        assert_eq!(report.models, vec!["gemini-oauth"]);
        assert!(report.warning.is_none(), "{:?}", report.warning);
        assert!(
            request.contains(&format!("authorization: bearer {secret}")),
            "{request}"
        );
        assert!(!request.contains("x-goog-api-key:"), "{request}");

        // Explicit models_endpoint override is used as-is.
        let (port, req_rx, server) = spawn_http_capture_once(
            "HTTP/1.1 200 OK",
            r#"{"data":[{"id":"custom-endpoint-model"}]}"#,
        )
        .await;
        let mut cfg = custom_cfg_for(port, CustomApiFormat::OpenAiCompat);
        cfg.models_endpoint = Some(format!("http://127.0.0.1:{port}/custom/models"));
        let report =
            sync_custom_provider_report_with_timeout(&cfg, None, Duration::from_secs(2)).await;
        let request = req_rx.await.unwrap().to_ascii_lowercase();
        let _ = server.await;
        assert_eq!(report.models, vec!["custom-endpoint-model"]);
        assert!(report.source_summary.contains("/custom/models"));
        assert!(
            request.starts_with("get /custom/models http/1.1"),
            "{request}"
        );
    }

    #[tokio::test]
    async fn custom_provider_sync_warns_missing_key_and_redacts_secrets() {
        let missing = CustomProviderConfig {
            id: format!("mock-missing-{}", uuid::Uuid::new_v4().simple()),
            name: "Missing Key Provider".into(),
            api_format: CustomApiFormat::OpenAiCompat,
            base_url: "https://example.invalid/v1".into(),
            api_key_env: Some("QUEL_TEST_MISSING_PROVIDER_KEY".into()),
            default_model: Some("static-model".into()),
            models: vec![],
            models_endpoint: None,
        };
        let report =
            sync_custom_provider_report_with_timeout(&missing, None, Duration::from_millis(100))
                .await;
        let warning = report.warning.as_deref().unwrap_or("");
        assert!(warning.contains("no API key found"), "{warning}");
        assert!(warning.contains(&missing.keychain_alias()), "{warning}");
        assert!(report.models.contains(&"static-model".to_string()));

        let (port, req_rx, server) = spawn_http_capture_once(
            "HTTP/1.1 401 Unauthorized",
            r#"{"error":{"message":"bad key sk-redact-me"}}"#,
        )
        .await;
        let secret = "sk-redact-me";
        let cfg = custom_cfg_for(port, CustomApiFormat::OpenAiCompat);
        let store = crate::KeychainSecretStore::session_ram_only();
        store
            .set(
                &cfg.keychain_alias(),
                zeroize::Zeroizing::new(secret.into()),
            )
            .await
            .unwrap();
        let report =
            sync_custom_provider_report_with_timeout(&cfg, Some(&store), Duration::from_secs(2))
                .await;
        let request = req_rx.await.unwrap();
        let _ = server.await;
        let warning = report.warning.as_deref().unwrap_or("");
        assert!(warning.contains("HTTP 401"), "{warning}");
        assert!(
            !warning.contains(secret),
            "secret leaked in warning: {warning}"
        );
        assert!(
            !report.source_summary.contains(secret),
            "secret leaked in summary: {}",
            report.source_summary
        );
        assert!(
            !warning.contains("bad key"),
            "response body must not be included: {warning}"
        );
        assert!(!request.is_empty());
        assert_eq!(
            redact_secret(&format!("request failed for {secret}"), Some(secret)),
            "request failed for [redacted]"
        );
    }

    #[tokio::test]
    async fn custom_openai_compat_provider_syncs_from_mocked_v1_models_endpoint() {
        let body = r#"{"data":[{"id":"mock-fast"},{"id":"mock-pro"}]}"#;
        let (port, server) = spawn_http_once("HTTP/1.1 200 OK", body, Duration::ZERO).await;
        let cfg = custom_openai_cfg(port);
        let store = crate::KeychainSecretStore::session_ram_only();
        store
            .set(
                &cfg.keychain_alias(),
                zeroize::Zeroizing::new("sk-mock-key".to_string()),
            )
            .await
            .unwrap();
        let report =
            sync_custom_provider_report_with_timeout(&cfg, Some(&store), Duration::from_secs(2))
                .await;
        let _ = server.await;
        assert_eq!(report.models, vec!["mock-fast", "mock-pro"]);
        assert!(
            report.source_summary.contains("remote=2"),
            "{}",
            report.source_summary
        );
        assert!(report.warning.is_none(), "warning: {:?}", report.warning);
        assert_eq!(report.provider, cfg.id);
    }

    #[tokio::test]
    async fn parallel_sync_report_surfaces_http_401_and_timeout_warnings() {
        let (port_401, server_401) = spawn_http_once(
            "HTTP/1.1 401 Unauthorized",
            r#"{"error":{"message":"invalid api key"}}"#,
            Duration::ZERO,
        )
        .await;
        let cfg_401 = custom_openai_cfg(port_401);
        let store = crate::KeychainSecretStore::session_ram_only();
        store
            .set(
                &cfg_401.keychain_alias(),
                zeroize::Zeroizing::new("sk-bad-key".to_string()),
            )
            .await
            .unwrap();

        let (port_slow, server_slow) = spawn_http_once(
            "HTTP/1.1 200 OK",
            r#"{"data":[{"id":"late"}]}"#,
            Duration::from_millis(400),
        )
        .await;
        let cfg_slow = custom_openai_cfg(port_slow);

        let (bad, slow) = tokio::join!(
            sync_custom_provider_report_with_timeout(
                &cfg_401,
                Some(&store),
                Duration::from_secs(2)
            ),
            sync_custom_provider_report_with_timeout(
                &cfg_slow,
                Some(&store),
                Duration::from_millis(80)
            ),
        );
        let _ = server_401.await;
        let _ = server_slow.await;

        assert!(
            bad.warning
                .as_deref()
                .is_some_and(|w| w.contains("HTTP 401")),
            "401 warning missing: {:?}",
            bad.warning
        );
        assert!(
            slow.warning
                .as_deref()
                .is_some_and(|w| w.contains("timed out")),
            "timeout warning missing: {:?}",
            slow.warning
        );
        assert!(bad.source_summary.contains("remote=0"));
        assert!(slow.source_summary.contains("remote=0"));
    }

    #[tokio::test]
    async fn custom_provider_report_has_live_models_plus_warning_for_bad_key() {
        // A live endpoint returning models and a second custom provider failing 401 both produce
        // structured ModelSyncReport values during one parallel join.
        let (port_ok, server_ok) = spawn_http_once(
            "HTTP/1.1 200 OK",
            r#"{"data":[{"id":"live-a"},{"id":"live-b"},{"id":"live-c"}]}"#,
            Duration::ZERO,
        )
        .await;
        let cfg_ok = custom_openai_cfg(port_ok);
        let report =
            sync_custom_provider_report_with_timeout(&cfg_ok, None, Duration::from_secs(2)).await;
        let _ = server_ok.await;
        assert_eq!(report.models, vec!["live-a", "live-b", "live-c"]);
        assert!(report.warning.is_none());

        let (port_bad, server_bad) =
            spawn_http_once("HTTP/1.1 401 Unauthorized", "{}", Duration::ZERO).await;
        let cfg_bad = custom_openai_cfg(port_bad);
        let store = crate::KeychainSecretStore::session_ram_only();
        store
            .set(
                &cfg_bad.keychain_alias(),
                zeroize::Zeroizing::new("sk-bad".to_string()),
            )
            .await
            .unwrap();
        let bad = sync_custom_provider_report_with_timeout(
            &cfg_bad,
            Some(&store),
            Duration::from_secs(2),
        )
        .await;
        let _ = server_bad.await;
        assert!(
            bad.warning
                .as_deref()
                .is_some_and(|w| w.contains("HTTP 401")),
            "{:?}",
            bad.warning
        );
    }
}
