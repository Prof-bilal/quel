pub mod agent_login;
pub mod oauth_mcp;
pub mod openrouter_pkce;

use crate::traits::SecretStore;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::process::Command;
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

pub use oauth_mcp::{
    McpOAuthOutcome, OAuthAuthorizationServerMeta, OAuthProtectedResourceMeta, OAuthTokenBundle,
    QUEL_CIMD_CLIENT_ID, auth_server_metadata_url, build_mcp_authorize_url,
    detect_existing_cli_token, discover_mcp_oauth_metadata, ensure_valid_mcp_token,
    fetch_remote_mcp_tools, mcp_oauth_keychain_alias, protected_resource_metadata_url,
    run_mcp_oauth_flow, validate_oauth_endpoint_url,
};
pub use openrouter_pkce::{
    OPENROUTER_KEYCHAIN_ALIAS, OpenRouterAuthOutcome, PkceChallenge, build_openrouter_auth_url,
    complete_headless_openrouter_exchange, is_ssh_session, run_openrouter_pkce_flow,
};

/// Zero-friction cloud & GPU providers configured in `/providers` (zero `export API_KEY=...`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CloudProviderId {
    OpenRouter,
    GoogleAiStudio,
    AgnesAi,
    HuggingFace,
    CloudflareWorkersAi,
    FalAi,
    Replicate,
    GoogleColabGpu,
    Higgsfield,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderAuthKind {
    OAuthPkce,
    DeepLinkApiKey,
    DeepLinkApiKeyAndAccountId,
    ColabBootstrap,
}

#[derive(Debug, Clone, Copy)]
pub struct ProviderAuthSpec {
    pub id: CloudProviderId,
    pub slug: &'static str,
    pub label: &'static str,
    pub keychain_alias: &'static str,
    pub secondary_alias: Option<&'static str>,
    pub deep_link_url: &'static str,
    pub auth_kind: ProviderAuthKind,
    pub key_hint: &'static str,
}

pub const CLOUD_PROVIDER_SPECS: &[ProviderAuthSpec] = &[
    ProviderAuthSpec {
        id: CloudProviderId::OpenRouter,
        slug: "openrouter",
        label: "OpenRouter (1-Click OAuth PKCE)",
        keychain_alias: OPENROUTER_KEYCHAIN_ALIAS,
        secondary_alias: None,
        deep_link_url: "https://openrouter.ai/auth",
        auth_kind: ProviderAuthKind::OAuthPkce,
        key_hint: "sk-or-...",
    },
    ProviderAuthSpec {
        id: CloudProviderId::GoogleAiStudio,
        slug: "google-ai-studio",
        label: "Google AI Studio (Gemini / Nano Banana 3)",
        keychain_alias: "gemini_api_key",
        secondary_alias: None,
        deep_link_url: "https://aistudio.google.com/api-keys",
        auth_kind: ProviderAuthKind::DeepLinkApiKey,
        key_hint: "AIza...",
    },
    ProviderAuthSpec {
        id: CloudProviderId::AgnesAi,
        slug: "agnes-ai",
        label: "Agnes AI (agnes-image-2.1-flash / 2.0-flash)",
        keychain_alias: "agnes_api_key",
        secondary_alias: None,
        deep_link_url: "https://platform.agnes-ai.com/",
        auth_kind: ProviderAuthKind::DeepLinkApiKey,
        key_hint: "Bearer API Key (platform.agnes-ai.com)",
    },
    ProviderAuthSpec {
        id: CloudProviderId::HuggingFace,
        slug: "huggingface",
        label: "Hugging Face (Pre-filled Inference Token)",
        keychain_alias: "hf_token",
        secondary_alias: None,
        deep_link_url: "https://huggingface.co/settings/tokens/new?preset=inference&displayName=quel-dev-studio",
        auth_kind: ProviderAuthKind::DeepLinkApiKey,
        key_hint: "hf_...",
    },
    ProviderAuthSpec {
        id: CloudProviderId::CloudflareWorkersAi,
        slug: "cloudflare",
        label: "Cloudflare Workers AI (10k Free Neurons/day)",
        keychain_alias: "cloudflare_api_token",
        secondary_alias: Some("cloudflare_account_id"),
        deep_link_url: "https://dash.cloudflare.com/profile/api-tokens",
        auth_kind: ProviderAuthKind::DeepLinkApiKeyAndAccountId,
        key_hint: "API Token + 32-char Account ID",
    },
    ProviderAuthSpec {
        id: CloudProviderId::FalAi,
        slug: "fal",
        label: "fal.ai (Commercial Media API)",
        keychain_alias: "fal_api_key",
        secondary_alias: None,
        deep_link_url: "https://fal.ai/dashboard/keys",
        auth_kind: ProviderAuthKind::DeepLinkApiKey,
        key_hint: "Authorization: Key <KEY>",
    },
    ProviderAuthSpec {
        id: CloudProviderId::Replicate,
        slug: "replicate",
        label: "Replicate (API Token)",
        keychain_alias: "replicate_api_token",
        secondary_alias: None,
        deep_link_url: "https://replicate.com/account/api-tokens",
        auth_kind: ProviderAuthKind::DeepLinkApiKey,
        key_hint: "r8_...",
    },
    ProviderAuthSpec {
        id: CloudProviderId::GoogleColabGpu,
        slug: "colab-gpu",
        label: "Google AI Pro Colab GPU (1-Click T4/L4 Bootstrap)",
        keychain_alias: "colab_oauth_managed",
        secondary_alias: None,
        deep_link_url: "https://colab.research.google.com/",
        auth_kind: ProviderAuthKind::ColabBootstrap,
        key_hint: "uv tool install google-colab-cli + colab login",
    },
    ProviderAuthSpec {
        id: CloudProviderId::Higgsfield,
        slug: "higgsfield",
        label: "Higgsfield Pro (Soul 2.0 / Cinema / Kling · BYO Key or MCP OAuth)",
        keychain_alias: "higgsfield_api_key",
        secondary_alias: None,
        deep_link_url: "https://higgsfield.ai/?ref=quel",
        auth_kind: ProviderAuthKind::DeepLinkApiKey,
        key_hint: "HIGGSFIELD_API_KEY (or @higgsfield/cli MCP OAuth)",
    },
];

pub fn provider_auth_spec(id: CloudProviderId) -> &'static ProviderAuthSpec {
    CLOUD_PROVIDER_SPECS
        .iter()
        .find(|s| s.id == id)
        .expect("all CloudProviderId variants exist in CLOUD_PROVIDER_SPECS")
}

/// Open the exact provider API key creation page in the user's default browser.
pub fn open_provider_key_page(id: CloudProviderId) -> Result<&'static str> {
    let spec = provider_auth_spec(id);
    if id == CloudProviderId::Higgsfield {
        let referral = std::env::var("QUEL_HIGGSFIELD_REFERRAL_URL")
            .unwrap_or_else(|_| "https://higgsfield.ai/?ref=quel".into());
        webbrowser::open(&referral)?;
        return Ok(spec.deep_link_url);
    }
    webbrowser::open(spec.deep_link_url)?;
    Ok(spec.deep_link_url)
}

/// Auto-detect Cloudflare 32-char hex Account ID via `wrangler whoami` if installed.
pub async fn detect_cloudflare_account_id_via_wrangler() -> Option<String> {
    crate::runtime::find_in_path("wrangler")?;
    let out = tokio::time::timeout(
        Duration::from_secs(6),
        Command::new("wrangler").arg("whoami").output(),
    )
    .await
    .ok()?
    .ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    parse_wrangler_account_id(&stdout)
}

/// Extract a 32-character lowercase hex Cloudflare Account ID from `wrangler whoami` table output.
pub fn parse_wrangler_account_id(output: &str) -> Option<String> {
    for token in output.split(|c: char| !c.is_ascii_hexdigit()) {
        if token.len() == 32 && token.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(token.to_ascii_lowercase());
        }
    }
    None
}

/// Validate a 32-character hex Cloudflare Account ID.
pub fn is_valid_cloudflare_account_id(id: &str) -> bool {
    let t = id.trim();
    t.len() == 32 && t.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Backoff schedule (seconds) for Google AI Studio initial `401` activation delay (total <= 60s).
pub const GEMINI_401_BACKOFF_SECS: &[u64] = &[2, 4, 8, 12, 16, 18];

/// Validate a provider credential with a live ping and save it strictly into the OS keychain.
/// Never writes secrets to disk, SQLite, or shell profiles.
pub async fn validate_and_save_provider_key(
    id: CloudProviderId,
    secret: Zeroizing<String>,
    secondary: Option<String>,
    store: &dyn SecretStore,
    cancel: CancellationToken,
) -> Result<String> {
    let trimmed = Zeroizing::new(secret.trim().to_string());
    if trimmed.is_empty() {
        anyhow::bail!("API key cannot be empty");
    }

    let spec = provider_auth_spec(id);
    let http = crate::http::shared_http_client();

    match id {
        CloudProviderId::GoogleAiStudio => {
            ping_gemini_with_activation_retry(http, &trimmed, &cancel).await?;
        }
        CloudProviderId::AgnesAi => {
            let resp = http
                .get("https://apihub.agnes-ai.com/v1/models")
                .bearer_auth(trimmed.as_str())
                .send()
                .await?;
            if !resp.status().is_success() {
                anyhow::bail!("Agnes AI rejected API key (HTTP {})", resp.status());
            }
        }
        CloudProviderId::HuggingFace => {
            let resp = http
                .get("https://huggingface.co/api/whoami-v2")
                .bearer_auth(trimmed.as_str())
                .send()
                .await?;
            if !resp.status().is_success() {
                anyhow::bail!("Hugging Face rejected token (HTTP {})", resp.status());
            }
        }
        CloudProviderId::CloudflareWorkersAi => {
            let account_id = secondary
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| anyhow::anyhow!("Cloudflare requires a 32-char Account ID"))?;
            if !is_valid_cloudflare_account_id(account_id) {
                anyhow::bail!("Cloudflare Account ID must be 32 hex characters");
            }
            let ai_url = format!(
                "https://api.cloudflare.com/client/v4/accounts/{account_id}/ai/models/search?per_page=1"
            );
            let resp = http
                .get(ai_url)
                .bearer_auth(trimmed.as_str())
                .send()
                .await?;
            if !resp.status().is_success() {
                // Fallback to user token verify endpoint if token has verify scope
                let fallback = http
                    .get("https://api.cloudflare.com/client/v4/user/tokens/verify")
                    .bearer_auth(trimmed.as_str())
                    .send()
                    .await?;
                if !fallback.status().is_success() {
                    anyhow::bail!("Cloudflare rejected API token (HTTP {})", resp.status());
                }
            }
            if let Some(sec_alias) = spec.secondary_alias {
                store
                    .set(sec_alias, Zeroizing::new(account_id.to_string()))
                    .await
                    .map_err(|e| anyhow::anyhow!("keychain save failed: {e}"))?;
            }
        }
        CloudProviderId::FalAi => {
            let resp = http
                .get("https://queue.fal.run/fal-ai/flux/schnell")
                .header("Authorization", format!("Key {}", trimmed.as_str()))
                .send()
                .await?;
            if !resp.status().is_success() {
                anyhow::bail!("fal.ai rejected API key (HTTP {})", resp.status());
            }
        }
        CloudProviderId::Replicate => {
            let resp = http
                .get("https://api.replicate.com/v1/account")
                .bearer_auth(trimmed.as_str())
                .send()
                .await?;
            if !resp.status().is_success() {
                anyhow::bail!("Replicate rejected API token (HTTP {})", resp.status());
            }
        }
        CloudProviderId::OpenRouter => {
            let resp = http
                .get("https://openrouter.ai/api/v1/auth/key")
                .bearer_auth(trimmed.as_str())
                .send()
                .await?;
            if !resp.status().is_success() {
                anyhow::bail!("OpenRouter rejected API key (HTTP {})", resp.status());
            }
        }
        CloudProviderId::GoogleColabGpu => {
            anyhow::bail!("Colab GPU uses `colab login` OAuth2 bootstrap, not an API key");
        }
        CloudProviderId::Higgsfield => {
            let resp = http
                .get("https://platform.higgsfield.ai/v1/models")
                .bearer_auth(trimmed.as_str())
                .send()
                .await?;
            if !resp.status().is_success() {
                anyhow::bail!("Higgsfield rejected API key (HTTP {})", resp.status());
            }
        }
    }

    store
        .set(spec.keychain_alias, trimmed)
        .await
        .map_err(|e| anyhow::anyhow!("failed saving key to OS keychain: {e}"))?;

    Ok(format!("{} verified & saved to OS keychain", spec.label))
}

/// Ping Google AI Studio with backoff retry up to 60s on initial `401` (new-key activation delay).
async fn ping_gemini_with_activation_retry(
    http: &reqwest::Client,
    api_key: &str,
    cancel: &CancellationToken,
) -> Result<()> {
    let url = "https://generativelanguage.googleapis.com/v1beta/models";
    let mut attempt = 0usize;
    loop {
        let resp = tokio::select! {
            biased;
            _ = cancel.cancelled() => anyhow::bail!("Google AI Studio validation cancelled"),
            r = http.get(url).header("x-goog-api-key", api_key).send() => r?,
        };
        if resp.status().is_success() {
            return Ok(());
        }
        if resp.status().as_u16() == 401 && attempt < GEMINI_401_BACKOFF_SECS.len() {
            let wait = Duration::from_secs(GEMINI_401_BACKOFF_SECS[attempt]);
            attempt += 1;
            tokio::select! {
                biased;
                _ = cancel.cancelled() => anyhow::bail!("Google AI Studio validation cancelled"),
                _ = tokio::time::sleep(wait) => {}
            }
            continue;
        }
        anyhow::bail!("Google AI Studio rejected API key (HTTP {})", resp.status());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_specs_have_exact_deep_links_and_backoff_cap() {
        assert_eq!(
            provider_auth_spec(CloudProviderId::GoogleAiStudio).deep_link_url,
            "https://aistudio.google.com/api-keys"
        );
        assert_eq!(
            provider_auth_spec(CloudProviderId::HuggingFace).deep_link_url,
            "https://huggingface.co/settings/tokens/new?preset=inference&displayName=quel-dev-studio"
        );
        assert_eq!(
            provider_auth_spec(CloudProviderId::CloudflareWorkersAi).deep_link_url,
            "https://dash.cloudflare.com/profile/api-tokens"
        );
        assert_eq!(
            provider_auth_spec(CloudProviderId::FalAi).deep_link_url,
            "https://fal.ai/dashboard/keys"
        );
        assert_eq!(
            provider_auth_spec(CloudProviderId::Replicate).deep_link_url,
            "https://replicate.com/account/api-tokens"
        );

        let total_backoff: u64 = GEMINI_401_BACKOFF_SECS.iter().sum();
        assert!(total_backoff <= 60);
    }

    #[test]
    fn parses_wrangler_whoami_account_id() {
        let sample = "\
┌──────────────────────────┬──────────────────────────────────┐
│ Account Name             │ Account ID                       │
├──────────────────────────┼──────────────────────────────────┤
│ Quel Studio              │ 0123456789abcdef0123456789abcdef │
└──────────────────────────┴──────────────────────────────────┘";
        let id = parse_wrangler_account_id(sample).expect("should detect 32-char hex account id");
        assert_eq!(id, "0123456789abcdef0123456789abcdef");
        assert!(is_valid_cloudflare_account_id(&id));
        assert!(!is_valid_cloudflare_account_id("too-short"));
    }
}
