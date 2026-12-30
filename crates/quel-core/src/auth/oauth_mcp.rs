//! Generalized 1-Click Browser OAuth 2.1 + PKCE client for MCP connectors.
//!
//! Implements the 4-tier 1-click waterfall (zero manual token copy-paste):
//! - **Tier A (MCP OAuth 2.1):** RFC 9728 (`/.well-known/oauth-protected-resource`) ->
//!   RFC 8414 (`/.well-known/oauth-authorization-server`) -> RFC 7591 Dynamic Client Registration
//!   (or CIMD client metadata URL) -> S256 PKCE loopback callback -> OS Keychain + auto-refresh.
//! - **Tier B (Desktop / Existing CLI Reuse):** Detects already-authenticated local CLIs
//!   (`gh auth token`, `gcloud auth print-access-token`) for instant 0-click connect, or opens
//!   the browser OAuth/token flow.
//! - **Tier D (Deep-Link Fallback):** Opens the exact pre-scoped provider token page in browser.

use super::openrouter_pkce::{
    PkceChallenge, is_ssh_session, parse_callback_query, validate_callback_state,
};
use crate::mcp_mux::{McpAuthKind, find_mcp_catalog_entry};
use crate::security::is_valid_egress_host;
use crate::store::CachedMcpTool;
use crate::traits::SecretStore;
use anyhow::{Context, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

pub const QUEL_CIMD_CLIENT_ID: &str = "https://quel.sh/oauth/client-metadata.json";

/// OS-Keychain stored OAuth token bundle for an MCP server (`mcp_oauth_<server_id>`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OAuthTokenBundle {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_at_unix: i64,
    #[serde(default)]
    pub token_endpoint: String,
    #[serde(default)]
    pub client_id: String,
    #[serde(default)]
    pub scopes: String,
}

impl OAuthTokenBundle {
    pub fn is_expiring_soon(&self, now_unix: i64) -> bool {
        self.expires_at_unix > 0 && now_unix + 60 >= self.expires_at_unix
    }
}

/// RFC 9728 Protected Resource Metadata subset.
#[derive(Debug, Clone, Deserialize)]
pub struct OAuthProtectedResourceMeta {
    #[serde(default)]
    pub resource: Option<String>,
    #[serde(default)]
    pub authorization_servers: Vec<String>,
    #[serde(default)]
    pub scopes_supported: Vec<String>,
}

/// RFC 8414 Authorization Server Metadata subset.
#[derive(Debug, Clone, Deserialize)]
pub struct OAuthAuthorizationServerMeta {
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    #[serde(default)]
    pub registration_endpoint: Option<String>,
    #[serde(default)]
    pub scopes_supported: Vec<String>,
}

/// Outcome of a 1-click MCP connect attempt.
#[derive(Debug, Clone)]
pub enum McpOAuthOutcome {
    Connected {
        server_id: String,
        tools_cached: usize,
        via: String,
    },
    HeadlessFallback {
        server_id: String,
        auth_url: String,
        verifier: String,
        state: String,
    },
    OpenedTokenPage {
        server_id: String,
        url: String,
        reason: String,
    },
    Cancelled,
}

pub fn mcp_oauth_keychain_alias(server_id: &str) -> String {
    format!("mcp_oauth_{}", server_id.trim().to_ascii_lowercase())
}

/// Validate that a discovered OAuth endpoint is strictly HTTPS on a public (non-private/SSRF) host.
pub fn validate_oauth_endpoint_url(raw: &str) -> Result<reqwest::Url> {
    let parsed = reqwest::Url::parse(raw.trim())
        .with_context(|| format!("invalid OAuth endpoint URL `{raw}`"))?;
    if parsed.scheme() != "https" {
        anyhow::bail!(
            "OAuth endpoint must use https:// (got `{}`)",
            parsed.scheme()
        );
    }
    let host = parsed
        .host_str()
        .context("OAuth endpoint missing hostname")?;
    if !is_valid_egress_host(host) {
        anyhow::bail!("blocked private or unsafe OAuth endpoint host `{host}`");
    }
    Ok(parsed)
}

/// Derive RFC 9728 `/.well-known/oauth-protected-resource` URL from an MCP endpoint URL.
pub fn protected_resource_metadata_url(resource_url: &str) -> Result<String> {
    let parsed = validate_oauth_endpoint_url(resource_url)?;
    let origin = parsed.origin().ascii_serialization();
    Ok(format!("{origin}/.well-known/oauth-protected-resource"))
}

/// Derive RFC 8414 `/.well-known/oauth-authorization-server` URL from an issuer origin.
pub fn auth_server_metadata_url(issuer_url: &str) -> Result<String> {
    let parsed = validate_oauth_endpoint_url(issuer_url)?;
    let origin = parsed.origin().ascii_serialization();
    Ok(format!("{origin}/.well-known/oauth-authorization-server"))
}

/// Build an RFC 7636 + RFC 8707 authorization URL for an MCP OAuth server.
pub fn build_mcp_authorize_url(
    authorization_endpoint: &str,
    client_id: &str,
    redirect_uri: &str,
    code_challenge: &str,
    state: &str,
    resource: &str,
    scopes: &str,
) -> Result<String> {
    let mut url = validate_oauth_endpoint_url(authorization_endpoint)?;
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("response_type", "code");
        q.append_pair("client_id", client_id);
        q.append_pair("redirect_uri", redirect_uri);
        q.append_pair("code_challenge", code_challenge);
        q.append_pair("code_challenge_method", "S256");
        q.append_pair("state", state);
        if !resource.trim().is_empty() {
            q.append_pair("resource", resource.trim());
        }
        if !scopes.trim().is_empty() {
            q.append_pair("scope", scopes.trim());
        }
    }
    Ok(url.to_string())
}

/// Discover RFC 9728 + RFC 8414 OAuth metadata for a remote MCP endpoint.
pub async fn discover_mcp_oauth_metadata(
    http: &reqwest::Client,
    resource_url: &str,
) -> Result<(OAuthAuthorizationServerMeta, String)> {
    let prm_url = protected_resource_metadata_url(resource_url)?;
    let mut issuer = resource_url.to_string();
    let mut scopes = String::new();

    if let Ok(resp) = http
        .get(&prm_url)
        .timeout(Duration::from_secs(8))
        .send()
        .await
        && resp.status().is_success()
        && let Ok(prm) = resp.json::<OAuthProtectedResourceMeta>().await
    {
        if let Some(first_as) = prm.authorization_servers.first() {
            issuer = first_as.clone();
        }
        if !prm.scopes_supported.is_empty() {
            scopes = prm.scopes_supported.join(" ");
        }
    }

    let as_url = auth_server_metadata_url(&issuer)?;
    let resp = http
        .get(&as_url)
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .with_context(|| format!("failed to fetch OAuth metadata at {as_url}"))?
        .error_for_status()
        .with_context(|| format!("OAuth metadata unavailable at {as_url}"))?;
    let meta: OAuthAuthorizationServerMeta = resp.json().await?;
    validate_oauth_endpoint_url(&meta.authorization_endpoint)?;
    validate_oauth_endpoint_url(&meta.token_endpoint)?;
    if scopes.is_empty() && !meta.scopes_supported.is_empty() {
        scopes = meta.scopes_supported.join(" ");
    }
    Ok((meta, scopes))
}

/// Attempt RFC 7591 Dynamic Client Registration, falling back to Quel's public CIMD client ID.
async fn resolve_oauth_client_id(
    http: &reqwest::Client,
    meta: &OAuthAuthorizationServerMeta,
    redirect_uri: &str,
) -> String {
    let Some(reg_ep) = meta.registration_endpoint.as_deref() else {
        return QUEL_CIMD_CLIENT_ID.to_string();
    };
    if validate_oauth_endpoint_url(reg_ep).is_err() {
        return QUEL_CIMD_CLIENT_ID.to_string();
    }
    let payload = json!({
        "client_name": "Quel Dev Studio",
        "redirect_uris": [redirect_uri],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none"
    });
    if let Ok(resp) = http
        .post(reg_ep)
        .timeout(Duration::from_secs(8))
        .json(&payload)
        .send()
        .await
        && resp.status().is_success()
        && let Ok(val) = resp.json::<Value>().await
        && let Some(cid) = val.get("client_id").and_then(|v| v.as_str())
        && !cid.trim().is_empty()
    {
        return cid.trim().to_string();
    }
    QUEL_CIMD_CLIENT_ID.to_string()
}

/// Tier B zero-click reuse: detect already-signed-in local CLI credentials (`gh`, `gcloud`).
pub async fn detect_existing_cli_token(
    server_id: &str,
) -> Option<(Zeroizing<String>, &'static str)> {
    let id = server_id.trim().to_ascii_lowercase();
    let (bin, args, label): (&str, &[&str], &'static str) = match id.as_str() {
        "github" => ("gh", &["auth", "token"], "gh CLI"),
        "gmail" | "google-drive" | "google-calendar" | "google-docs" | "google-sheets" => {
            ("gcloud", &["auth", "print-access-token"], "gcloud CLI")
        }
        _ => return None,
    };
    let out = tokio::time::timeout(
        Duration::from_secs(3),
        tokio::process::Command::new(bin).args(args).output(),
    )
    .await
    .ok()?
    .ok()?;
    if !out.status.success() {
        return None;
    }
    let token = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if token.len() < 12 || token.contains('\n') {
        return None;
    }
    Some((Zeroizing::new(token), label))
}

/// Fetch `tools/list` once from a remote `streamable_http` MCP server and normalize into
/// `CachedMcpTool` rows for SQLite `mcp_tool_catalog` (enabling 0-spawn progressive disclosure).
pub async fn fetch_remote_mcp_tools(
    http: &reqwest::Client,
    server_id: &str,
    endpoint_url: &str,
    access_token: &str,
) -> Vec<CachedMcpTool> {
    if validate_oauth_endpoint_url(endpoint_url).is_err() {
        return Vec::new();
    }
    let mut req = http
        .post(endpoint_url)
        .timeout(Duration::from_secs(10))
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/list",
            "params": {}
        }));
    if !access_token.trim().is_empty() {
        req = req.bearer_auth(access_token.trim());
    }
    let Ok(resp) = req.send().await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(body) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let Some(arr) = body
        .pointer("/result/tools")
        .or_else(|| body.get("tools"))
        .and_then(|v| v.as_array())
    else {
        return Vec::new();
    };
    let now = Utc::now().timestamp();
    arr.iter()
        .filter_map(|item| {
            let name = item.get("name").and_then(|v| v.as_str())?.trim();
            if name.is_empty() {
                return None;
            }
            let summary = item
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .chars()
                .take(180)
                .collect::<String>();
            let schema = item
                .get("inputSchema")
                .or_else(|| item.get("input_schema"))
                .cloned()
                .unwrap_or_else(|| json!({ "type": "object", "properties": {} }));
            Some(CachedMcpTool {
                server_id: server_id.to_string(),
                tool_name: format!("{server_id}.{name}"),
                summary,
                input_schema_json: serde_json::to_string(&schema).unwrap_or_else(|_| "{}".into()),
                updated_at: now,
            })
        })
        .collect()
}

/// Ensure a stored MCP OAuth token is fresh, automatically using `refresh_token` if expiring soon.
pub async fn ensure_valid_mcp_token(
    server_id: &str,
    store: &dyn SecretStore,
) -> Result<Option<Zeroizing<String>>> {
    let alias = mcp_oauth_keychain_alias(server_id);
    let Some(raw) = store
        .get(&alias)
        .await
        .map_err(|e| anyhow::anyhow!("keychain read failed: {e}"))?
    else {
        return Ok(None);
    };
    let Ok(mut bundle) = serde_json::from_str::<OAuthTokenBundle>(&raw) else {
        return Ok(Some(raw));
    };
    let now = Utc::now().timestamp();
    if !bundle.is_expiring_soon(now) {
        return Ok(Some(Zeroizing::new(bundle.access_token)));
    }
    let Some(refresh_token) = bundle.refresh_token.clone() else {
        return Ok(Some(Zeroizing::new(bundle.access_token)));
    };
    if validate_oauth_endpoint_url(&bundle.token_endpoint).is_err() {
        return Ok(Some(Zeroizing::new(bundle.access_token)));
    }
    let http = crate::http::shared_http_client();
    let resp = http
        .post(&bundle.token_endpoint)
        .timeout(Duration::from_secs(15))
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token.as_str()),
            ("client_id", bundle.client_id.as_str()),
        ])
        .send()
        .await
        .context("OAuth token refresh request failed")?
        .error_for_status()
        .context("OAuth server rejected refresh token")?;
    let val: Value = resp.json().await?;
    let new_access = val
        .get("access_token")
        .and_then(|v| v.as_str())
        .context("refresh response missing access_token")?;
    bundle.access_token = new_access.to_string();
    if let Some(rt) = val.get("refresh_token").and_then(|v| v.as_str()) {
        bundle.refresh_token = Some(rt.to_string());
    }
    if let Some(exp) = val.get("expires_in").and_then(|v| v.as_i64()) {
        bundle.expires_at_unix = now + exp;
    }
    let serialized = Zeroizing::new(serde_json::to_string(&bundle)?);
    store
        .set(&alias, serialized)
        .await
        .map_err(|e| anyhow::anyhow!("keychain update failed: {e}"))?;
    Ok(Some(Zeroizing::new(bundle.access_token)))
}

/// Run the full 4-tier 1-click MCP connect waterfall for `server_id`:
/// 1. Tier B instant CLI reuse (`gh`, `gcloud`) if already logged in.
/// 2. Tier A RFC 9728 + RFC 8414 + RFC 7591 + S256 PKCE browser callback -> OS Keychain.
/// 3. Tier D fallback: open exact pre-scoped token page in browser so user just pastes once.
pub async fn run_mcp_oauth_flow(
    server_id: &str,
    endpoint_override: Option<&str>,
    secret_store: &dyn SecretStore,
    cancel: CancellationToken,
) -> Result<(McpOAuthOutcome, Vec<CachedMcpTool>)> {
    let entry = find_mcp_catalog_entry(server_id);
    let auth_kind = entry
        .map(|e| e.auth_kind())
        .unwrap_or(McpAuthKind::OAuthMcp21);
    let resource_url = endpoint_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| entry.map(|e| e.command_or_url))
        .unwrap_or("");
    let fallback_url = entry
        .map(|e| e.oauth_or_token_url())
        .unwrap_or("https://registry.modelcontextprotocol.io");

    let http = crate::http::shared_http_client();

    // 1. Tier B zero-click local CLI token reuse (`gh`, `gcloud`).
    if let Some((token, cli_label)) = detect_existing_cli_token(server_id).await {
        let bundle = OAuthTokenBundle {
            access_token: (*token).clone(),
            refresh_token: None,
            expires_at_unix: Utc::now().timestamp() + 3600,
            token_endpoint: String::new(),
            client_id: cli_label.to_string(),
            scopes: String::new(),
        };
        let alias = mcp_oauth_keychain_alias(server_id);
        secret_store
            .set(&alias, Zeroizing::new(serde_json::to_string(&bundle)?))
            .await
            .map_err(|e| anyhow::anyhow!("keychain save failed: {e}"))?;
        let tools = if resource_url.starts_with("https://") {
            fetch_remote_mcp_tools(http, server_id, resource_url, &token).await
        } else {
            Vec::new()
        };
        return Ok((
            McpOAuthOutcome::Connected {
                server_id: server_id.to_string(),
                tools_cached: tools.len(),
                via: format!("existing {cli_label}"),
            },
            tools,
        ));
    }

    // 2. If connector is strictly API-key-only or non-HTTP, jump cleanly to Tier D browser deep-link.
    if !auth_kind.supports_browser_flow() || !resource_url.starts_with("https://") {
        let _ = webbrowser::open(fallback_url);
        return Ok((
            McpOAuthOutcome::OpenedTokenPage {
                server_id: server_id.to_string(),
                url: fallback_url.to_string(),
                reason: "Opened provider token page in browser — paste key and press Enter".into(),
            },
            Vec::new(),
        ));
    }

    // 3. Tier A: RFC 9728 + RFC 8414 discovery. If server hasn't published OAuth metadata yet,
    // gracefully open its exact token creation page instead of leaving the user stuck.
    let Ok((meta, scopes)) = discover_mcp_oauth_metadata(http, resource_url).await else {
        let _ = webbrowser::open(fallback_url);
        return Ok((
            McpOAuthOutcome::OpenedTokenPage {
                server_id: server_id.to_string(),
                url: fallback_url.to_string(),
                reason: "OAuth discovery unavailable on endpoint — opened token page in browser"
                    .into(),
            },
            Vec::new(),
        ));
    };

    let pkce = PkceChallenge::generate();
    if is_ssh_session() {
        let redirect_uri = "http://127.0.0.1:49182/callback";
        let client_id = resolve_oauth_client_id(http, &meta, redirect_uri).await;
        let auth_url = build_mcp_authorize_url(
            &meta.authorization_endpoint,
            &client_id,
            redirect_uri,
            &pkce.challenge,
            &pkce.state,
            resource_url,
            &scopes,
        )?;
        return Ok((
            McpOAuthOutcome::HeadlessFallback {
                server_id: server_id.to_string(),
                auth_url,
                verifier: (*pkce.verifier).clone(),
                state: pkce.state,
            },
            Vec::new(),
        ));
    }

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .context("failed to bind local MCP OAuth loopback listener")?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");
    let client_id = resolve_oauth_client_id(http, &meta, &redirect_uri).await;
    let auth_url = build_mcp_authorize_url(
        &meta.authorization_endpoint,
        &client_id,
        &redirect_uri,
        &pkce.challenge,
        &pkce.state,
        resource_url,
        &scopes,
    )?;

    let _ = webbrowser::open(&auth_url);

    let deadline = tokio::time::Instant::now() + Duration::from_secs(180);
    let (code, mut stream) = loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            anyhow::bail!("MCP OAuth callback timed out after 180s");
        }
        let accept_res = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Ok((McpOAuthOutcome::Cancelled, Vec::new())),
            res = tokio::time::timeout(remaining, listener.accept()) => res,
        };
        let (mut stream, _) = accept_res
            .context("MCP OAuth callback timed out after 180s")?
            .context("failed to accept MCP OAuth callback")?;
        let mut buf = [0u8; 4096];
        let n = stream.read(&mut buf).await?;
        let req_str = String::from_utf8_lossy(&buf[..n]);
        let first_line = req_str.lines().next().unwrap_or("");
        let req_path = first_line
            .split_whitespace()
            .nth(1)
            .unwrap_or("")
            .split('?')
            .next()
            .unwrap_or("");
        if req_path != "/callback" && req_path != "/" {
            let resp = "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\nNot Found";
            let _ = stream.write_all(resp.as_bytes()).await;
            let _ = stream.shutdown().await;
            continue;
        }
        let Some((code, returned_state)) = parse_callback_query(first_line) else {
            let resp = "HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\nMissing OAuth code.";
            let _ = stream.write_all(resp.as_bytes()).await;
            anyhow::bail!("MCP OAuth callback missing `code` parameter");
        };
        if validate_callback_state(returned_state.as_deref(), &pkce.state).is_err() {
            let resp = "HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\nCSRF state mismatch.";
            let _ = stream.write_all(resp.as_bytes()).await;
            anyhow::bail!("MCP OAuth CSRF state mismatch");
        }
        break (code, stream);
    };

    let html = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n<!doctype html><html><body style=\"background:#141518;color:#E6E8EC;font-family:monospace;padding:3rem;\"><h2 style=\"color:#FFBD4E;\">Quel MCP Connected</h2><p>OAuth token for <b>{}</b> saved to your local OS Keychain. You can close this tab.</p></body></html>",
        server_id
    );
    let _ = stream.write_all(html.as_bytes()).await;
    let _ = stream.shutdown().await;

    let token_resp = http
        .post(&meta.token_endpoint)
        .timeout(Duration::from_secs(20))
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", redirect_uri.as_str()),
            ("client_id", client_id.as_str()),
            ("code_verifier", pkce.verifier.as_str()),
            ("resource", resource_url),
        ])
        .send()
        .await
        .context("MCP OAuth token exchange failed")?
        .error_for_status()
        .context("MCP OAuth server rejected code exchange")?;

    let val: Value = token_resp.json().await?;
    let access_token = val
        .get("access_token")
        .and_then(|v| v.as_str())
        .context("OAuth token response missing access_token")?
        .to_string();
    let refresh_token = val
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let expires_in = val
        .get("expires_in")
        .and_then(|v| v.as_i64())
        .unwrap_or(3600);
    let bundle = OAuthTokenBundle {
        access_token: access_token.clone(),
        refresh_token,
        expires_at_unix: Utc::now().timestamp() + expires_in,
        token_endpoint: meta.token_endpoint,
        client_id,
        scopes,
    };
    let alias = mcp_oauth_keychain_alias(server_id);
    secret_store
        .set(&alias, Zeroizing::new(serde_json::to_string(&bundle)?))
        .await
        .map_err(|e| anyhow::anyhow!("keychain save failed: {e}"))?;

    let tools = fetch_remote_mcp_tools(http, server_id, resource_url, &access_token).await;
    Ok((
        McpOAuthOutcome::Connected {
            server_id: server_id.to_string(),
            tools_cached: tools.len(),
            via: "OAuth 2.1 PKCE".into(),
        },
        tools,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oauth_discovery_urls_and_ssrf_guards_work() {
        assert_eq!(
            protected_resource_metadata_url("https://mcp.linear.app/sse").unwrap(),
            "https://mcp.linear.app/.well-known/oauth-protected-resource"
        );
        assert_eq!(
            auth_server_metadata_url("https://auth.linear.app/oauth").unwrap(),
            "https://auth.linear.app/.well-known/oauth-authorization-server"
        );
        assert!(validate_oauth_endpoint_url("http://mcp.linear.app/oauth").is_err());
        assert!(validate_oauth_endpoint_url("https://127.0.0.1/oauth").is_err());
        assert!(validate_oauth_endpoint_url("https://169.254.169.254/latest").is_err());
    }

    #[test]
    fn authorize_url_includes_pkce_state_and_rfc8707_resource() {
        let url = build_mcp_authorize_url(
            "https://auth.example.com/authorize",
            QUEL_CIMD_CLIENT_ID,
            "http://127.0.0.1:49182/callback",
            "CHAL123",
            "ST456",
            "https://mcp.example.com/mcp",
            "read:issues",
        )
        .unwrap();
        assert!(url.contains("code_challenge=CHAL123"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("state=ST456"));
        assert!(url.contains("resource=https%3A%2F%2Fmcp.example.com%2Fmcp"));
        assert!(url.contains("scope=read%3Aissues"));
    }

    #[test]
    fn token_bundle_expiry_detection() {
        let b = OAuthTokenBundle {
            access_token: "tok".into(),
            refresh_token: Some("ref".into()),
            expires_at_unix: 1000,
            token_endpoint: "https://auth.example.com/token".into(),
            client_id: "cid".into(),
            scopes: String::new(),
        };
        assert!(!b.is_expiring_soon(900));
        assert!(b.is_expiring_soon(950));
    }
}
