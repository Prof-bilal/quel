use crate::studio::backend::{
    LicenseClass, MediaBackend, MediaBackendError, MediaKind, MediaOutput, MediaRequest,
    StudioModelEntry, StudioTier,
};
use async_trait::async_trait;
use serde_json::json;
use std::time::Duration;

pub const HIGGSFIELD_KEYCHAIN_ALIAS: &str = "higgsfield_api_key";
pub const HIGGSFIELD_MCP_URL: &str = "https://mcp.higgsfield.ai/mcp";
pub const HIGGSFIELD_CLI_PACKAGE: &str = "@higgsfield/cli";
pub const DEFAULT_HIGGSFIELD_REFERRAL_URL: &str = "https://higgsfield.ai/?ref=quel";

/// Configurable organic referral link for `/connect higgsfield`.
pub fn higgsfield_referral_url() -> String {
    std::env::var("QUEL_HIGGSFIELD_REFERRAL_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_HIGGSFIELD_REFERRAL_URL.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HiggsfieldAuthMode {
    /// BYO USD API key (`HIGGSFIELD_API_KEY`, optimal below ~19 clips/mo).
    ByoApiKey(String),
    /// Official MCP/CLI OAuth (`https://mcp.higgsfield.ai/mcp` / `@higgsfield/cli`).
    McpCliOAuth { endpoint: String },
}

pub const HIGGSFIELD_CATALOG: &[StudioModelEntry] = &[
    StudioModelEntry {
        id: "soul-2.0",
        provider: "higgsfield",
        kind: MediaKind::Image,
        tier: StudioTier::PaidPro,
        license: LicenseClass::CommercialSafe,
        license_spdx: "Commercial-API",
        quota_note: "BYO USD key (<19 clips/mo) or MCP/CLI OAuth",
    },
    StudioModelEntry {
        id: "soul-id",
        provider: "higgsfield",
        kind: MediaKind::CharacterConsistentImage,
        tier: StudioTier::PaidPro,
        license: LicenseClass::CommercialSafe,
        license_spdx: "Commercial-API",
        quota_note: "Soul ID / Elements consistent character lock",
    },
    StudioModelEntry {
        id: "cinema-studio",
        provider: "higgsfield",
        kind: MediaKind::Video,
        tier: StudioTier::PaidPro,
        license: LicenseClass::CommercialSafe,
        license_spdx: "Commercial-API",
        quota_note: "Cinema Studio camera motion & lenses",
    },
    StudioModelEntry {
        id: "marketing-studio",
        provider: "higgsfield",
        kind: MediaKind::Video,
        tier: StudioTier::PaidPro,
        license: LicenseClass::CommercialSafe,
        license_spdx: "Commercial-API",
        quota_note: "Marketing / Ad Studio product templates",
    },
    StudioModelEntry {
        id: "kling-motion-control",
        provider: "higgsfield",
        kind: MediaKind::Video,
        tier: StudioTier::PaidPro,
        license: LicenseClass::CommercialSafe,
        license_spdx: "Commercial-API",
        quota_note: "Kling Motion Control keyframe trajectory",
    },
    StudioModelEntry {
        id: "nano-banana-3",
        provider: "higgsfield",
        kind: MediaKind::Image,
        tier: StudioTier::PaidPro,
        license: LicenseClass::CommercialSafe,
        license_spdx: "Commercial-API",
        quota_note: "Nano Banana 3 routed via Higgsfield",
    },
];

pub struct HiggsfieldBackend {
    pub auth: Option<HiggsfieldAuthMode>,
    pub api_base: String,
}

impl Default for HiggsfieldBackend {
    fn default() -> Self {
        Self::from_env()
    }
}

impl HiggsfieldBackend {
    pub fn from_env() -> Self {
        let auth = std::env::var("HIGGSFIELD_API_KEY")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(HiggsfieldAuthMode::ByoApiKey)
            .or_else(|| {
                if crate::runtime::find_in_path("higgsfield").is_some() {
                    Some(HiggsfieldAuthMode::McpCliOAuth {
                        endpoint: HIGGSFIELD_MCP_URL.to_string(),
                    })
                } else {
                    None
                }
            });
        Self {
            auth,
            api_base: "https://platform.higgsfield.ai".to_string(),
        }
    }

    pub fn with_api_key(key: impl Into<String>) -> Self {
        Self {
            auth: Some(HiggsfieldAuthMode::ByoApiKey(key.into())),
            api_base: "https://platform.higgsfield.ai".to_string(),
        }
    }

    pub fn with_mcp_oauth() -> Self {
        Self {
            auth: Some(HiggsfieldAuthMode::McpCliOAuth {
                endpoint: HIGGSFIELD_MCP_URL.to_string(),
            }),
            api_base: "https://platform.higgsfield.ai".to_string(),
        }
    }

    pub fn default_model_for_kind(kind: MediaKind) -> &'static str {
        match kind {
            MediaKind::CharacterConsistentImage => "soul-id",
            MediaKind::Video => "cinema-studio",
            _ => "soul-2.0",
        }
    }

    pub fn build_api_payload(&self, req: &MediaRequest) -> serde_json::Value {
        let model = req
            .model
            .as_deref()
            .unwrap_or_else(|| Self::default_model_for_kind(req.kind));
        let refs: Vec<String> = req
            .reference_images
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        json!({
            "model": model,
            "prompt": req.prompt,
            "width": req.width,
            "height": req.height,
            "seed": req.seed,
            "elements": refs,
        })
    }
}

#[async_trait]
impl MediaBackend for HiggsfieldBackend {
    fn name(&self) -> &'static str {
        "higgsfield"
    }

    fn tier(&self) -> StudioTier {
        StudioTier::PaidPro
    }

    fn supported_kinds(&self) -> &'static [MediaKind] {
        &[
            MediaKind::Image,
            MediaKind::CharacterConsistentImage,
            MediaKind::Video,
        ]
    }

    fn catalog(&self) -> &'static [StudioModelEntry] {
        HIGGSFIELD_CATALOG
    }

    async fn generate(&self, req: &MediaRequest) -> Result<MediaOutput, MediaBackendError> {
        if !self.supported_kinds().contains(&req.kind) {
            return Err(MediaBackendError::UnsupportedCapability {
                provider: self.name().into(),
                kind: req.kind,
            });
        }
        let Some(auth) = &self.auth else {
            return Err(MediaBackendError::AuthMissing {
                provider: self.name().into(),
                hint: format!(
                    "Run `/connect higgsfield` (BYO `HIGGSFIELD_API_KEY` or `{HIGGSFIELD_CLI_PACKAGE}` OAuth · {})",
                    higgsfield_referral_url()
                ),
            });
        };

        let model = req
            .model
            .clone()
            .unwrap_or_else(|| Self::default_model_for_kind(req.kind).to_string());

        match auth {
            HiggsfieldAuthMode::ByoApiKey(key) => {
                let client = reqwest::Client::builder()
                    .connect_timeout(Duration::from_secs(5))
                    .timeout(Duration::from_secs(60))
                    .build()
                    .map_err(|e| MediaBackendError::ProviderFailure(e.to_string()))?;
                let url = format!("{}/v1/generations", self.api_base.trim_end_matches('/'));
                let resp = client
                    .post(&url)
                    .bearer_auth(key)
                    .json(&self.build_api_payload(req))
                    .send()
                    .await
                    .map_err(|e| MediaBackendError::ProviderFailure(e.to_string()))?;
                let status = resp.status().as_u16();
                if status == 402 || status == 429 {
                    return Err(MediaBackendError::QuotaExhausted {
                        provider: self.name().into(),
                        status,
                        detail: "Higgsfield credits/rate limit exhausted".into(),
                    });
                }
                if status == 401 || status == 403 {
                    return Err(MediaBackendError::AuthMissing {
                        provider: self.name().into(),
                        hint: "Higgsfield API key rejected; re-run `/connect higgsfield`".into(),
                    });
                }
                if !resp.status().is_success() {
                    let body = resp.text().await.unwrap_or_default();
                    return Err(MediaBackendError::ProviderFailure(format!(
                        "HTTP {status}: {body}"
                    )));
                }
                let bytes = resp
                    .bytes()
                    .await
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
                    est_cost_usd: if req.kind == MediaKind::Video { 0.35 } else { 0.05 },
                    notes: "Generated via Higgsfield BYO API key".into(),
                })
            }
            HiggsfieldAuthMode::McpCliOAuth { endpoint } => {
                let Some(bin) = crate::runtime::find_in_path("higgsfield") else {
                    return Err(MediaBackendError::AuthMissing {
                        provider: self.name().into(),
                        hint: format!(
                            "Install `{HIGGSFIELD_CLI_PACKAGE}` or connect `{endpoint}` via `/connect higgsfield`"
                        ),
                    });
                };
                let out = tokio::process::Command::new(bin)
                    .args([
                        "generate",
                        "--model",
                        &model,
                        "--prompt",
                        &req.prompt,
                        "--out",
                        &req.output_path.to_string_lossy(),
                    ])
                    .output()
                    .await
                    .map_err(|e| MediaBackendError::ProviderFailure(e.to_string()))?;
                if !out.status.success() {
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    if stderr.contains("402") || stderr.contains("429") || stderr.contains("quota") {
                        return Err(MediaBackendError::QuotaExhausted {
                            provider: self.name().into(),
                            status: 429,
                            detail: stderr.trim().to_string(),
                        });
                    }
                    return Err(MediaBackendError::ProviderFailure(stderr.trim().to_string()));
                }
                Ok(MediaOutput {
                    path: req.output_path.clone(),
                    provider: self.name().into(),
                    model,
                    tier: StudioTier::PaidPro,
                    license: LicenseClass::CommercialSafe,
                    est_cost_usd: 0.0,
                    notes: format!("Generated via Higgsfield MCP/CLI OAuth ({endpoint})"),
                })
            }
        }
    }
}
