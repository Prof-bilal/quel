pub mod backend;
pub mod drivers;
pub mod gemini_image;
pub mod media_powers;
pub mod project;
pub mod providers;
pub mod router;
pub mod runner;
pub mod storyboard;
pub mod tts;

pub use project::{
    ExportArtifact, PositioningBrief, SafeZone, ShotKind, StoryboardShot, StudioBible,
    StudioProject, VisualAnchor, VoiceProfile, sanitize_segment, studio_project_root,
    validate_studio_path,
};
pub use runner::{
    CaptionBeat, HostStudioRunner, build_dual_export_ffmpeg_args, build_keyframe_ffmpeg_args,
    compile_karaoke_ass, format_ass_time, parse_vtt_to_beats,
};

pub use backend::{
    LicenseClass, MediaBackend, MediaBackendError, MediaKind, MediaOutput, MediaRequest,
    ResolutionPreset, StudioModelEntry, StudioTier,
};
pub use providers::{
    CLOUDFLARE_STUDIO_CATALOG, COLAB_STUDIO_CATALOG, CloudflareStudioBackend,
    ColabCliStudioBackend, DEFAULT_HIGGSFIELD_REFERRAL_URL, GEMINI_NANO_BANANA_3_ID,
    GEMINI_STUDIO_CATALOG, GeminiStudioBackend, HIGGSFIELD_CATALOG, HIGGSFIELD_CLI_PACKAGE,
    HIGGSFIELD_KEYCHAIN_ALIAS, HIGGSFIELD_MCP_URL, HiggsfieldAuthMode, HiggsfieldBackend,
    LOCAL_STUDIO_CATALOG, LocalStudioBackend, full_studio_catalog, higgsfield_referral_url,
};
pub use router::{
    CONDITIONAL_COMMERCIAL_PATTERNS, NON_COMMERCIAL_WEIGHT_TRAPS, StudioRouter,
    StudioRouterConfig, classify_model_license,
};

pub use drivers::{
    AGNES_IMAGE_20_FLASH, AGNES_IMAGE_21_FLASH, AgnesAiDriver, CLOUDFLARE_FREE_NEURONS_PER_DAY,
    CloudflareModel, CloudflareWorkersAiDriver, ColabGpuDriver, ColabGpuModel, ColabGpuTier,
    ColabJobSpec, CommercialModelDescriptor, EXCLUDED_MODEL_PATTERNS, FalAiDriver,
    GeminiBatchDriver, MediaDriverTier, OpenRouterStudioDriver, PaidApiProvider, ReplicateDriver,
    assert_commercial_safe_model,
};
pub use storyboard::{
    AssemblySpec, CharacterDna, CharacterLock, KeyframeConditioning, LockedShot, MotionClass,
    PipelineStage, ScenePlate, ShotRenderRoute, StoryboardManifest, VISION_AUDIT_PASS_THRESHOLD,
    VisionAuditVerdict, VisualBible, build_final_assembly_ffmpeg_args, build_ken_burns_ffmpeg_args,
    detect_optional_remotion_skill,
};

pub use gemini_image::{
    NanoBananaModel, NanoBananaResult, build_nano_banana_request_body,
    extract_image_from_gemini_response, generate_agnes_image_with_key,
    generate_cloudflare_flux_image, generate_cloudflare_flux_image_with_creds,
    generate_huggingface_flux_image, generate_huggingface_flux_image_with_token,
    generate_nano_banana_image, generate_pollinations_flux_image, resolve_gemini_api_key,
};

pub use media_powers::{
    AspectPreset, CreativePowerKind, ImageGenProvider, MediaCostEstimate, StoryboardScene,
    VideoCreatorPlan, VideoGenProvider, VideoStylePreset, build_creative_director_prompt,
    build_videocreator_plan, detect_video_style_preset, estimate_imagegen_cost,
    estimate_videogen_cost, render_local_imagegen_svg, scan_local_media_assets,
};
pub use tts::{TtsEngine, detect_best_tts_engine};

use serde::{Deserialize, Serialize};
use std::path::Path;

/// Ephemeral `/dev-studio` media generator (0.00 MiB idle RAM, strictly MIT/Apache-2.0 in Rust).
/// External `ffmpeg` is NEVER linked (strict LGPL/GPL subprocess boundary).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThumbnailSpec {
    pub title: String,
    pub subtitle: String,
    pub badge: String,
    pub width: u32,
    pub height: u32,
}

/// Generate a crisp Graphite Dark (#141518) + Warm Amber (#FFBD4E) SVG thumbnail or carousel slide
/// in pure Rust (zero external C/MPL-2.0 graphics crates linked).
pub fn generate_brand_svg(spec: &ThumbnailSpec) -> String {
    let title = xml_escape(&spec.title);
    let subtitle = xml_escape(&spec.subtitle);
    let badge = xml_escape(&spec.badge);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">
  <rect width="100%" height="100%" fill="#141518"/>
  <rect x="48" y="48" width="{iw}" height="{ih}" fill="#1C1E23" stroke="#2B2E36" stroke-width="2"/>
  <rect x="88" y="92" width="220" height="44" fill="#FFBD4E"/>
  <text x="108" y="122" font-family="monospace" font-size="24" font-weight="bold" fill="#141518">{badge}</text>
  <text x="88" y="260" font-family="monospace" font-size="56" font-weight="bold" fill="#E6E8EC">{title}</text>
  <text x="88" y="330" font-family="monospace" font-size="28" fill="#7C828E">{subtitle}</text>
</svg>"##,
        w = spec.width,
        h = spec.height,
        iw = spec.width.saturating_sub(96),
        ih = spec.height.saturating_sub(96),
    )
}

/// Build the exact external `ffmpeg` subprocess arguments for Instagram Reels / YouTube Shorts:
/// Enforces `-movflags +faststart` (`moov` atom at front), closed GOP, `yuv420p`, AAC 48 kHz.
pub fn build_reel_ffmpeg_args(input: &Path, output: &Path, use_vaapi: bool) -> Vec<String> {
    let mut args = vec!["-y".into()];
    if use_vaapi {
        args.extend([
            "-vaapi_device".into(),
            "/dev/dri/renderD128".into(),
            "-i".into(),
            input.to_string_lossy().into_owned(),
            "-vf".into(),
            "format=nv12,hwupload".into(),
            "-c:v".into(),
            "h264_vaapi".into(),
        ]);
    } else {
        args.extend([
            "-i".into(),
            input.to_string_lossy().into_owned(),
            "-c:v".into(),
            "libx264".into(),
            "-profile:v".into(),
            "high".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
        ]);
    }
    args.extend([
        "-r".into(),
        "30".into(),
        "-b:v".into(),
        "9M".into(),
        "-maxrate".into(),
        "10M".into(),
        "-bufsize".into(),
        "20M".into(),
        "-g".into(),
        "60".into(),
        "-keyint_min".into(),
        "60".into(),
        "-sc_threshold".into(),
        "0".into(),
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        "128k".into(),
        "-ar".into(),
        "48000".into(),
        "-ac".into(),
        "2".into(),
        "-movflags".into(),
        "+faststart".into(),
        output.to_string_lossy().into_owned(),
    ]);
    args
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_svg_and_faststart_ffmpeg_args() {
        let svg = generate_brand_svg(&ThumbnailSpec {
            title: "Quel TUI".into(),
            subtitle: "0.0% Idle CPU".into(),
            badge: "QUEL".into(),
            width: 1280,
            height: 720,
        });
        assert!(svg.contains("#141518"));
        assert!(svg.contains("#FFBD4E"));

        let args = build_reel_ffmpeg_args(Path::new("in.mp4"), Path::new("out.mp4"), false);
        assert!(args.contains(&"+faststart".to_string()));
        assert!(args.contains(&"yuv420p".to_string()));
    }
}
