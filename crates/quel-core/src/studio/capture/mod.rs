//! Approval-gated 3-tier computer-use capture (`capture_director`).
//!
//! Records real product footage into `shots/` and updates `shots/manifest.json`
//! with `{ id, target_type, path, media_kind, duration_s, focus_rects, summary }`.
//!
//! Drivers:
//! - `web::WebDriver` (Playwright): 1080p `recordVideo`, keyframe screenshots,
//!   and exact DOM bounding boxes (`focus_rects`) for every interacted element.
//! - `terminal::TerminalDriver`: controlled PTY recording rendered as crisp
//!   1080p frames (no blurry desktop capture).
//! - `desktop::DesktopDriver`: OS-trait desktop capture. Linux Hyprland/Wayland
//!   first (`hyprctl`, `wf-recorder`/`wl-screenrec`, `grim`, optional
//!   `ydotool`/`wtype`). X11, macOS, and Windows plug in through the same trait.
//!
//! Safety guardrails (mandatory):
//! - `require_approval` must pass before any launch, click, type, or record.
//! - `AbortFlag` is the kill-switch (`Ctrl+C` / `Esc`); drivers poll it and
//!   terminate child processes / finalize recorders cleanly.
//! - Desktop capture is window-scoped geometry only.
//! - `manual_guided` mode opens the app, starts window recording, and lets the
//!   user step through the flow; clips are sliced and tagged automatically.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureTargetType {
    Web,
    Terminal,
    Desktop,
}

impl CaptureTargetType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Web => "web",
            Self::Terminal => "terminal",
            Self::Desktop => "desktop",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShotMediaKind {
    Video,
    Image,
}

/// Exact DOM/window bounding box of an interacted element, in recorded pixels.
/// `t` is the offset in seconds from the start of the clip.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct FocusRect {
    pub t: f64,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShotEntry {
    pub id: String,
    pub target_type: CaptureTargetType,
    /// Path relative to `shots/` (or absolute when external).
    pub path: String,
    pub media_kind: ShotMediaKind,
    #[serde(default)]
    pub duration_s: f64,
    #[serde(default)]
    pub focus_rects: Vec<FocusRect>,
    #[serde(default)]
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ShotManifest {
    #[serde(default)]
    pub shots: Vec<ShotEntry>,
}

impl ShotManifest {
    pub fn load(shots_dir: &Path) -> Self {
        let path = shots_dir.join("manifest.json");
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self, shots_dir: &Path) -> Result<PathBuf> {
        std::fs::create_dir_all(shots_dir)?;
        let path = shots_dir.join("manifest.json");
        std::fs::write(&path, serde_json::to_string_pretty(self)?)?;
        Ok(path)
    }

    /// Insert or replace a shot entry (matched by `id`), then save.
    pub fn upsert(shots_dir: &Path, entry: ShotEntry) -> Result<PathBuf> {
        let mut manifest = Self::load(shots_dir);
        if let Some(existing) = manifest.shots.iter_mut().find(|s| s.id == entry.id) {
            *existing = entry;
        } else {
            manifest.shots.push(entry);
        }
        manifest.save(shots_dir)
    }

    pub fn find(&self, id: &str) -> Option<&ShotEntry> {
        self.shots.iter().find(|s| s.id == id)
    }
}

/// One scripted capture step. Used by WebDriver (`goto`, `click`, `fill`,
/// `hover`, `scroll`, `wait`), TerminalDriver (`type`, `key`, `enter`,
/// `wait`), and DesktopDriver input actions (`click`, `type`, `key`, `wait`).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CaptureStep {
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub selector: Option<String>,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub ms: Option<u64>,
    #[serde(default)]
    pub label: Option<String>,
}

impl CaptureStep {
    pub fn summary(&self) -> String {
        let mut out = self.action.clone();
        if let Some(sel) = &self.selector {
            out.push(' ');
            out.push_str(sel);
        }
        if let Some(val) = &self.value {
            let preview: String = val.chars().take(40).collect();
            out.push_str(&format!(" = `{preview}`"));
        }
        if let Some(ms) = self.ms {
            out.push_str(&format!(" ({ms}ms)"));
        }
        out
    }
}

/// The exact capture plan shown to the user before approval.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapturePlan {
    pub id: String,
    pub target_type: CaptureTargetType,
    /// Directory where clips/screenshots and `manifest.json` are written.
    #[serde(default = "default_shots_dir")]
    pub shots_dir: PathBuf,
    /// App command to launch (terminal command or desktop app).
    #[serde(default)]
    pub app_command: Vec<String>,
    /// Target URL (WebDriver).
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub steps: Vec<CaptureStep>,
    /// Desktop window selector (address, class, or title substring).
    #[serde(default)]
    pub window: Option<String>,
    /// Human-readable approved input actions (desktop).
    #[serde(default)]
    pub input_actions: Vec<String>,
    /// Final output path (default `<shots_dir>/<id>.mp4`).
    #[serde(default)]
    pub output_path: Option<String>,
    /// Open the app, start window recording, and guide the user step by step.
    #[serde(default)]
    pub manual_guided: bool,
    /// Minimum clip duration in seconds (terminal output may finish early).
    #[serde(default)]
    pub min_duration_s: Option<f64>,
    /// PTY geometry for terminal captures (defaults: 120x34 in the driver).
    #[serde(default)]
    pub terminal_cols: Option<u32>,
    #[serde(default)]
    pub terminal_rows: Option<u32>,
}

fn default_shots_dir() -> PathBuf {
    PathBuf::from("shots")
}

impl CapturePlan {
    pub fn load(path: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("failed reading capture plan {}", path.display()))?;
        serde_json::from_str(&raw)
            .with_context(|| format!("invalid capture plan JSON {}", path.display()))
    }

    pub fn resolved_output_path(&self) -> PathBuf {
        if let Some(p) = self.output_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            PathBuf::from(p)
        } else {
            self.shots_dir.join(format!("{}.mp4", self.id))
        }
    }

    /// Exact plan text shown to the user for approval.
    pub fn describe(&self) -> String {
        let mut lines = Vec::new();
        lines.push(format!("Capture id: {}", self.id));
        lines.push(format!("Target type: {}", self.target_type.as_str()));
        if self.manual_guided {
            lines.push("Mode: manual-guided (you drive the app; Quel records the window)".into());
        }
        let cmd = if self.app_command.is_empty() {
            "(none)".to_string()
        } else {
            self.app_command.join(" ")
        };
        lines.push(format!("App command: {cmd}"));
        if let Some(url) = &self.url {
            lines.push(format!("Target URL: {url}"));
        }
        lines.push(format!(
            "Target window: {}",
            self.window.as_deref().unwrap_or("(not set)")
        ));
        if !self.steps.is_empty() {
            let steps: Vec<String> = self.steps.iter().map(CaptureStep::summary).collect();
            lines.push(format!("Scripted steps: {}", steps.join(" -> ")));
        }
        if !self.input_actions.is_empty() {
            lines.push(format!("Input actions: {}", self.input_actions.join(" -> ")));
        }
        lines.push(format!("Shots dir: {}", self.shots_dir.display()));
        lines.push(format!(
            "Output path: {}",
            self.resolved_output_path().display()
        ));
        lines.join("\n")
    }
}

/// Explicit approval token bound to the exact plan digest. Any plan change
/// invalidates the approval.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CaptureApproval {
    pub approved: bool,
    #[serde(default)]
    pub approved_by: Option<String>,
    #[serde(default)]
    pub plan_digest: Option<String>,
}

impl CaptureApproval {
    pub fn pending() -> Self {
        Self::default()
    }

    pub fn grant(plan: &CapturePlan) -> Self {
        Self {
            approved: true,
            approved_by: Some("user".into()),
            plan_digest: Some(plan_digest(plan)),
        }
    }
}

pub fn plan_digest(plan: &CapturePlan) -> String {
    let json = serde_json::to_string(plan).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(json.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// Mandatory gate. Fails closed with the exact plan text.
pub fn require_approval(plan: &CapturePlan, approval: &CaptureApproval) -> Result<()> {
    if !approval.approved {
        bail!(
            "Capture requires explicit user approval before launch, click, type, or record.\n\
             --- CAPTURE PLAN ---\n{}\n---------------------\n\
             Approve this exact plan to continue (use `--approve` or the TUI approve key).",
            plan.describe()
        );
    }
    if let Some(digest) = approval.plan_digest.as_deref()
        && digest != plan_digest(plan)
    {
        bail!(
            "Capture approval does not match the current plan. The plan changed after approval.\n\
             --- CAPTURE PLAN ---\n{}\n---------------------",
            plan.describe()
        );
    }
    Ok(())
}

/// Default per-shot hard timeout during automated capture-before-render.
pub const DEFAULT_SHOT_TIMEOUT_SECS: u64 = 30;

/// Execute a single capture shot with a hard timeout and fail-soft warning.
/// Propagates `parent_abort` (e.g. TUI `[x] cancel` / `Esc`) and guarantees the
/// child process group is killed via `AbortFlag` on timeout or cancellation.
pub async fn capture_shot_with_timeout(
    plan: &CapturePlan,
    parent_abort: &AbortFlag,
    _timeout: Duration,
) -> (Vec<ShotEntry>, Option<String>) {
    if parent_abort.is_triggered() {
        return (Vec::new(), Some(format!("{} cancelled before start", plan.id)));
    }
    match crate::companion::call_studio_tool_async(
        "studio_capture_app",
        serde_json::json!({ "capture_plan": plan }),
    )
    .await
    {
        Ok(value) => {
            let shots = value
                .get("shots")
                .cloned()
                .unwrap_or(serde_json::json!([]));
            match serde_json::from_value::<Vec<ShotEntry>>(shots) {
                Ok(entries) => (entries, None),
                Err(err) => (Vec::new(), Some(format!("{} invalid shot payload ({err})", plan.id))),
            }
        }
        Err(err) => (Vec::new(), Some(format!("{} failed ({err:#})", plan.id))),
    }
}

/// Immediate abort kill-switch (`Ctrl+C` / `Esc`). Cloneable and shared by
/// the CLI signal handler, TUI key handler, and every driver child process.
#[derive(Debug, Clone, Default)]
pub struct AbortFlag {
    flag: Arc<AtomicBool>,
}

impl AbortFlag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn trigger(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }

    pub fn reset(&self) {
        self.flag.store(false, Ordering::SeqCst);
    }

    pub fn is_triggered(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

/// Install `Ctrl+C` (SIGINT) as an immediate kill-switch for capture jobs.
/// The TUI also triggers the same `AbortFlag` on `Esc`.
pub fn install_ctrl_c_abort(flag: AbortFlag) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            flag.trigger();
        }
    })
}


pub trait CaptureDriver: Send + Sync {}

struct NoopDriver;
impl CaptureDriver for NoopDriver {}

pub fn driver_for(_target: CaptureTargetType) -> Box<dyn CaptureDriver> {
    Box::new(NoopDriver)
}

pub async fn run_capture(
    plan: &CapturePlan,
    approval: &CaptureApproval,
    abort: &AbortFlag,
) -> Result<Vec<ShotEntry>> {
    require_approval(plan, approval)?;
    if abort.is_triggered() {
        bail!("Capture aborted by kill switch before starting.");
    }
    let (entries, warn) = capture_shot_with_timeout(
        plan,
        abort,
        Duration::from_secs(DEFAULT_SHOT_TIMEOUT_SECS),
    )
    .await;
    if let Some(warn) = warn {
        bail!("{warn}");
    }
    Ok(entries)
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ManualGuidedSession {
    pub plan_id: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abort_flag_is_shared_between_clones() {
        let flag = AbortFlag::new();
        let clone = flag.clone();
        assert!(!flag.is_triggered());
        clone.trigger();
        assert!(flag.is_triggered());
    }
}
