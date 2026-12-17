use crate::studio::drivers::assert_commercial_safe_model;
use crate::traits::SecretStore;
use anyhow::{Context, Result};
use base64::Engine as _;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// Free Edge Tier daily allowance on Cloudflare Workers AI.
pub const CLOUDFLARE_FREE_NEURONS_PER_DAY: u32 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudflareModel {
    Flux1Schnell,
    Flux2Klein4B,
}

impl CloudflareModel {
    pub fn model_id(self) -> &'static str {
        match self {
            Self::Flux1Schnell => "@cf/black-forest-labs/flux-1-schnell",
            Self::Flux2Klein4B => "@cf/black-forest-labs/flux-2-klein-4b",
        }
    }

    pub fn supports_multi_ref(self) -> bool {
        matches!(self, Self::Flux2Klein4B)
    }
}

/// Free Edge Tier (0 GPU) driver for Cloudflare Workers AI (`10,000` free Neurons/day).
pub struct CloudflareWorkersAiDriver {
    http: reqwest::Client,
}

impl Default for CloudflareWorkersAiDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl CloudflareWorkersAiDriver {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(90))
            .build()
            .expect("reqwest client");
        Self { http }
    }

    pub fn endpoint_url(account_id: &str, model: CloudflareModel) -> String {
        format!(
            "https://api.cloudflare.com/client/v4/accounts/{}/ai/run/{}",
            account_id.trim(),
            model.model_id()
        )
    }

    /// Build the Workers AI request JSON payload (supports multi-ref base64 images on `flux-2-klein-4b`).
    pub fn build_payload(
        model: CloudflareModel,
        prompt: &str,
        reference_images_b64: &[String],
    ) -> Result<serde_json::Value> {
        assert_commercial_safe_model(model.model_id())?;
        if model.supports_multi_ref() && !reference_images_b64.is_empty() {
            Ok(serde_json::json!({
                "prompt": prompt,
                "reference_images": reference_images_b64,
                "num_steps": 4,
            }))
        } else {
            Ok(serde_json::json!({
                "prompt": prompt,
                "num_steps": 4,
            }))
        }
    }

    /// Generate an image using Cloudflare Workers AI credentials stored strictly in the OS keychain.
    pub async fn generate_image(
        &self,
        model: CloudflareModel,
        prompt: &str,
        reference_paths: &[PathBuf],
        output_path: &Path,
        store: &dyn SecretStore,
        cancel: CancellationToken,
    ) -> Result<PathBuf> {
        assert_commercial_safe_model(model.model_id())?;

        let token = store
            .get("cloudflare_api_token")
            .await
            .map_err(|e| anyhow::anyhow!("keychain error: {e}"))?
            .context("Cloudflare API token not found in OS keychain — configure in /providers")?;
        let account_id = store
            .get("cloudflare_account_id")
            .await
            .map_err(|e| anyhow::anyhow!("keychain error: {e}"))?
            .context("Cloudflare Account ID not found in OS keychain — configure in /providers")?;

        let mut refs_b64 = Vec::new();
        if model.supports_multi_ref() {
            for p in reference_paths {
                if let Ok(bytes) = std::fs::read(p) {
                    refs_b64.push(base64::engine::general_purpose::STANDARD.encode(bytes));
                }
            }
        }

        let url = Self::endpoint_url(&account_id, model);
        let payload = Self::build_payload(model, prompt, &refs_b64)?;

        let send_fut = self
            .http
            .post(&url)
            .bearer_auth(token.as_str())
            .json(&payload)
            .send();

        let resp = tokio::select! {
            biased;
            _ = cancel.cancelled() => anyhow::bail!("Cloudflare Workers AI generation cancelled"),
            res = send_fut => res?.error_for_status()?,
        };

        let body: serde_json::Value = tokio::select! {
            biased;
            _ = cancel.cancelled() => anyhow::bail!("Cloudflare Workers AI generation cancelled"),
            res = resp.json() => res?,
        };

        let img_b64 = body
            .pointer("/result/image")
            .and_then(|v| v.as_str())
            .context("Cloudflare Workers AI response missing `/result/image` base64")?;
        let raw_bytes = base64::engine::general_purpose::STANDARD.decode(img_b64)?;
        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(output_path, raw_bytes)?;
        Ok(output_path.to_path_buf())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_cloudflare_edge_endpoints_and_multi_ref_payload() {
        let url = CloudflareWorkersAiDriver::endpoint_url(
            "0123456789abcdef0123456789abcdef",
            CloudflareModel::Flux2Klein4B,
        );
        assert!(url.ends_with("/ai/run/@cf/black-forest-labs/flux-2-klein-4b"));

        let payload = CloudflareWorkersAiDriver::build_payload(
            CloudflareModel::Flux2Klein4B,
            "Founder at terminal desk",
            &["AAAA".into()],
        )
        .unwrap();
        assert_eq!(payload["reference_images"][0], "AAAA");
    }
}
