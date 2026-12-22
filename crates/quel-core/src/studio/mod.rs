pub mod http_image;
pub mod svg_render;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImageGenProvider {
    PollinationsFluxFree,
    CloudflareFluxFree,
    LocalBrandSvg,
}

impl ImageGenProvider {
    pub const ALL: &'static [ImageGenProvider] = &[
        ImageGenProvider::PollinationsFluxFree,
        ImageGenProvider::CloudflareFluxFree,
        ImageGenProvider::LocalBrandSvg,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::PollinationsFluxFree => "Pollinations FLUX ($0 · No API Key!)",
            Self::CloudflareFluxFree => "Cloudflare Workers AI FLUX ($0 Free)",
            Self::LocalBrandSvg => "Local Brand SVG ($0 Offline · Pure Rust)",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::PollinationsFluxFree => "pollinations",
            Self::CloudflareFluxFree => "cloudflare_flux",
            Self::LocalBrandSvg => "local_svg",
        }
    }

    pub fn from_str_loose(s: &str) -> Option<Self> {
        let low = s.trim().to_lowercase();
        Self::ALL
            .iter()
            .copied()
            .find(|p| p.key() == low || p.label().eq_ignore_ascii_case(s.trim()))
    }

    pub fn next(self) -> Self {
        match self {
            Self::PollinationsFluxFree => Self::CloudflareFluxFree,
            Self::CloudflareFluxFree => Self::LocalBrandSvg,
            Self::LocalBrandSvg => Self::PollinationsFluxFree,
        }
    }
}

pub use http_image::{
    generate_cloudflare_flux_image_with_creds, generate_pollinations_flux_image,
};
pub use svg_render::{
    generate_local_brand_svg_image, generate_local_brand_svg_image_with_aspect,
    prompt_prefers_vector_template, render_svg_string_to_png,
};
