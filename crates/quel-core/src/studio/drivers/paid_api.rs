use crate::auth::OPENROUTER_KEYCHAIN_ALIAS;
use crate::studio::drivers::assert_commercial_safe_model;
use crate::traits::SecretStore;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub const GEMINI_NANO_BANANA_3_MODEL: &str = "gemini-nano-banana-3";
pub const AGNES_IMAGE_21_FLASH: &str = "agnes-image-2.1-flash";
pub const AGNES_IMAGE_20_FLASH: &str = "agnes-image-2.0-flash";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaidApiProvider {
    GoogleGemini,
    AgnesAi,
    OpenRouter,
    FalAi,
    Replicate,
}

/// Official Google Gemini API driver (`gemini-nano-banana-3`) supporting Batch API for 50% cost savings.
pub struct GeminiBatchDriver {
    http: reqwest::Client,
}

impl Default for GeminiBatchDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl GeminiBatchDriver {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(120))
            .build()
            .expect("reqwest client");
        Self { http }
    }

    pub fn build_endpoint(model: &str, use_batch_api: bool, api_key: &str) -> Result<String> {
        assert_commercial_safe_model(model)?;
        if use_batch_api {
            Ok(format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{model}:batchGenerateContent?key={api_key}"
            ))
        } else {
            Ok(format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={api_key}"
            ))
        }
    }

    pub async fn submit_batch_prompts(
        &self,
        prompts: &[String],
        store: &dyn SecretStore,
        cancel: CancellationToken,
    ) -> Result<serde_json::Value> {
        let key = store
            .get("gemini_api_key")
            .await
            .map_err(|e| anyhow::anyhow!("keychain error: {e}"))?
            .context("Google AI Studio key not found in OS keychain — configure in /providers")?;
        let url = Self::build_endpoint(GEMINI_NANO_BANANA_3_MODEL, true, &key)?;
        let requests: Vec<serde_json::Value> = prompts
            .iter()
            .map(|p| {
                serde_json::json!({
                    "request": {
                        "contents": [{ "parts": [{ "text": p }] }],
                        "generationConfig": { "responseModalities": ["TEXT", "IMAGE"] }
                    }
                })
            })
            .collect();
        let body = serde_json::json!({ "requests": requests });
        let fut = self.http.post(&url).json(&body).send();
        let resp = tokio::select! {
            biased;
            _ = cancel.cancelled() => anyhow::bail!("Gemini Batch API request cancelled"),
            r = fut => r?.error_for_status()?,
        };
        Ok(resp.json().await?)
    }
}

/// Official OpenRouter API driver (used for Vision-LLM Stage-3 audits & Director JSON).
pub struct OpenRouterStudioDriver {
    http: reqwest::Client,
}

impl Default for OpenRouterStudioDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl OpenRouterStudioDriver {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(60))
            .build()
            .expect("reqwest client");
        Self { http }
    }

    pub async fn chat_json(
        &self,
        model: &str,
        system_prompt: &str,
        user_prompt: &str,
        store: &dyn SecretStore,
        cancel: CancellationToken,
    ) -> Result<String> {
        assert_commercial_safe_model(model)?;
        let key = store
            .get(OPENROUTER_KEYCHAIN_ALIAS)
            .await
            .map_err(|e| anyhow::anyhow!("keychain error: {e}"))?
            .context(
                "OpenRouter key not found in OS keychain — connect via 1-Click PKCE in /providers",
            )?;

        let body = serde_json::json!({
            "model": model,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_prompt }
            ]
        });
        let fut = self
            .http
            .post("https://openrouter.ai/api/v1/chat/completions")
            .bearer_auth(key.as_str())
            .header("HTTP-Referer", "https://github.com/Prof-bilal/quel")
            .header("X-Title", "Quel Dev Studio")
            .json(&body)
            .send();

        let resp = tokio::select! {
            biased;
            _ = cancel.cancelled() => anyhow::bail!("OpenRouter request cancelled"),
            r = fut => r?.error_for_status()?,
        };
        let val: serde_json::Value = resp.json().await?;
        let text = val
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        Ok(text)
    }
}

/// Official fal.ai API driver using `Authorization: Key <KEY>`.
pub struct FalAiDriver {
    http: reqwest::Client,
}

impl Default for FalAiDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl FalAiDriver {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(120))
            .build()
            .expect("reqwest client");
        Self { http }
    }

    pub fn auth_header_value(key: &str) -> String {
        format!("Key {}", key.trim())
    }

    pub async fn submit_queue_job(
        &self,
        model_endpoint: &str,
        payload: serde_json::Value,
        store: &dyn SecretStore,
        cancel: CancellationToken,
    ) -> Result<serde_json::Value> {
        assert_commercial_safe_model(model_endpoint)?;
        let key = store
            .get("fal_api_key")
            .await
            .map_err(|e| anyhow::anyhow!("keychain error: {e}"))?
            .context("fal.ai key not found in OS keychain — configure in /providers")?;

        let url = format!(
            "https://queue.fal.run/{}",
            model_endpoint.trim_start_matches('/')
        );
        let fut = self
            .http
            .post(&url)
            .header("Authorization", Self::auth_header_value(&key))
            .json(&payload)
            .send();

        let resp = tokio::select! {
            biased;
            _ = cancel.cancelled() => anyhow::bail!("fal.ai job submission cancelled"),
            r = fut => r?.error_for_status()?,
        };
        Ok(resp.json().await?)
    }
}

/// Official Replicate API driver.
pub struct ReplicateDriver {
    http: reqwest::Client,
}

impl Default for ReplicateDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplicateDriver {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(120))
            .build()
            .expect("reqwest client");
        Self { http }
    }

    pub async fn create_prediction(
        &self,
        model_slug: &str,
        input: serde_json::Value,
        store: &dyn SecretStore,
        cancel: CancellationToken,
    ) -> Result<serde_json::Value> {
        assert_commercial_safe_model(model_slug)?;
        let token = store
            .get("replicate_api_token")
            .await
            .map_err(|e| anyhow::anyhow!("keychain error: {e}"))?
            .context("Replicate token not found in OS keychain — configure in /providers")?;

        let url = format!("https://api.replicate.com/v1/models/{model_slug}/predictions");
        let fut = self
            .http
            .post(&url)
            .bearer_auth(token.as_str())
            .json(&serde_json::json!({ "input": input }))
            .send();

        let resp = tokio::select! {
            biased;
            _ = cancel.cancelled() => anyhow::bail!("Replicate prediction cancelled"),
            r = fut => r?.error_for_status()?,
        };
        Ok(resp.json().await?)
    }
}

/// Official Agnes AI image driver (`https://apihub.agnes-ai.com/v1/images/generations`),
/// supporting `agnes-image-2.1-flash` (text-to-image + multi-image composition) and `agnes-image-2.0-flash`.
pub struct AgnesAiDriver {
    http: reqwest::Client,
}

impl Default for AgnesAiDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl AgnesAiDriver {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(180))
            .build()
            .expect("reqwest client");
        Self { http }
    }

    pub fn build_payload(
        model: &str,
        prompt: &str,
        size: &str,
        reference_data_uris: &[String],
    ) -> Result<serde_json::Value> {
        assert_commercial_safe_model(model)?;
        if reference_data_uris.is_empty() {
            Ok(serde_json::json!({
                "model": model,
                "prompt": prompt,
                "size": size,
            }))
        } else {
            Ok(serde_json::json!({
                "model": model,
                "prompt": prompt,
                "size": size,
                "extra_body": {
                    "image": reference_data_uris,
                    "response_format": "b64_json",
                }
            }))
        }
    }

    pub async fn generate(
        &self,
        model: &str,
        prompt: &str,
        size: &str,
        reference_data_uris: &[String],
        store: &dyn SecretStore,
        cancel: CancellationToken,
    ) -> Result<serde_json::Value> {
        let key = store
            .get("agnes_api_key")
            .await
            .map_err(|e| anyhow::anyhow!("keychain error: {e}"))?
            .context(
                "Agnes AI key not found in OS keychain — connect in /dev-studio [3] Keys & Models",
            )?;
        let body = Self::build_payload(model, prompt, size, reference_data_uris)?;
        let fut = self
            .http
            .post("https://apihub.agnes-ai.com/v1/images/generations")
            .bearer_auth(key.as_str())
            .json(&body)
            .send();
        let resp = tokio::select! {
            biased;
            _ = cancel.cancelled() => anyhow::bail!("Agnes AI generation cancelled"),
            r = fut => r?.error_for_status()?,
        };
        Ok(resp.json().await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gemini_batch_agnes_and_fal_auth_headers_match_spec() {
        let batch_url =
            GeminiBatchDriver::build_endpoint(GEMINI_NANO_BANANA_3_MODEL, true, "testkey").unwrap();
        assert!(batch_url.contains("gemini-nano-banana-3:batchGenerateContent"));
        assert_eq!(FalAiDriver::auth_header_value("fal_123"), "Key fal_123");

        let agnes_payload = AgnesAiDriver::build_payload(
            AGNES_IMAGE_21_FLASH,
            "Minimalist developer studio hero",
            "1024x1024",
            &["data:image/png;base64,AAAA".into()],
        )
        .unwrap();
        assert_eq!(agnes_payload["model"], "agnes-image-2.1-flash");
        assert_eq!(
            agnes_payload["extra_body"]["image"][0],
            "data:image/png;base64,AAAA"
        );
    }
}
