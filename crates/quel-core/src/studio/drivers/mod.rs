pub mod cloudflare;
pub mod colab_gpu;
pub mod paid_api;

use anyhow::Result;
use serde::{Deserialize, Serialize};

pub use cloudflare::{CLOUDFLARE_FREE_NEURONS_PER_DAY, CloudflareModel, CloudflareWorkersAiDriver};
pub use colab_gpu::{ColabGpuDriver, ColabGpuModel, ColabGpuTier, ColabJobSpec};
pub use paid_api::{
    AGNES_IMAGE_20_FLASH, AGNES_IMAGE_21_FLASH, AgnesAiDriver, FalAiDriver, GeminiBatchDriver,
    OpenRouterStudioDriver, PaidApiProvider, ReplicateDriver,
};

/// Commercial-safety blocklist: strictly forbids non-commercial (NC) weights, geo-restricted
/// video weights, InsightFace-NC face adapters, and ToS-violating browser DOM scrapers.
pub const EXCLUDED_MODEL_PATTERNS: &[&str] = &[
    "flux.1-dev",
    "flux-1-dev",
    "flux.2-dev",
    "flux-2-dev",
    "flux.2-klein-9b",
    "flux-2-klein-9b",
    "pulid",
    "instantid",
    "ip-adapter-faceid",
    "insightface",
    "f5-tts",
    "xtts-v2",
    "xtts_v2",
    "sonic",
    "hunyuanvideo-1.5",
    "hunyuanvideo",
    "gemini.google.com",
    "chatgpt.com",
    "dom-scraper",
];

/// Fail-closed commercial license & ToS guard invoked before any `/dev-studio` generation.
pub fn assert_commercial_safe_model(model_or_endpoint: &str) -> Result<()> {
    let lower = model_or_endpoint.to_lowercase();
    for forbidden in EXCLUDED_MODEL_PATTERNS {
        if lower.contains(forbidden) {
            anyhow::bail!(
                "Blocked non-commercial / excluded model or scraper `{model_or_endpoint}` (matched policy rule `{forbidden}`)"
            );
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaDriverTier {
    FreeEdgeCloudflare,
    ByoColabGpu,
    OfficialPaidApi,
}

#[derive(Debug, Clone, Copy)]
pub struct CommercialModelDescriptor {
    pub id: &'static str,
    pub display_name: &'static str,
    pub license: &'static str,
    pub tier: MediaDriverTier,
    pub vram_note: &'static str,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commercial_guard_blocks_all_excluded_nc_models_and_scrapers() {
        let forbidden = [
            "black-forest-labs/FLUX.1-dev",
            "black-forest-labs/FLUX.2-dev",
            "black-forest-labs/FLUX.2-klein-9B",
            "PuLID-Flux",
            "InstantID",
            "IP-Adapter-FaceID",
            "F5-TTS",
            "XTTS-v2",
            "Sonic",
            "HunyuanVideo-1.5",
            "https://gemini.google.com/app",
            "https://chatgpt.com/backend-api",
        ];
        for bad in forbidden {
            assert!(
                assert_commercial_safe_model(bad).is_err(),
                "must reject `{bad}`"
            );
        }

        let allowed = [
            "@cf/black-forest-labs/flux-1-schnell",
            "@cf/black-forest-labs/flux-2-klein-4b",
            "black-forest-labs/FLUX.2-klein-4B",
            "Z-Image-Turbo",
            "OmniGen2",
            "Qwen-Image-Edit-2511",
            "Wan-AI/Wan2.1-T2V-1.3B",
            "Wan-AI/Wan2.2-TI2V-5B",
            "LTX-2.5",
            "Qwen3-TTS",
            "Kokoro-82M",
            "MuseTalk-1.5",
            "LatentSync-1.6",
            "EchoMimicV2",
            "gemini-nano-banana-3",
        ];
        for ok in allowed {
            assert!(
                assert_commercial_safe_model(ok).is_ok(),
                "must allow commercial-safe `{ok}`"
            );
        }
    }
}
