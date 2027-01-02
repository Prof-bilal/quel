use super::NativeHttpProvider;
use super::custom_registry::{self, CustomApiFormat};
use crate::traits::TurnEvent;
use anyhow::Result;
use serde::Deserialize;
use serde_json::json;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Native Rust Tier-1 HTTP runtime (Ollama `/api/tags` + `/api/chat` streaming, ~4 MiB RSS).
#[derive(Clone)]
pub struct Tier1OllamaClient {
    http: reqwest::Client,
    base_url: String,
}

#[derive(Debug, Deserialize)]
struct OllamaTagsResp {
    models: Vec<OllamaModel>,
}

#[derive(Debug, Deserialize)]
struct OllamaModel {
    name: String,
}

#[derive(Debug, Deserialize)]
struct OllamaChatChunk {
    message: Option<OllamaChunkMsg>,
    done: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct OllamaChunkMsg {
    content: Option<String>,
}

impl Tier1OllamaClient {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            http: crate::http::shared_http_client().clone(),
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }

    pub fn localhost() -> Self {
        Self::new("http://127.0.0.1:11434")
    }

    /// Probe local Ollama with `GET /api/tags` and return available model IDs.
    pub async fn list_models(&self) -> Result<Vec<String>> {
        let url = format!("{}/api/tags", self.base_url);
        let resp: OllamaTagsResp = self
            .http
            .get(url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(resp.models.into_iter().map(|m| m.name).collect())
    }

    /// Stream a chat turn from `POST /api/chat`, emitting `TurnEvent::Delta` and `TurnEvent::Finished`.
    pub async fn stream_chat(
        &self,
        model: &str,
        system_prompt: &str,
        user_prompt: &str,
        tx: mpsc::Sender<TurnEvent>,
    ) -> Result<String> {
        self.stream_chat_cancellable(
            model,
            system_prompt,
            user_prompt,
            tx,
            CancellationToken::new(),
        )
        .await
    }

    /// Stream a chat turn with immediate per-turn `CancellationToken` support.
    /// When `cancel` fires, the HTTP response stream is dropped immediately (closing the socket
    /// and halting token generation/billing) and `TurnEvent::Cancelled` is emitted.
    pub async fn stream_chat_cancellable(
        &self,
        model: &str,
        system_prompt: &str,
        user_prompt: &str,
        tx: mpsc::Sender<TurnEvent>,
        cancel: CancellationToken,
    ) -> Result<String> {
        if cancel.is_cancelled() {
            let _ = tx
                .send(TurnEvent::Cancelled {
                    partial_text: String::new(),
                })
                .await;
            return Ok(String::new());
        }

        let url = format!("{}/api/chat", self.base_url);
        let body = json!({
            "model": model,
            "stream": true,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_prompt }
            ]
        });

        let send_fut = self.http.post(url).json(&body).send();
        let mut resp = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                let _ = tx
                    .send(TurnEvent::Cancelled {
                        partial_text: String::new(),
                    })
                    .await;
                return Ok(String::new());
            }
            res = send_fut => res?.error_for_status()?,
        };

        let mut full_text = String::new();
        let mut byte_buf: Vec<u8> = Vec::new();

        loop {
            let next_chunk = tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    drop(resp);
                    let _ = tx
                        .send(TurnEvent::Cancelled {
                            partial_text: full_text.clone(),
                        })
                        .await;
                    return Ok(full_text);
                }
                chunk = resp.chunk() => chunk?,
            };
            let Some(chunk) = next_chunk else {
                break;
            };
            byte_buf.extend_from_slice(&chunk);
            while let Some(nl) = byte_buf.iter().position(|&b| b == b'\n') {
                let raw_bytes: Vec<u8> = byte_buf.drain(..=nl).collect();
                let raw_line = String::from_utf8_lossy(&raw_bytes);
                let trimmed = raw_line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Ok(parsed) = serde_json::from_str::<OllamaChatChunk>(trimmed) {
                    if let Some(delta) = parsed.message.and_then(|m| m.content)
                        && !delta.is_empty()
                    {
                        let safe = crate::context::output_compressor::redact_secrets(&delta);
                        full_text.push_str(&safe);
                        let _ = tx.send(TurnEvent::Delta(safe)).await;
                    }
                    if parsed.done == Some(true) {
                        let safe_full =
                            crate::context::output_compressor::redact_secrets(&full_text);
                        let _ = tx
                            .send(TurnEvent::Finished {
                                full_text: safe_full.clone(),
                                model: model.to_string(),
                            })
                            .await;
                        return Ok(safe_full);
                    }
                }
            }
        }

        if !byte_buf.is_empty() {
            let raw_line = String::from_utf8_lossy(&byte_buf);
            let trimmed = raw_line.trim();
            if let Ok(parsed) = serde_json::from_str::<OllamaChatChunk>(trimmed)
                && let Some(delta) = parsed.message.and_then(|m| m.content)
                && !delta.is_empty()
            {
                let safe = crate::context::output_compressor::redact_secrets(&delta);
                full_text.push_str(&safe);
                let _ = tx.send(TurnEvent::Delta(safe)).await;
            }
        }

        let safe_full = crate::context::output_compressor::redact_secrets(&full_text);
        let _ = tx
            .send(TurnEvent::Finished {
                full_text: safe_full.clone(),
                model: model.to_string(),
            })
            .await;
        Ok(safe_full)
    }
}

fn env_key(names: &[&str], override_key: Option<&str>) -> Result<String> {
    override_key
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
        .or_else(|| {
            names
                .iter()
                .find_map(|k| std::env::var(k).ok().filter(|v| !v.trim().is_empty()))
        })
        .ok_or_else(|| anyhow::anyhow!("missing API key (set {})", names.join(" or ")))
}

fn extract_sse_delta(provider: &NativeHttpProvider, val: &serde_json::Value) -> Option<String> {
    let text = match provider {
        NativeHttpProvider::OpenAi | NativeHttpProvider::OpenRouter => val
            .pointer("/choices/0/delta/content")
            .and_then(|v| v.as_str()),
        NativeHttpProvider::Anthropic => val
            .pointer("/delta/text")
            .or_else(|| val.pointer("/content_block/delta/text"))
            .and_then(|v| v.as_str()),
        NativeHttpProvider::Gemini => val
            .pointer("/candidates/0/content/parts/0/text")
            .and_then(|v| v.as_str()),
        NativeHttpProvider::Custom(id) => {
            let format = custom_registry::custom_provider_config(id)
                .map(|c| c.api_format)
                .unwrap_or(CustomApiFormat::OpenAiCompat);
            match format {
                CustomApiFormat::OpenAiCompat => val
                    .pointer("/choices/0/delta/content")
                    .and_then(|v| v.as_str()),
                CustomApiFormat::Anthropic => val
                    .pointer("/delta/text")
                    .or_else(|| val.pointer("/content_block/delta/text"))
                    .and_then(|v| v.as_str()),
                CustomApiFormat::Gemini => val
                    .pointer("/candidates/0/content/parts/0/text")
                    .and_then(|v| v.as_str()),
            }
        }
        NativeHttpProvider::Ollama => None,
    }?;
    (!text.is_empty()).then(|| text.to_string())
}

/// Stream a chat turn over a native Rust HTTP provider (`openai`, `openrouter`, `anthropic`,
/// `gemini`, or local `ollama`) without spawning a heavy CLI process.
pub async fn stream_native_http_cancellable(
    provider: NativeHttpProvider,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    tx: mpsc::Sender<TurnEvent>,
    cancel: CancellationToken,
) -> Result<String> {
    stream_native_http_cancellable_with_key(
        provider,
        model,
        system_prompt,
        user_prompt,
        None,
        tx,
        cancel,
    )
    .await
}

/// Same as [`stream_native_http_cancellable`] with an explicit API key (e.g. loaded from the OS
/// keychain) that takes precedence over environment variables.
pub async fn stream_native_http_cancellable_with_key(
    provider: NativeHttpProvider,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    override_key: Option<&str>,
    tx: mpsc::Sender<TurnEvent>,
    cancel: CancellationToken,
) -> Result<String> {
    if provider == NativeHttpProvider::Ollama {
        return Tier1OllamaClient::localhost()
            .stream_chat_cancellable(model, system_prompt, user_prompt, tx, cancel)
            .await;
    }
    if cancel.is_cancelled() {
        let _ = tx
            .send(TurnEvent::Cancelled {
                partial_text: String::new(),
            })
            .await;
        return Ok(String::new());
    }
    let http = crate::http::shared_http_client();
    let mut req = match &provider {
        NativeHttpProvider::OpenAi | NativeHttpProvider::OpenRouter => {
            let (key, url) = if matches!(&provider, NativeHttpProvider::OpenAi) {
                (
                    env_key(&["OPENAI_API_KEY"], override_key)?,
                    "https://api.openai.com/v1/chat/completions",
                )
            } else {
                (
                    env_key(&["OPENROUTER_API_KEY"], override_key)?,
                    "https://openrouter.ai/api/v1/chat/completions",
                )
            };
            http.post(url).bearer_auth(key).json(&json!({
                "model": model,
                "stream": true,
                "stream_options": { "include_usage": true },
                "messages": [
                    { "role": "system", "content": system_prompt },
                    { "role": "user", "content": user_prompt }
                ]
            }))
        }
        NativeHttpProvider::Anthropic => {
            let key = env_key(&["ANTHROPIC_API_KEY"], override_key)?;
            // O4: Prompt caching (`cache_control: ephemeral`) cuts cached system prefix cost up to 90%.
            http.post("https://api.anthropic.com/v1/messages")
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01")
                .json(&json!({
                    "model": model,
                    "max_tokens": 4096,
                    "stream": true,
                    "system": [{
                        "type": "text",
                        "text": system_prompt,
                        "cache_control": { "type": "ephemeral" }
                    }],
                    "messages": [{ "role": "user", "content": user_prompt }]
                }))
        }
        NativeHttpProvider::Gemini => {
            let key = env_key(&["GEMINI_API_KEY", "GOOGLE_API_KEY"], override_key)?;
            let url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{}:streamGenerateContent?alt=sse&key={}",
                model, key
            );
            http.post(url).json(&json!({
                "systemInstruction": { "parts": [{ "text": system_prompt }] },
                "contents": [{ "role": "user", "parts": [{ "text": user_prompt }] }]
            }))
        }
        NativeHttpProvider::Custom(id) => {
            let cfg = custom_registry::custom_provider_config(id).ok_or_else(|| {
                anyhow::anyhow!(
                    "custom provider `{id}` is not configured in ~/.config/quel/providers.toml"
                )
            })?;
            let key = override_key
                .map(|k| k.trim().to_string())
                .filter(|k| !k.is_empty())
                .or_else(|| {
                    cfg.api_key_env.as_deref().and_then(|env| {
                        std::env::var(env)
                            .ok()
                            .map(|v| v.trim().to_string())
                            .filter(|v| !v.is_empty())
                    })
                });
            if key.is_none() && cfg.api_key_env.is_some() {
                anyhow::bail!(
                    "missing API key (set {} or save key in OS keychain alias custom_provider:{})",
                    cfg.api_key_env.as_deref().unwrap_or("API_KEY"),
                    id
                );
            }
            let base = cfg.base_url.trim_end_matches('/');
            match cfg.api_format {
                CustomApiFormat::OpenAiCompat => {
                    let url = if base.ends_with("/chat/completions") {
                        base.to_string()
                    } else {
                        format!("{base}/chat/completions")
                    };
                    let mut r = http.post(url).json(&json!({
                        "model": model,
                        "stream": true,
                        "messages": [
                            { "role": "system", "content": system_prompt },
                            { "role": "user", "content": user_prompt }
                        ]
                    }));
                    if let Some(k) = key.as_deref() {
                        r = r.bearer_auth(k);
                    }
                    r
                }
                CustomApiFormat::Anthropic => {
                    let k = key.ok_or_else(|| {
                        anyhow::anyhow!(
                            "missing API key (set {} or save key in OS keychain alias custom_provider:{})",
                            cfg.api_key_env.as_deref().unwrap_or("API_KEY"),
                            id
                        )
                    })?;
                    let url = if base.ends_with("/messages") {
                        base.to_string()
                    } else if base.ends_with("/v1") {
                        format!("{base}/messages")
                    } else {
                        format!("{base}/v1/messages")
                    };
                    let mut r = http
                        .post(url)
                        .header("anthropic-version", "2023-06-01")
                        .json(&json!({
                            "model": model,
                            "max_tokens": 4096,
                            "stream": true,
                            "system": system_prompt,
                            "messages": [{ "role": "user", "content": user_prompt }]
                        }));
                    if k.starts_with("sk-ant-oat") {
                        r = r
                            .bearer_auth(&k)
                            .header("anthropic-beta", "oauth-2025-04-20");
                    } else {
                        r = r.header("x-api-key", &k);
                    }
                    r
                }
                CustomApiFormat::Gemini => {
                    let base_norm = if base.ends_with("/v1beta") || base.ends_with("/v1") {
                        base.to_string()
                    } else {
                        format!("{base}/v1beta")
                    };
                    let url = format!("{base_norm}/models/{model}:streamGenerateContent?alt=sse");
                    let mut r = http.post(url).json(&json!({
                        "systemInstruction": { "parts": [{ "text": system_prompt }] },
                        "contents": [{ "role": "user", "parts": [{ "text": user_prompt }] }]
                    }));
                    if let Some(k) = key.as_deref() {
                        if k.starts_with("AIza") {
                            r = r.header("x-goog-api-key", k);
                        } else {
                            r = r.bearer_auth(k);
                        }
                    }
                    r
                }
            }
        }
        NativeHttpProvider::Ollama => unreachable!(),
    };
    req = req.header("accept", "text/event-stream");
    let send_fut = req.send();
    let mut resp = tokio::select! {
        biased;
        _ = cancel.cancelled() => {
            let _ = tx
                .send(TurnEvent::Cancelled {
                    partial_text: String::new(),
                })
                .await;
            return Ok(String::new());
        }
        res = send_fut => res?.error_for_status()?,
    };

    let mut full_text = String::new();
    let mut byte_buf: Vec<u8> = Vec::new();
    'stream: loop {
        let next_chunk = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                drop(resp);
                let _ = tx
                    .send(TurnEvent::Cancelled {
                        partial_text: full_text.clone(),
                    })
                    .await;
                return Ok(full_text);
            }
            chunk = resp.chunk() => chunk?,
        };
        let Some(chunk) = next_chunk else {
            break;
        };
        byte_buf.extend_from_slice(&chunk);
        while let Some(nl) = byte_buf.iter().position(|&b| b == b'\n') {
            let raw_bytes: Vec<u8> = byte_buf.drain(..=nl).collect();
            let raw_line = String::from_utf8_lossy(&raw_bytes);
            let trimmed = raw_line.trim();
            let Some(data) = trimmed.strip_prefix("data:") else {
                continue;
            };
            let data = data.trim();
            if data.is_empty() {
                continue;
            }
            if data == "[DONE]" {
                break 'stream;
            }
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(data) {
                if let Some(usage) = extract_sse_usage(&val, model) {
                    let _ = tx
                        .send(TurnEvent::Usage {
                            input_tokens: usage.input_tokens,
                            output_tokens: usage.output_tokens,
                            cache_read_tokens: usage.cache_read_tokens,
                            cache_write_tokens: usage.cache_write_tokens,
                            cost_usd: usage.cost_usd,
                        })
                        .await;
                }
                if let Some(delta) = extract_sse_delta(&provider, &val) {
                    let safe = crate::context::output_compressor::redact_secrets(&delta);
                    full_text.push_str(&safe);
                    let _ = tx.send(TurnEvent::Delta(safe)).await;
                }
            }
        }
    }
    let safe_full = crate::context::output_compressor::redact_secrets(&full_text);
    let _ = tx
        .send(TurnEvent::Finished {
            full_text: safe_full.clone(),
            model: model.to_string(),
        })
        .await;
    Ok(safe_full)
}

/// Extract real `TokenUsage` from OpenAI (`usage`), Anthropic (`message.usage` / `usage`),
/// or Gemini (`usageMetadata`) SSE chunks.
fn extract_sse_usage(
    val: &serde_json::Value,
    model: &str,
) -> Option<super::budget_guard::TokenUsage> {
    let u = val
        .get("usage")
        .or_else(|| val.pointer("/message/usage"))
        .or_else(|| val.get("usageMetadata"))?;
    let input = u
        .get("prompt_tokens")
        .or_else(|| u.get("input_tokens"))
        .or_else(|| u.get("promptTokenCount"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let output = u
        .get("completion_tokens")
        .or_else(|| u.get("output_tokens"))
        .or_else(|| u.get("candidatesTokenCount"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let cache_read = u
        .get("cache_read_input_tokens")
        .or_else(|| u.pointer("/prompt_tokens_details/cached_tokens"))
        .or_else(|| u.get("cachedContentTokenCount"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let cache_write = u
        .get("cache_creation_input_tokens")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    if input == 0 && output == 0 && cache_read == 0 && cache_write == 0 {
        return None;
    }
    let mut usage = super::budget_guard::TokenUsage {
        input_tokens: input,
        output_tokens: output,
        cache_read_tokens: cache_read,
        cache_write_tokens: cache_write,
        cost_usd: 0.0,
    };
    usage.cost_usd = super::budget_guard::estimate_cost_usd(model, &usage);
    Some(usage)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stream_chat_cancellable_stops_immediately_on_cancelled_token() {
        let client = Tier1OllamaClient::new("http://127.0.0.1:1");
        let (tx, mut rx) = mpsc::channel(4);
        let token = CancellationToken::new();
        token.cancel();

        let res = client
            .stream_chat_cancellable("qwen2.5-coder", "sys", "hello", tx, token)
            .await
            .expect("cancelled turn should return Ok");
        assert!(res.is_empty());
        assert!(matches!(rx.recv().await, Some(TurnEvent::Cancelled { .. })));
    }

    #[test]
    fn sse_delta_parses_openai_and_openrouter_content() {
        let chunk = serde_json::json!({
            "choices": [{ "delta": { "content": "hello" } }]
        });
        assert_eq!(
            extract_sse_delta(&NativeHttpProvider::OpenAi, &chunk),
            Some("hello".to_string())
        );
        assert_eq!(
            extract_sse_delta(&NativeHttpProvider::OpenRouter, &chunk),
            Some("hello".to_string())
        );
        let empty = serde_json::json!({
            "choices": [{ "delta": { "content": "" } }]
        });
        assert_eq!(extract_sse_delta(&NativeHttpProvider::OpenAi, &empty), None);
    }

    #[test]
    fn sse_delta_parses_anthropic_text_delta() {
        let chunk = serde_json::json!({
            "type": "content_block_delta",
            "delta": { "type": "text_delta", "text": "world" }
        });
        assert_eq!(
            extract_sse_delta(&NativeHttpProvider::Anthropic, &chunk),
            Some("world".to_string())
        );
        let nested = serde_json::json!({
            "content_block": { "delta": { "text": "nested" } }
        });
        assert_eq!(
            extract_sse_delta(&NativeHttpProvider::Anthropic, &nested),
            Some("nested".to_string())
        );
        let other = serde_json::json!({ "delta": { "type": "message_start" } });
        assert_eq!(
            extract_sse_delta(&NativeHttpProvider::Anthropic, &other),
            None
        );
    }

    #[test]
    fn sse_delta_parses_gemini_candidate_text() {
        let chunk = serde_json::json!({
            "candidates": [{ "content": { "parts": [{ "text": "gemini" }] } }]
        });
        assert_eq!(
            extract_sse_delta(&NativeHttpProvider::Gemini, &chunk),
            Some("gemini".to_string())
        );
        let empty = serde_json::json!({
            "candidates": [{ "content": { "parts": [{ "text": "" }] } }]
        });
        assert_eq!(extract_sse_delta(&NativeHttpProvider::Gemini, &empty), None);
    }
}
