use crate::studio::backend::{
    LicenseClass, MediaBackend, MediaBackendError, MediaKind, MediaOutput, MediaRequest,
    StudioModelEntry, StudioTier,
};
use crate::studio::gemini_image::{extract_image_from_gemini_response, resolve_gemini_api_key};
use async_trait::async_trait;
use serde_json::{Value, json};
use std::time::Duration;

pub const GEMINI_NANO_BANANA_3_ID: &str = "gemini-nano-banana-3";

pub const GEMINI_STUDIO_CATALOG: &[StudioModelEntry] = &[
    StudioModelEntry {
        id: GEMINI_NANO_BANANA_3_ID,
        provider: "gemini",
        kind: MediaKind::Image,
        tier: StudioTier::PaidPro,
        license: LicenseClass::CommercialSafe,
        license_spdx: "Commercial-API",
        quota_note: "1K/2K/4K, alpha transparency, layer decomposition",
    },
    StudioModelEntry {
        id: "gemini-3.1-flash-image",
        provider: "gemini",
        kind: MediaKind::Image,
        tier: StudioTier::PaidPro,
        license: LicenseClass::CommercialSafe,
        license_spdx: "Commercial-API",
        quota_note: "Fast Gemini image generation",
    },
    StudioModelEntry {
        id: "gemini-3-pro-image",
        provider: "gemini",
        kind: MediaKind::Image,
        tier: StudioTier::PaidPro,
        license: LicenseClass::CommercialSafe,
        license_spdx: "Commercial-API",
        quota_note: "High-detail Gemini Pro image generation",
    },
];

pub struct GeminiStudioBackend {
    pub api_key: Option<String>,
    pub api_base: String,
}

impl Default for GeminiStudioBackend {
    fn default() -> Self {
        Self::from_env()
    }
}

impl GeminiStudioBackend {
    pub fn from_env() -> Self {
        Self {
            api_key: resolve_gemini_api_key(),
            api_base: "https://generativelanguage.googleapis.com".to_string(),
        }
    }

    pub fn with_api_key(key: impl Into<String>) -> Self {
        Self {
            api_key: Some(key.into()),
            api_base: "https://generativelanguage.googleapis.com".to_string(),
        }
    }

    /// Build official Gemini Nano Banana 3 / 3.1 payload including 1K/2K/4K resolution,
    /// alpha transparency, and layer decomposition options.
    pub fn build_request_body(req: &MediaRequest) -> Value {
        let mut image_cfg = json!({
            "imageSize": req.resolution.as_str(),
        });
        if req.alpha_transparency {
            image_cfg["alphaTransparency"] = json!(true);
        }
        if req.layer_decomposition {
            image_cfg["layerDecomposition"] = json!(true);
        }
        json!({
            "contents": [{
                "parts": [{ "text": req.prompt }]
            }],
            "generationConfig": {
                "responseModalities": ["IMAGE", "TEXT"],
                "imageConfig": image_cfg,
            }
        })
    }
}

#[async_trait]
impl MediaBackend for GeminiStudioBackend {
    fn name(&self) -> &'static str {
        "gemini"
    }

    fn tier(&self) -> StudioTier {
        StudioTier::PaidPro
    }

    fn supported_kinds(&self) -> &'static [MediaKind] {
        &[MediaKind::Image, MediaKind::CharacterConsistentImage]
    }

    fn catalog(&self) -> &'static [StudioModelEntry] {
        GEMINI_STUDIO_CATALOG
    }

    async fn generate(&self, req: &MediaRequest) -> Result<MediaOutput, MediaBackendError> {
        if !self.supported_kinds().contains(&req.kind) {
            return Err(MediaBackendError::UnsupportedCapability {
                provider: self.name().into(),
                kind: req.kind,
            });
        }
        let Some(key) = &self.api_key else {
            return Err(MediaBackendError::AuthMissing {
                provider: self.name().into(),
                hint: "Set `GEMINI_API_KEY` or connect Google AI Studio in `/providers`".into(),
            });
        };
        let model = req
            .model
            .clone()
            .unwrap_or_else(|| GEMINI_NANO_BANANA_3_ID.to_string());
        let url = format!(
            "{}/v1beta/models/{model}:generateContent?key={key}",
            self.api_base.trim_end_matches('/')
        );
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| MediaBackendError::ProviderFailure(e.to_string()))?;
        let resp = client
            .post(&url)
            .json(&Self::build_request_body(req))
            .send()
            .await
            .map_err(|e| MediaBackendError::ProviderFailure(e.to_string()))?;
        let status = resp.status().as_u16();
        if status == 402 || status == 429 {
            return Err(MediaBackendError::QuotaExhausted {
                provider: self.name().into(),
                status,
                detail: "Gemini image quota exhausted".into(),
            });
        }
        if status == 401 || status == 403 {
            return Err(MediaBackendError::AuthMissing {
                provider: self.name().into(),
                hint: "Gemini API key rejected".into(),
            });
        }
        if !resp.status().is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(MediaBackendError::ProviderFailure(format!(
                "HTTP {status}: {text}"
            )));
        }
        let payload: Value = resp
            .json()
            .await
            .map_err(|e| MediaBackendError::ProviderFailure(e.to_string()))?;
        let (bytes, _mime, caption) = extract_image_from_gemini_response(&payload)
            .map_err(|e| MediaBackendError::ProviderFailure(e.to_string()))?;
        if let Some(parent) = req.output_path.parent() {
            let _ = tokio::fs::create_dir_all(parent).await;
        }
        tokio::fs::write(&req.output_path, &bytes)
            .await
            .map_err(|e| MediaBackendError::ProviderFailure(e.to_string()))?;
        Ok(MediaOutput {
            path: req.output_path.clone(),
            provider: self.name().into(),
            model,
            tier: StudioTier::PaidPro,
            license: LicenseClass::CommercialSafe,
            est_cost_usd: 0.04,
            notes: caption.unwrap_or_else(|| {
                format!(
                    "Gemini {} (alpha={}, layers={})",
                    req.resolution.as_str(),
                    req.alpha_transparency,
                    req.layer_decomposition
                )
            }),
        })
    }
}
