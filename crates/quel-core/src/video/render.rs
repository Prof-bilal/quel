use crate::studio::ImageCredentials;
use crate::video::storyboard::VideoMode;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderStage {
    Storyboard,
    CaptureMedia,
    Voiceover,
    Timeline,
    Capture,
    Encode,
}

impl RenderStage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Storyboard => "Ground product & storyboard",
            Self::CaptureMedia => "Resolve captured screens / CLI clips",
            Self::Voiceover => "Synthesize local voiceover & word timings",
            Self::Timeline => "Route visuals, layouts & phrase captions",
            Self::Capture => "Render frames & Playwright overlap QA",
            Self::Encode => "Encode 1080p MP4",
        }
    }
}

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
pub type RenderProgress = std::sync::Arc<dyn Fn(RenderStage, String) + Send + Sync>;
pub const SCENE_TAIL_PAD_SEC: f64 = 0.35;

#[derive(Clone, Default)]
pub struct RenderOptions {
    pub project_dir: PathBuf,
    pub out_dir: Option<PathBuf>,
    pub embed_subtitles: bool,
    pub keep_frames: bool,
    pub image_credentials: ImageCredentials,
    pub mode: Option<VideoMode>,
    pub shots_dir: Option<PathBuf>,
    pub target_url: Option<String>,
    pub capture_fps: Option<u32>,
    pub on_progress: Option<RenderEventCallback>,
    pub grain: bool,
    pub blueprint_id: Option<String>,
    pub style_kit: Option<String>,
    pub mascot_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RenderReport {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub output_mp4: String,
    #[serde(default)]
    pub output: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BrandKit {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RenderScene {
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RenderTimeline {
    pub title: String,
}

pub async fn render_storyboard(
    storyboard_path: &Path,
    options: RenderOptions,
) -> Result<RenderReport> {
    render_storyboard_with_progress(storyboard_path, options, None).await
}

pub async fn render_storyboard_with_progress(
    storyboard_path: &Path,
    options: RenderOptions,
    progress: Option<RenderProgress>,
) -> Result<RenderReport> {
    if let Some(cb) = &progress {
        cb(RenderStage::Encode, "quel-studio MCP render".into());
    }
    if let Some(cb) = &options.on_progress {
        cb(RenderEvent::StageStarted {
            stage: 1,
            total: 6,
            label: "quel-studio MCP".into(),
        });
    }
    let mut args = serde_json::json!({
        "storyboard": storyboard_path,
        "project_dir": options.project_dir,
        "out_dir": options.out_dir.clone().unwrap_or_else(|| options.project_dir.join(".quel/media/videos")),
        "mode": options.blueprint_id.clone().unwrap_or_else(|| "x-launch".into()),
    });
    if let Some(style) = options.style_kit {
        args["style_kit"] = serde_json::Value::String(style);
    }
    if let Some(mascot) = options.mascot_path {
        args["mascot_path"] = serde_json::Value::String(mascot.display().to_string());
    }
    let value = crate::companion::call_studio_tool_async("studio_render_video", args)
        .await
        .context("quel-studio studio_render_video")?;
    if let Some(cb) = &options.on_progress {
        cb(RenderEvent::StageCompleted {
            stage: 6,
            summary: "MCP render finished".into(),
            elapsed_ms: 0,
        });
    }
    let output = value
        .get("output")
        .and_then(|v| v.as_str())
        .or_else(|| {
            value
                .get("report")
                .and_then(|r| r.get("output_mp4"))
                .and_then(|v| v.as_str())
        })
        .unwrap_or("")
        .to_string();
    Ok(RenderReport {
        output_mp4: output.clone(),
        output: Some(output),
        mode: options
            .blueprint_id
            .unwrap_or_default(),
        title: storyboard_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("video")
            .to_string(),
    })
}
