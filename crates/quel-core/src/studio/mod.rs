pub mod capture;
pub mod mcp_client;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub use mcp_client::{
    QuelStudioClient, STUDIO_TOOL_GENERATE_IMAGE, STUDIO_TOOL_GENERATE_VIDEO,
    STUDIO_TOOL_LIST_VIDEO_MODES, STUDIO_TOOL_RUN_LAUNCH_PACK, VIDEO_MODE_IDS, call_studio_tool,
    call_studio_tool_async, discover_quel_studio, is_known_video_mode, mcp_connect_hint,
    resolve_video_mode_alias, run_launch_pack, setup_error, shutdown_shared_studio,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderEvent {
    StageStarted {
        stage: usize,
        total: usize,
        label: String,
    },
    StageProgress {
        stage: usize,
        detail: String,
        done: usize,
        total: usize,
    },
    StageCompleted {
        stage: usize,
        summary: String,
        elapsed_ms: u64,
    },
    StageFailed {
        stage: usize,
        error: String,
    },
    ToolStarted {
        name: String,
        detail: String,
    },
    ToolFinished {
        name: String,
        detail: String,
        ok: bool,
        elapsed_ms: u64,
    },
}

pub type RenderEventCallback = std::sync::Arc<dyn Fn(RenderEvent) + Send + Sync>;

/// Local hint only. The real editorial guard lives in quel-studio.
pub fn editorial_prompt_violation(_prompt: &str) -> Option<&'static str> {
    None
}

#[derive(Debug, Clone)]
pub struct NanoBananaResult {
    pub path: PathBuf,
    pub model: String,
    pub caption: Option<String>,
    pub bytes_written: usize,
    pub review: Option<StudioReview>,
}

/// Result of the built-in visual/text review pass. For vector templates it
/// checks layout bounds, text overlap, truncation, and prompt content coverage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioReview {
    pub template: String,
    pub width: u32,
    pub height: u32,
    pub passed: bool,
    pub attempts: u32,
    pub prompt_coverage: u8,
    pub checks: Vec<String>,
    pub warnings: Vec<String>,
}

/// Clean, pluggable image provider list. Every remote provider is BYOK and
/// fails with a clear setup error when its key is missing. There is no silent
/// fallback to any third-party provider.
///
/// Free/local:
/// - `LocalSvg` (offline resvg)
/// - `CloudflareWorkersAi` (BYOK free-tier account + token)
/// - `HuggingFaceInference` (BYOK HF token)
/// - `ManualShots` ($0 clipboard prompt bridge + `shots/` drop folder)
///
/// BYOK:
/// - `GeminiNanoBanana3` (`gemini-nano-banana-3`)
/// - `OpenAiGptImage` (`gpt-image-2.6`)
/// - `FalAi` (optional)
/// - `OpenRouterImage` (optional)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImageGenProvider {
    LocalSvg,
    CloudflareWorkersAi,
    HuggingFaceInference,
    GeminiNanoBanana3,
    OpenAiGptImage,
    FalAi,
    OpenRouterImage,
    ManualShots,
}

pub const GEMINI_NANO_BANANA_3_MODEL: &str = "gemini-nano-banana-3";
pub const OPENAI_GPT_IMAGE_MODEL: &str = "gpt-image-2.6";

impl ImageGenProvider {
    pub const ALL: &'static [ImageGenProvider] = &[
        ImageGenProvider::LocalSvg,
        ImageGenProvider::CloudflareWorkersAi,
        ImageGenProvider::HuggingFaceInference,
        ImageGenProvider::GeminiNanoBanana3,
        ImageGenProvider::OpenAiGptImage,
        ImageGenProvider::FalAi,
        ImageGenProvider::OpenRouterImage,
        ImageGenProvider::ManualShots,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CloudflareWorkersAi => {
                "Cloudflare Workers AI FLUX ($0 free · BYOK account + token)"
            }
            Self::HuggingFaceInference => "Hugging Face Inference FLUX (BYOK HF token)",
            Self::LocalSvg => "Local SVG ($0 offline · pure Rust resvg)",
            Self::GeminiNanoBanana3 => {
                "Google Nano Banana 3 (gemini-nano-banana-3 · BYOK Gemini key)"
            }
            Self::OpenAiGptImage => "OpenAI GPT Image (gpt-image-2.6 · BYOK OpenAI key)",
            Self::FalAi => "fal.ai FLUX (BYOK fal key)",
            Self::OpenRouterImage => "OpenRouter Image (BYOK OpenRouter key)",
            Self::ManualShots => "Manual Shots Drop ($0 · clipboard prompt + shots/ folder)",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::CloudflareWorkersAi => "cloudflare_workers_ai",
            Self::HuggingFaceInference => "huggingface_inference",
            Self::LocalSvg => "local_svg",
            Self::GeminiNanoBanana3 => "gemini_nano_banana_3",
            Self::OpenAiGptImage => "openai_gpt_image",
            Self::FalAi => "fal_ai",
            Self::OpenRouterImage => "openrouter_image",
            Self::ManualShots => "manual_shots",
        }
    }

    pub fn from_str_loose(s: &str) -> Option<Self> {
        let low = s.trim().to_lowercase();
        // Backwards-compatible aliases for saved settings and storyboards.
        let alias = match low.as_str() {
            "local_brand_svg" | "localbrandsvg" => Some(Self::LocalSvg),
            "cloudflare_flux" | "cloudflarefluxfree" => Some(Self::CloudflareWorkersAi),
            "huggingface_flux" | "huggingfaceflux" => Some(Self::HuggingFaceInference),
            "manual_web_pack" | "manualwebpack" => Some(Self::ManualShots),
            _ => None,
        };
        alias.or_else(|| {
            Self::ALL
                .iter()
                .copied()
                .find(|p| p.key() == low || p.label().eq_ignore_ascii_case(s.trim()))
        })
    }

    pub fn next(self) -> Self {
        let all = Self::ALL;
        let idx = all.iter().position(|p| *p == self).unwrap_or(0);
        all[(idx + 1) % all.len()]
    }

    /// Environment variables / keychain aliases this provider needs.
    pub fn required_credentials(self) -> &'static [&'static str] {
        match self {
            Self::LocalSvg | Self::ManualShots => &[],
            Self::CloudflareWorkersAi => &[
                "CLOUDFLARE_ACCOUNT_ID (keychain: cloudflare_account_id)",
                "CLOUDFLARE_API_TOKEN (keychain: cloudflare_api_token)",
            ],
            Self::HuggingFaceInference => {
                &["HUGGINGFACE_API_TOKEN or HF_TOKEN (keychain: hf_token)"]
            }
            Self::GeminiNanoBanana3 => {
                &["GEMINI_API_KEY or GOOGLE_API_KEY (keychain: gemini_api_key)"]
            }
            Self::OpenAiGptImage => &["OPENAI_API_KEY (keychain: openai_api_key)"],
            Self::FalAi => &["FAL_API_KEY (keychain: fal_api_key)"],
            Self::OpenRouterImage => &["OPENROUTER_API_KEY (keychain: openrouter_api_key)"],
        }
    }

    pub fn is_remote(self) -> bool {
        !matches!(self, Self::LocalSvg | Self::ManualShots)
    }
}

/// BYOK credentials for every image adapter. Missing values are errors, not
/// silent substitutions.
#[derive(Debug, Clone, Default)]
pub struct ImageCredentials {
    pub cloudflare_account_id: Option<String>,
    pub cloudflare_api_token: Option<String>,
    pub hf_token: Option<String>,
    pub gemini_api_key: Option<String>,
    pub openai_api_key: Option<String>,
    pub fal_api_key: Option<String>,
    pub openrouter_api_key: Option<String>,
}

fn env_nonempty(names: &[&str]) -> Option<String> {
    for name in names {
        if let Ok(v) = std::env::var(name) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

impl ImageCredentials {
    pub fn from_env() -> Self {
        Self {
            cloudflare_account_id: env_nonempty(&["CLOUDFLARE_ACCOUNT_ID", "CF_ACCOUNT_ID"]),
            cloudflare_api_token: env_nonempty(&["CLOUDFLARE_API_TOKEN", "CF_API_TOKEN"]),
            hf_token: env_nonempty(&[
                "HUGGINGFACE_API_TOKEN",
                "HF_TOKEN",
                "HUGGING_FACE_HUB_TOKEN",
            ]),
            gemini_api_key: env_nonempty(&["GEMINI_API_KEY", "GOOGLE_API_KEY"]),
            openai_api_key: env_nonempty(&["OPENAI_API_KEY"]),
            fal_api_key: env_nonempty(&["FAL_API_KEY", "FAL_KEY"]),
            openrouter_api_key: env_nonempty(&["OPENROUTER_API_KEY"]),
        }
    }

    pub fn overlay(&mut self, other: &ImageCredentials) {
        fn merge(dst: &mut Option<String>, src: &Option<String>) {
            if dst.as_deref().map(str::trim).unwrap_or("").is_empty()
                && let Some(v) = src.as_deref().map(str::trim)
                && !v.is_empty()
            {
                *dst = Some(v.to_string());
            }
        }
        merge(
            &mut self.cloudflare_account_id,
            &other.cloudflare_account_id,
        );
        merge(&mut self.cloudflare_api_token, &other.cloudflare_api_token);
        merge(&mut self.hf_token, &other.hf_token);
        merge(&mut self.gemini_api_key, &other.gemini_api_key);
        merge(&mut self.openai_api_key, &other.openai_api_key);
        merge(&mut self.fal_api_key, &other.fal_api_key);
        merge(&mut self.openrouter_api_key, &other.openrouter_api_key);
    }
}

/// Extra controls shared by remote image adapters.
#[derive(Debug, Clone, Default)]
pub struct ImageGenOptions {
    pub aspect_ratio: Option<String>,
    /// Transparent background (Gemini Nano Banana 3, OpenAI GPT Image).
    pub transparent_background: bool,
    /// Ask the provider for layered asset output (Nano Banana 3).
    pub layered: bool,
    /// Ask the provider for SVG output (Nano Banana 3; rasterized locally).
    pub svg_output: bool,
    /// Ask for a flare/sunburst light treatment (OpenAI GPT Image).
    pub flare_sunburst: bool,
    pub reference_images: Vec<PathBuf>,
    pub project_dir: Option<PathBuf>,
    /// Optional URL to open for the Manual Shots Drop fallback.
    pub web_pack_open_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ImageGenRequest {
    pub prompt: String,
    pub out_dir: PathBuf,
    /// Target pixel width (0 = derive from aspect ratio).
    pub width: u32,
    /// Target pixel height (0 = derive from aspect ratio).
    pub height: u32,
    pub options: ImageGenOptions,
}

impl ImageGenRequest {
    pub fn new(prompt: impl Into<String>, out_dir: impl Into<PathBuf>) -> Self {
        Self {
            prompt: prompt.into(),
            out_dir: out_dir.into(),
            width: 0,
            height: 0,
            options: ImageGenOptions::default(),
        }
    }

    pub fn dimensions(&self) -> (u32, u32) {
        if self.width > 0 && self.height > 0 {
            (self.width, self.height)
        } else {
            image_dimensions_for_aspect(self.options.aspect_ratio.as_deref())
        }
    }
}

/// Standard output sizes for the aspect hints used across Studio.
pub fn image_dimensions_for_aspect(aspect: Option<&str>) -> (u32, u32) {
    match aspect.map(str::trim) {
        Some("1:1") | Some("square") => (1024, 1024),
        Some("4:5") | Some("portrait") => (896, 1120),
        Some("9:16") | Some("vertical") => (720, 1280),
        Some("2:1") => (1280, 640),
        Some("3:2") => (1200, 800),
        Some("3:1") => (1536, 512),
        Some("4:3") => (1024, 768),
        Some("16:10") => (1280, 800),
        _ => (1280, 720),
    }
}

#[derive(Debug, Clone)]
pub struct MediaInboxImport {
    pub source: PathBuf,
    pub destination: PathBuf,
    pub is_clip: bool,
}

/// Watch `.quel/media_inbox` and move dropped files into `.quel/media/images`.
pub fn import_media_inbox(project_dir: &Path) -> Vec<MediaInboxImport> {
    let inbox = project_dir.join(".quel/media_inbox");
    let dest = project_dir.join(".quel/media/images");
    let Ok(entries) = std::fs::read_dir(&inbox) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let _ = std::fs::create_dir_all(&dest);
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name();
        let target = dest.join(&name);
        if std::fs::rename(&path, &target).is_ok() {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            out.push(MediaInboxImport {
                source: path,
                destination: target,
                is_clip: matches!(ext.as_str(), "mp4" | "webm" | "mov" | "mkv"),
            });
        }
    }
    out
}

/// `/imggen` is executed by quel-studio over MCP. This is only a local hint.
pub fn prompt_prefers_vector_template(prompt: &str) -> bool {
    let p = prompt.to_ascii_lowercase();
    p.contains("svg")
        || p.contains("vector")
        || p.contains("benchmark card")
        || p.contains("stat card")
}

pub async fn generate_image(
    provider: ImageGenProvider,
    req: &ImageGenRequest,
    creds: &ImageCredentials,
) -> Result<NanoBananaResult> {
    let _ = creds;
    let mut args = serde_json::json!({
        "prompt": req.prompt,
        "provider": provider.key(),
        "out_dir": req.out_dir.to_string_lossy(),
    });
    if req.width > 0 {
        args["width"] = serde_json::json!(req.width);
    }
    if req.height > 0 {
        args["height"] = serde_json::json!(req.height);
    }
    if let Some(aspect) = &req.options.aspect_ratio {
        args["aspect_ratio"] = serde_json::Value::String(aspect.clone());
    }
    let value =
        mcp_client::call_studio_tool_async(mcp_client::STUDIO_TOOL_GENERATE_IMAGE, args).await?;
    let path = value
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow::anyhow!("quel-studio image result missing path: {value}"))?;
    Ok(NanoBananaResult {
        path: PathBuf::from(path),
        model: value
            .get("model")
            .and_then(|v| v.as_str())
            .unwrap_or("quel-studio")
            .to_string(),
        caption: value
            .get("caption")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        bytes_written: value
            .get("bytes_written")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize,
        review: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_keys_round_trip_and_cycle() {
        for p in ImageGenProvider::ALL {
            assert_eq!(ImageGenProvider::from_str_loose(p.key()), Some(*p));
            assert_ne!(p.next(), *p);
        }
        assert_eq!(ImageGenProvider::ALL.len(), 8);
    }
}
