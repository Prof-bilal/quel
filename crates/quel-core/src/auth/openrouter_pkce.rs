use crate::traits::SecretStore;
use anyhow::{Context, Result};
use base64::Engine as _;
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

pub const OPENROUTER_KEYCHAIN_ALIAS: &str = "openrouter_api_key";
const OPENROUTER_AUTH_BASE: &str = "https://openrouter.ai/auth";
const OPENROUTER_KEYS_EXCHANGE: &str = "https://openrouter.ai/api/v1/auth/keys";

/// Generated RFC 7636 S256 PKCE verifier, challenge, and CSRF state.
#[derive(Clone)]
pub struct PkceChallenge {
    pub verifier: Zeroizing<String>,
    pub challenge: String,
    pub state: String,
}

impl PkceChallenge {
    pub fn generate() -> Self {
        let mut verifier_bytes = [0u8; 32];
        let mut state_bytes = [0u8; 16];
        rand::rngs::OsRng.fill_bytes(&mut verifier_bytes);
        rand::rngs::OsRng.fill_bytes(&mut state_bytes);

        let verifier =
            Zeroizing::new(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(verifier_bytes));
        let challenge = compute_s256_challenge(&verifier);
        let state = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(state_bytes);
        Self {
            verifier,
            challenge,
            state,
        }
    }
}

/// Compute `BASE64URL-ENCODE(SHA256(ASCII(code_verifier)))` per RFC 7636.
pub fn compute_s256_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
}

/// Build the exact OpenRouter 1-click OAuth PKCE authorization URL.
pub fn build_openrouter_auth_url(port: u16, code_challenge: &str, state: &str) -> String {
    format!(
        "{OPENROUTER_AUTH_BASE}?callback_url=http://localhost:{port}/callback&code_challenge={code_challenge}&code_challenge_method=S256&key_label=Quel%20Dev%20Studio&state={state}"
    )
}

/// Detect SSH / headless terminal sessions where a local loopback browser redirect cannot reach the host.
pub fn is_ssh_session() -> bool {
    std::env::var_os("SSH_CONNECTION").is_some()
}

/// Outcome of initiating the OpenRouter PKCE OAuth flow.
#[derive(Debug, Clone)]
pub enum OpenRouterAuthOutcome {
    /// Key was exchanged and stored directly in the OS keychain.
    Connected { key_prefix: String },
    /// Running over SSH: user opens `auth_url` locally and pastes the returned code into the TUI prompt.
    HeadlessFallback {
        auth_url: String,
        verifier: String,
        state: String,
    },
    /// User pressed Esc to cancel while waiting for browser callback.
    Cancelled,
}

/// Percent-decode a URL query parameter value (handles `%XX` and `+` as space).
pub fn percent_decode_query(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Parse `code` and optional `state` query parameters from an HTTP request line
/// such as `GET /callback?code=abc123&state=xyz HTTP/1.1` (URL-decoding values).
pub fn parse_callback_query(request_line: &str) -> Option<(String, Option<String>)> {
    let target = request_line.split_whitespace().nth(1)?;
    let (path, query) = target.split_once('?')?;
    if path != "/callback" && !path.is_empty() && path != "/" {
        return None;
    }
    let mut code = None;
    let mut state = None;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            let decoded = percent_decode_query(v);
            match k {
                "code" if !decoded.is_empty() => code = Some(decoded),
                "state" if !decoded.is_empty() => state = Some(decoded),
                _ => {}
            }
        }
    }
    code.map(|c| (c, state))
}

/// Validate that the callback returned the exact expected CSRF `state` token.
pub fn validate_callback_state(returned_state: Option<&str>, expected_state: &str) -> Result<()> {
    if returned_state != Some(expected_state) {
        anyhow::bail!("OpenRouter OAuth CSRF state mismatch or missing state");
    }
    Ok(())
}

/// Exchange an OpenRouter OAuth authorization `code` + PKCE `code_verifier` for an `sk-or-...` API key.
pub async fn exchange_openrouter_code(
    http: &reqwest::Client,
    code: &str,
    code_verifier: &str,
) -> Result<Zeroizing<String>> {
    let resp = http
        .post(OPENROUTER_KEYS_EXCHANGE)
        .json(&serde_json::json!({
            "code": code,
            "code_verifier": code_verifier,
            "code_challenge_method": "S256",
        }))
        .send()
        .await
        .context("failed to contact OpenRouter key exchange endpoint")?
        .error_for_status()
        .context("OpenRouter rejected OAuth code exchange")?;

    let body: serde_json::Value = resp.json().await?;
    let key = body
        .get("key")
        .and_then(|v| v.as_str())
        .context("missing `key` field in OpenRouter OAuth response")?;
    Ok(Zeroizing::new(key.to_string()))
}

/// Complete headless SSH OpenRouter PKCE flow once the user pastes the callback `code`.
pub async fn complete_headless_openrouter_exchange(
    code: &str,
    code_verifier: &str,
    store: &dyn SecretStore,
) -> Result<String> {
    let http = crate::http::shared_http_client();
    let key = exchange_openrouter_code(http, code.trim(), code_verifier).await?;
    let prefix: String = key.chars().take(10).collect();
    store
        .set(OPENROUTER_KEYCHAIN_ALIAS, key)
        .await
        .map_err(|e| anyhow::anyhow!("keychain save failed: {e}"))?;
    Ok(prefix)
}

/// Run the full 1-click OpenRouter OAuth PKCE flow:
/// - Automatically falls back to headless code paste if `$SSH_CONNECTION` is set.
/// - Otherwise binds `127.0.0.1:0`, opens the browser, catches `/callback`, exchanges the code,
///   and stores `sk-or-...` strictly in the OS keychain (`SecretStore`).
pub async fn run_openrouter_pkce_flow(
    store: &dyn SecretStore,
    cancel: CancellationToken,
) -> Result<OpenRouterAuthOutcome> {
    let pkce = PkceChallenge::generate();

    if is_ssh_session() {
        let auth_url = build_openrouter_auth_url(3000, &pkce.challenge, &pkce.state);
        return Ok(OpenRouterAuthOutcome::HeadlessFallback {
            auth_url,
            verifier: (*pkce.verifier).clone(),
            state: pkce.state,
        });
    }

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .context("failed to bind local OAuth callback listener on 127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let auth_url = build_openrouter_auth_url(port, &pkce.challenge, &pkce.state);

    let _ = webbrowser::open(&auth_url);

    let deadline = tokio::time::Instant::now() + Duration::from_secs(180);
    let (code, mut stream) = loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            anyhow::bail!("OpenRouter OAuth callback timed out after 180s");
        }
        let accept_res = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Ok(OpenRouterAuthOutcome::Cancelled),
            res = tokio::time::timeout(remaining, listener.accept()) => res,
        };

        let (mut stream, _) = accept_res
            .context("OpenRouter OAuth callback timed out after 180s")?
            .context("failed to accept local OAuth callback")?;

        let mut buf = [0u8; 4096];
        let n = stream.read(&mut buf).await?;
        let req_str = String::from_utf8_lossy(&buf[..n]);
        let first_line = req_str.lines().next().unwrap_or("");
        let req_target = first_line.split_whitespace().nth(1).unwrap_or("");
        let req_path = req_target.split('?').next().unwrap_or("");

        // Ignore browser auxiliary requests such as `/favicon.ico` and keep waiting for `/callback`.
        if req_path != "/callback" && req_path != "/" {
            let resp = "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\nNot Found";
            let _ = stream.write_all(resp.as_bytes()).await;
            let _ = stream.shutdown().await;
            continue;
        }

        let Some((code, returned_state)) = parse_callback_query(first_line) else {
            let resp = "HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\nMissing OAuth code parameter.";
            let _ = stream.write_all(resp.as_bytes()).await;
            anyhow::bail!("OpenRouter callback missing `code` query parameter");
        };

        if validate_callback_state(returned_state.as_deref(), &pkce.state).is_err() {
            let resp = "HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\nOAuth state mismatch.";
            let _ = stream.write_all(resp.as_bytes()).await;
            anyhow::bail!("OpenRouter OAuth CSRF state mismatch or missing state");
        }

        break (code, stream);
    };

    let html = "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n<!doctype html><html><body style=\"background:#141518;color:#E6E8EC;font-family:monospace;padding:3rem;\"><h2 style=\"color:#FFBD4E;\">Quel Dev Studio Connected</h2><p>OpenRouter API key received and saved to your OS keychain. You can close this tab and return to Quel.</p></body></html>";
    let _ = stream.write_all(html.as_bytes()).await;
    let _ = stream.shutdown().await;

    let http = crate::http::shared_http_client();
    let key = exchange_openrouter_code(http, &code, &pkce.verifier).await?;
    let key_prefix: String = key.chars().take(10).collect();

    store
        .set(OPENROUTER_KEYCHAIN_ALIAS, key)
        .await
        .map_err(|e| anyhow::anyhow!("failed storing OpenRouter key in OS keychain: {e}"))?;

    Ok(OpenRouterAuthOutcome::Connected { key_prefix })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_and_openrouter_url_match_spec() {
        let pkce = PkceChallenge::generate();
        assert_eq!(compute_s256_challenge(&pkce.verifier), pkce.challenge);
        assert!(!pkce.challenge.contains('='));
        assert!(!pkce.challenge.contains('+'));
        assert!(!pkce.challenge.contains('/'));

        let url = build_openrouter_auth_url(41234, &pkce.challenge, &pkce.state);
        assert!(url.starts_with(
            "https://openrouter.ai/auth?callback_url=http://localhost:41234/callback"
        ));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("key_label=Quel%20Dev%20Studio"));
        assert!(url.contains(&format!("state={}", pkce.state)));
    }

    #[test]
    fn parses_callback_code_and_state() {
        let line = "GET /callback?code=or%20code%2F999&state=abc_state HTTP/1.1";
        let (code, state) = parse_callback_query(line).expect("should parse callback");
        assert_eq!(code, "or code/999");
        assert_eq!(state.as_deref(), Some("abc_state"));

        // Non-callback paths like /favicon.ico return None
        assert!(parse_callback_query("GET /favicon.ico HTTP/1.1").is_none());

        // Strict CSRF state validation rejects missing or mismatched state
        assert!(validate_callback_state(Some("abc_state"), "abc_state").is_ok());
        assert!(validate_callback_state(None, "abc_state").is_err());
        assert!(validate_callback_state(Some("wrong"), "abc_state").is_err());
    }
}
