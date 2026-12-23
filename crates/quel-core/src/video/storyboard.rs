use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

fn default_aspect() -> String {
    "16:9".to_string()
}
fn default_fps() -> u32 {
    30
}

/// 3 video modes. `marketing` is the default: 45–75s, scenes 4–9s max.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum VideoMode {
    #[default]
    Marketing,
    Technical,
    Presenter,
}

impl VideoMode {
    pub const ALL: &'static [VideoMode] =
        &[VideoMode::Marketing, VideoMode::Technical, VideoMode::Presenter];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Marketing => "marketing",
            Self::Technical => "technical",
            Self::Presenter => "presenter",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Marketing => "Marketing",
            Self::Technical => "Technical",
            Self::Presenter => "Presenter",
        }
    }

    pub fn from_str_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "marketing" | "marketer" | "launch" => Some(Self::Marketing),
            "technical" | "tech" | "deep_dive" | "deep-dive" => Some(Self::Technical),
            "presenter" | "avatar" | "talking_head" | "talking-head" => Some(Self::Presenter),
            _ => None,
        }
    }

    /// Scene duration clamp (seconds). Marketing: 4–9s. Others: 3–12s.
    pub fn scene_duration_bounds(self, is_end_card: bool) -> (f64, f64) {
        match self {
            Self::Marketing => {
                if is_end_card {
                    (4.0, 8.0)
                } else {
                    (4.0, 9.0)
                }
            }
            Self::Technical => {
                if is_end_card {
                    (3.0, 8.0)
                } else {
                    (3.0, 12.0)
                }
            }
            Self::Presenter => {
                if is_end_card {
                    (3.0, 8.0)
                } else {
                    (3.0, 12.0)
                }
            }
        }
    }

    /// Marketing default total duration window.
    pub fn total_duration_bounds(self) -> (f64, f64) {
        match self {
            Self::Marketing => (45.0, 75.0),
            _ => (15.0, 180.0),
        }
    }

    /// Minimum fraction of product-grounded scenes.
    pub fn min_product_grounded_ratio(self) -> f64 {
        0.70
    }

    /// Maximum number of AI `editorial_art` scenes.
    pub fn editorial_art_cap(self) -> usize {
        match self {
            Self::Technical => 0,
            _ => 2,
        }
    }
}

/// Explicit visual routing for every timeline scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisualType {
    CapturedVideoZoom,
    CapturedUiZoom,
    LiveTuiMockup,
    ProductDiagram,
    MetricChart,
    EditorialArt,
}

impl VisualType {
    pub const ALL: &'static [VisualType] = &[
        VisualType::CapturedVideoZoom,
        VisualType::CapturedUiZoom,
        VisualType::LiveTuiMockup,
        VisualType::ProductDiagram,
        VisualType::MetricChart,
        VisualType::EditorialArt,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::CapturedVideoZoom => "captured_video_zoom",
            Self::CapturedUiZoom => "captured_ui_zoom",
            Self::LiveTuiMockup => "live_tui_mockup",
            Self::ProductDiagram => "product_diagram",
            Self::MetricChart => "metric_chart",
            Self::EditorialArt => "editorial_art",
        }
    }

    /// Grounded, product-specific visuals. AI editorial art is NOT grounded.
    pub fn is_product_grounded(self) -> bool {
        !matches!(self, Self::EditorialArt)
    }

    pub fn from_str_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "captured_video_zoom" | "video_zoom" | "captured_video" => Some(Self::CapturedVideoZoom),
            "captured_ui_zoom" | "ui_zoom" | "captured_ui" | "screenshot_zoom" => {
                Some(Self::CapturedUiZoom)
            }
            "live_tui_mockup" | "tui_mockup" | "live_mockup" => Some(Self::LiveTuiMockup),
            "product_diagram" | "diagram" | "architecture" => Some(Self::ProductDiagram),
            "metric_chart" | "chart" | "metrics" => Some(Self::MetricChart),
            "editorial_art" | "editorial" | "concept_art" => Some(Self::EditorialArt),
            _ => None,
        }
    }
}

/// Six rotating layouts. Two consecutive scenes must never share a layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash)]
#[serde(rename_all = "snake_case")]
pub enum SceneLayout {
    FullBleedHero,
    SplitFeature,
    SplitDiagram,
    CenteredUiShowcase,
    ThreeCardBento,
    MetricSpotlight,
    LiveTuiMockup,
    KineticCta,
}

impl SceneLayout {
    pub const ALL: &'static [SceneLayout] = &[
        SceneLayout::FullBleedHero,
        SceneLayout::SplitFeature,
        SceneLayout::SplitDiagram,
        SceneLayout::CenteredUiShowcase,
        SceneLayout::ThreeCardBento,
        SceneLayout::MetricSpotlight,
        SceneLayout::LiveTuiMockup,
        SceneLayout::KineticCta,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::FullBleedHero => "full_bleed_hero",
            Self::SplitFeature => "split_feature",
            Self::SplitDiagram => "split_diagram",
            Self::CenteredUiShowcase => "centered_ui_showcase",
            Self::ThreeCardBento => "three_card_bento",
            Self::MetricSpotlight => "metric_spotlight",
            Self::LiveTuiMockup => "live_tui_mockup",
            Self::KineticCta => "kinetic_cta",
        }
    }

    pub fn from_str_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "full_bleed_hero" | "full_bleed" | "hero" => Some(Self::FullBleedHero),
            "split_feature" | "split" => Some(Self::SplitFeature),
            "split_diagram" | "split-diagram" | "diagram_split" => Some(Self::SplitDiagram),
            "centered_ui_showcase" | "centered_ui" | "showcase" => Some(Self::CenteredUiShowcase),
            "three_card_bento" | "bento" | "three_card" => Some(Self::ThreeCardBento),
            "metric_spotlight" | "metric" | "spotlight" => Some(Self::MetricSpotlight),
            "live_tui_mockup" | "tui_mockup" | "live_tui" => Some(Self::LiveTuiMockup),
            "kinetic_cta" | "cta" | "end_card" => Some(Self::KineticCta),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PaletteOverride {
    pub background: Option<String>,
    pub surface: Option<String>,
    pub primary: Option<String>,
    pub muted: Option<String>,
    pub accent: Option<String>,
    pub accent_secondary: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Storyboard {
    #[serde(default)]
    pub project: Option<String>,
    pub title: String,
    pub archetype: String,
    #[serde(default = "default_aspect")]
    pub aspect_ratio: String,
    #[serde(default = "default_fps")]
    pub fps: u32,
    /// Output mode: marketing | technical | presenter. Default: marketing.
    #[serde(default)]
    pub mode: Option<VideoMode>,
    /// Optional brand name override.
    #[serde(default)]
    pub brand: Option<String>,
    /// Optional target URL used to ground product context (web_saas captures).
    #[serde(default)]
    pub target_url: Option<String>,
    /// Optional brand palette overrides (written into brand_kit.json).
    #[serde(default)]
    pub palette: Option<PaletteOverride>,
    /// Drop folder for captured clips/screenshots/voice clips. Default: `shots`.
    #[serde(default)]
    pub shots_dir: Option<String>,
    #[serde(default)]
    pub tts: TtsConfig,
    pub scenes: Vec<Scene>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TtsConfig {
    #[serde(default)]
    pub provider: TtsProvider,
    /// Voice id/name for API TTS.
    #[serde(default)]
    pub voice: Option<String>,
    /// Optional model override for API TTS.
    #[serde(default)]
    pub model: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TtsProvider {
    /// Use a local WAV (or mp3) per scene from `voice_wav` or the `shots/` drop folder.
    #[default]
    LocalWav,
    /// Synthesize narration locally on CPU (Kokoro-82M ONNX preferred, then
    /// Piper, then espeak-ng/flite/pico2wave fallbacks). Never calls cloud TTS.
    Local,
    OpenAi,
    ElevenLabs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SceneKind {
    #[default]
    Beat,
    Hook,
    Chapter,
    EndCard,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MetricInput {
    pub label: String,
    pub value: String,
    #[serde(default)]
    pub numeric: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene {
    pub id: String,
    #[serde(default)]
    pub kind: SceneKind,
    #[serde(default)]
    pub eyebrow: Option<String>,
    pub headline: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub points: Vec<String>,
    #[serde(default)]
    pub annotations: Vec<String>,
    #[serde(default)]
    pub cta: Option<String>,
    /// Show the `"Currently under development"` pill on CTA/cards.
    #[serde(default)]
    pub under_development: bool,
    /// Caption/voiceover text. Falls back to `voiceover` or `headline`.
    #[serde(default)]
    pub caption: Option<String>,
    #[serde(default)]
    pub voiceover: Option<String>,
    /// Local WAV/MP3 path relative to the storyboard file.
    #[serde(default)]
    pub voice_wav: Option<String>,
    #[serde(default)]
    pub media: Option<MediaSpec>,
    /// Explicit visual type. Auto-routed when absent.
    #[serde(default)]
    pub visual_type: Option<VisualType>,
    /// Explicit layout. Layout rotation is used when absent.
    #[serde(default)]
    pub layout: Option<SceneLayout>,
    /// Explicit shot id in `shots/manifest.json` (or scene id prefix match).
    #[serde(default)]
    pub shot_id: Option<String>,
    /// Explicit labels for diagrams/mockups from the storyboard (optional).
    #[serde(default)]
    pub features: Vec<String>,
    /// Real product metrics for `metric_chart` scenes. Falls back to product_context metrics.
    #[serde(default)]
    pub metrics: Vec<MetricInput>,
    /// Optional explicit scene duration in seconds. Overrides voice-derived
    /// pacing (still clamped to a sane 0.5–120s window).
    #[serde(default)]
    pub duration_sec: Option<f64>,
    /// Chart variant for metric scenes: `horizontal_bars` or `vertical_bars`
    /// (default). Rendered by the HTML scene renderer.
    #[serde(default)]
    pub chart_variant: Option<String>,
    /// Optional A-roll presenter clip/image path for presenter mode.
    #[serde(default)]
    pub presenter_media: Option<String>,
}

impl Scene {
    pub fn caption_text(&self) -> String {
        self.caption
            .as_deref()
            .or(self.voiceover.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(self.headline.trim())
            .to_string()
    }

    pub fn voice_text(&self) -> String {
        self.voiceover
            .as_deref()
            .or(self.caption.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(self.headline.trim())
            .to_string()
    }

    /// Caption text for rendering. On the opening hook card the hero title is
    /// never repeated verbatim in the caption bar.
    pub fn render_caption_text(&self) -> String {
        let base = self.caption_text();
        if self.kind == SceneKind::Hook && normalize_words(&base) == normalize_words(&self.headline) {
            if let Some(body) = self.body.as_deref().map(str::trim).filter(|s| !s.is_empty())
                && normalize_words(body) != normalize_words(&self.headline)
            {
                return body.to_string();
            }
            return String::new();
        }
        base
    }
}

pub fn normalize_words(text: &str) -> String {
    text.split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_ascii_lowercase()
        })
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MediaSpec {
    #[serde(default)]
    pub kind: MediaKind,
    pub prompt: Option<String>,
    /// Explicit file path relative to the storyboard file.
    pub path: Option<String>,
    /// Image provider key (for `image_prompt`), e.g. `cloudflare_workers_ai`, `gemini_nano_banana_3`.
    pub provider: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    /// Look for a captured clip/screenshot in `shots/` (by scene id/shot id).
    #[default]
    Auto,
    /// Render deterministic local SVG from the prompt/headline.
    LocalSvg,
    /// Generate a raster image through a BYOK image provider.
    ImagePrompt,
    File,
    Clip,
}

impl Storyboard {
    pub fn load(path: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("failed reading storyboard {}", path.display()))?;
        let board: Storyboard = serde_json::from_str(&raw)
            .with_context(|| format!("invalid storyboard JSON {}", path.display()))?;
        if board.scenes.is_empty() {
            bail!("storyboard {} has no scenes", path.display());
        }
        Ok(board)
    }

    pub fn base_dir(path: &Path) -> PathBuf {
        path.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))
    }

    /// Resolve the `shots/` drop folder: explicit `shots_dir` (relative to the
    /// storyboard), else `<storyboard dir>/shots`, else `<project>/shots`.
    pub fn shots_dir(&self, storyboard_base: &Path, project_dir: &Path) -> PathBuf {
        if let Some(custom) = self.shots_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let p = PathBuf::from(custom);
            if p.is_absolute() {
                return p;
            }
            let rel = storyboard_base.join(&p);
            if rel.is_dir() {
                return rel;
            }
            return project_dir.join(p);
        }
        let local = storyboard_base.join("shots");
        if local.is_dir() {
            return local;
        }
        project_dir.join("shots")
    }
}

/// Locate a dropped media file in `shots/` matching a scene id.
/// Matches `s01-hook.png`, `s01-hook-hero.mp4`, `s01-hook.*`, etc.
pub fn find_shot_for_scene(shots_dir: &Path, scene_id: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(shots_dir).ok()?;
    let mut matches: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase());
            let is_media = matches!(
                ext.as_deref(),
                Some("png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "mp4" | "mov" | "webm")
            );
            if !is_media {
                return false;
            }
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            stem == scene_id
                || stem.starts_with(&format!("{scene_id}-"))
                || stem.starts_with(&format!("{scene_id}_"))
        })
        .collect();
    matches.sort();
    matches.into_iter().next()
}

pub fn is_video_ext(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("mp4" | "mov" | "webm" | "mkv")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shot_lookup_matches_scene_id_prefix() {
        let tmp = std::env::temp_dir().join(format!("quel-shots-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("s02-proof.png"), b"x").unwrap();
        std::fs::write(tmp.join("s03-steps-demo.mp4"), b"x").unwrap();
        std::fs::write(tmp.join("s02-proof.wav"), b"x").unwrap();
        assert_eq!(
            find_shot_for_scene(&tmp, "s02-proof").unwrap().file_name().unwrap(),
            "s02-proof.png"
        );
        assert_eq!(
            find_shot_for_scene(&tmp, "s03-steps").unwrap().file_name().unwrap(),
            "s03-steps-demo.mp4"
        );
        assert!(is_video_ext(&tmp.join("s03-steps-demo.mp4")));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn modes_and_visual_types_round_trip() {
        for m in VideoMode::ALL {
            assert_eq!(VideoMode::from_str_loose(m.as_str()), Some(*m));
        }
        for v in VisualType::ALL {
            assert_eq!(VisualType::from_str_loose(v.as_str()), Some(*v));
        }
        for l in SceneLayout::ALL {
            assert_eq!(SceneLayout::from_str_loose(l.as_str()), Some(*l));
        }
        assert!(VisualType::CapturedVideoZoom.is_product_grounded());
        assert!(VisualType::LiveTuiMockup.is_product_grounded());
        assert!(!VisualType::EditorialArt.is_product_grounded());
        let (min, max) = VideoMode::Marketing.scene_duration_bounds(false);
        assert_eq!((min, max), (4.0, 9.0));
        assert_eq!(VideoMode::Marketing.total_duration_bounds(), (45.0, 75.0));
    }

    #[test]
    fn hook_caption_never_repeats_hero_title_verbatim() {
        // Scene has required fields; construct explicitly instead.
        let hook = Scene {
            id: "s1".into(),
            kind: SceneKind::Hook,
            eyebrow: None,
            headline: "Your studio, under control.".into(),
            body: Some("One clean pipeline for real product footage.".into()),
            points: vec![],
            annotations: vec![],
            cta: None,
            under_development: false,
            caption: Some("Your studio, under control.".into()),
            voiceover: None,
            voice_wav: None,
            media: None,
            visual_type: None,
            layout: None,
            shot_id: None,
            features: vec![],
            metrics: vec![],
            duration_sec: None,
            chart_variant: None,
            presenter_media: None,
        };
        assert_eq!(hook.render_caption_text(), "One clean pipeline for real product footage.");
        let mut no_body = hook.clone();
        no_body.body = None;
        assert_eq!(no_body.render_caption_text(), "");
    }
}
