use crate::clipboard;
use crate::pool_tracker::PoolTracker;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use quel_core::*;
use quel_mux::Osc7501State;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

static MODEL_SYNC_REQUEST_SEQ: AtomicU64 = AtomicU64::new(1);

/// Monotonic request number shared by TUI-initiated and backend-initiated model syncs.
pub fn next_model_sync_request_id() -> u64 {
    MODEL_SYNC_REQUEST_SEQ.fetch_add(1, Ordering::SeqCst)
}

mod chat;
mod commands;
mod delegation;
mod input;
mod preview;
mod wizard;
pub use preview::PreviewServer;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseTextSelection {
    pub start_col: u16,
    pub start_row: u16,
    pub end_col: u16,
    pub end_row: u16,
    /// Document scroll offset (`scroll_y`) when drag started and at current drag end.
    pub start_scroll: u16,
    pub end_scroll: u16,
    /// `-1` while holding at top edge (auto-scroll up), `+1` at bottom edge, `0` inside pane.
    pub edge_scroll_dir: i8,
    pub dragging: bool,
}

impl MouseTextSelection {
    /// Return normalized `(start, end)` in viewport reading order `(row, col)`.
    pub fn normalized(&self) -> ((u16, u16), (u16, u16)) {
        let a = (self.start_row, self.start_col);
        let b = (self.end_row, self.end_col);
        if a <= b { (a, b) } else { (b, a) }
    }

    /// Return normalized `(start, end)` in wrapped-document coordinates `(doc_line, col)`
    /// relative to `main_y`.
    pub fn normalized_doc(&self, main_y: u16) -> ((usize, u16), (usize, u16)) {
        let a = (
            self.start_scroll as usize + self.start_row.saturating_sub(main_y) as usize,
            self.start_col,
        );
        let b = (
            self.end_scroll as usize + self.end_row.saturating_sub(main_y) as usize,
            self.end_col,
        );
        if a <= b { (a, b) } else { (b, a) }
    }

    pub fn is_non_empty(&self) -> bool {
        self.start_scroll != self.end_scroll
            || self.start_row != self.end_row
            || self.start_col != self.end_col
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandPaletteAction {
    OpenModal(Screen),
    SwitchBot(String),
    ToggleSidebar,
    TogglePermissionMode,
    NewThread,
}

#[derive(Debug, Clone)]
pub struct CommandPaletteItem {
    pub label: String,
    pub hint: String,
    pub action: CommandPaletteAction,
}

fn fuzzy_subsequence(query: &str, text: &str) -> bool {
    let mut chars = text.chars();
    query.chars().all(|q| chars.any(|c| c == q))
}

/// Guided quick form in `/providers` to add a custom API provider or agent CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomAddKind {
    ApiProvider,
    AgentCli,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomAddStep {
    Kind,
    Id,
    Target,
    Key,
}

#[derive(Debug, Clone)]
pub struct CustomAddForm {
    pub kind: CustomAddKind,
    pub step: CustomAddStep,
    pub id: String,
    pub target: String,
    pub format: quel_core::CustomApiFormat,
    pub key: String,
    pub error: Option<String>,
}

impl CustomAddForm {
    pub fn step_label(&self) -> &'static str {
        match self.step {
            CustomAddStep::Kind => "choose type",
            CustomAddStep::Id => "ID",
            CustomAddStep::Target => {
                if self.kind == CustomAddKind::ApiProvider {
                    "base URL"
                } else {
                    "binary"
                }
            }
            CustomAddStep::Key => "API key",
        }
    }

    pub fn new() -> Self {
        Self {
            kind: CustomAddKind::ApiProvider,
            step: CustomAddStep::Kind,
            id: String::new(),
            target: String::new(),
            format: quel_core::CustomApiFormat::OpenAiCompat,
            key: String::new(),
            error: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProviderAuthPrompt {
    pub provider: CloudProviderId,
    pub masked_input: String,
    pub secondary_input: String,
    pub editing_secondary: bool,
    pub headless_pkce_verifier: Option<String>,
    pub status_line: String,
}

#[derive(Debug, Clone)]
pub struct AgentLoginPrompt {
    pub agent: String,
    pub label: String,
    pub auth_url: Option<String>,
    pub user_code: Option<String>,
    pub input: String,
    pub input_hint: String,
    pub paste_code: bool,
    pub status_line: String,
    pub opened_browser: bool,
    pub done: bool,
    pub ok: bool,
}

#[derive(Debug, Clone)]
pub struct DelegationOrigin {
    pub from_thread_id: String,
    pub delegation_id: String,
    pub from_handle: String,
    pub to_handle: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioJobKind {
    Video,
    Image,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioStepStatus {
    Pending,
    Active,
    Done,
    Failed,
}

#[derive(Debug, Clone)]
pub struct StudioTodoStep {
    pub label: String,
    pub status: StudioStepStatus,
    pub detail: Option<String>,
    pub elapsed_ms: Option<u64>,
    pub done_count: usize,
    pub total_count: usize,
}

#[derive(Debug, Clone)]
pub struct ActiveStudioJob {
    pub kind: StudioJobKind,
    pub title: String,
    pub thread_id: String,
    pub msg_idx: usize,
    pub started_at: std::time::Instant,
    pub steps: Vec<StudioTodoStep>,
    pub scenes: Vec<(String, StudioStepStatus)>,
    pub tool_calls: Vec<ToolCallRecord>,
    pub output_path: Option<String>,
    pub finished: bool,
    pub ok: bool,
}

impl ActiveStudioJob {
    pub fn new_video(thread_id: String, msg_idx: usize, title: impl Into<String>) -> Self {
        let labels = [
            "Grounding",
            "Director Plan",
            "Capture",
            "Voiceover",
            "Render & QA",
            "Encode",
        ];
        Self {
            kind: StudioJobKind::Video,
            title: title.into(),
            thread_id,
            msg_idx,
            started_at: std::time::Instant::now(),
            steps: labels
                .into_iter()
                .map(|l| StudioTodoStep {
                    label: l.to_string(),
                    status: StudioStepStatus::Pending,
                    detail: None,
                    elapsed_ms: None,
                    done_count: 0,
                    total_count: 0,
                })
                .collect(),
            scenes: Vec::new(),
            tool_calls: Vec::new(),
            output_path: None,
            finished: false,
            ok: false,
        }
    }

    pub fn new_image(thread_id: String, msg_idx: usize, provider_label: &str) -> Self {
        let labels = [
            "Load brand kit".to_string(),
            "Validate prompt & cliché guard".to_string(),
            format!("Generate via {provider_label}"),
            "Save & inspect dimensions".to_string(),
        ];
        Self {
            kind: StudioJobKind::Image,
            title: provider_label.to_string(),
            thread_id,
            msg_idx,
            started_at: std::time::Instant::now(),
            steps: labels
                .into_iter()
                .map(|l| StudioTodoStep {
                    label: l,
                    status: StudioStepStatus::Pending,
                    detail: None,
                    elapsed_ms: None,
                    done_count: 0,
                    total_count: 0,
                })
                .collect(),
            scenes: Vec::new(),
            tool_calls: Vec::new(),
            output_path: None,
            finished: false,
            ok: false,
        }
    }

    pub fn apply_event(&mut self, event: &quel_core::RenderEvent) {
        match event {
            quel_core::RenderEvent::StageStarted { stage, label, .. } => {
                if let Some(step) = self.steps.get_mut(stage.saturating_sub(1)) {
                    step.status = StudioStepStatus::Active;
                    if !label.is_empty() {
                        step.label = label.clone();
                    }
                }
            }
            quel_core::RenderEvent::StageProgress {
                stage,
                detail,
                done,
                total,
            } => {
                if let Some(step) = self.steps.get_mut(stage.saturating_sub(1)) {
                    step.status = StudioStepStatus::Active;
                    step.detail = Some(detail.clone());
                    step.done_count = *done;
                    step.total_count = *total;
                }
                // Update horizontal scene strip on voiceover/media stages.
                if *total > 0 && (*stage == 2 || *stage == 3) {
                    if self.scenes.len() < *total {
                        for i in self.scenes.len()..*total {
                            self.scenes
                                .push((format!("S{}", i + 1), StudioStepStatus::Pending));
                        }
                    }
                    let idx = done.saturating_sub(1);
                    for (i, (_, st)) in self.scenes.iter_mut().enumerate() {
                        if i < idx {
                            *st = StudioStepStatus::Done;
                        } else if i == idx {
                            *st = StudioStepStatus::Active;
                        }
                    }
                }
            }
            quel_core::RenderEvent::StageCompleted {
                stage,
                summary,
                elapsed_ms,
            } => {
                if let Some(step) = self.steps.get_mut(stage.saturating_sub(1)) {
                    step.status = StudioStepStatus::Done;
                    step.detail = Some(summary.clone());
                    step.elapsed_ms = Some(*elapsed_ms);
                }
                if *stage == 3 {
                    for (_, st) in &mut self.scenes {
                        *st = StudioStepStatus::Done;
                    }
                }
            }
            quel_core::RenderEvent::StageFailed { stage, error } => {
                if let Some(step) = self.steps.get_mut(stage.saturating_sub(1)) {
                    step.status = StudioStepStatus::Failed;
                    step.detail = Some(error.clone());
                }
                self.finished = true;
                self.ok = false;
            }
            quel_core::RenderEvent::ToolStarted { name, detail } => {
                self.tool_calls.push(ToolCallRecord {
                    name: name.clone(),
                    summary: detail.clone(),
                    ok: None,
                    duration_ms: None,
                });
            }
            quel_core::RenderEvent::ToolFinished {
                name,
                detail,
                ok,
                elapsed_ms,
            } => {
                if let Some(tc) = self
                    .tool_calls
                    .iter_mut()
                    .rev()
                    .find(|t| t.ok.is_none() && t.name == *name)
                {
                    tc.summary = detail.clone();
                    tc.ok = Some(*ok);
                    tc.duration_ms = Some(*elapsed_ms);
                } else {
                    self.tool_calls.push(ToolCallRecord {
                        name: name.clone(),
                        summary: detail.clone(),
                        ok: Some(*ok),
                        duration_ms: Some(*elapsed_ms),
                    });
                }
            }
        }
    }

    pub fn active_stage_index(&self) -> usize {
        if let Some(idx) = self
            .steps
            .iter()
            .position(|s| s.status == StudioStepStatus::Active)
        {
            return idx + 1;
        }
        let done = self
            .steps
            .iter()
            .filter(|s| s.status == StudioStepStatus::Done)
            .count();
        done.min(self.steps.len()).max(1)
    }

    pub fn completion_pct(&self) -> u8 {
        if self.steps.is_empty() {
            return 0;
        }
        let done = self
            .steps
            .iter()
            .filter(|s| s.status == StudioStepStatus::Done)
            .count() as f64;
        let partial: f64 = self
            .steps
            .iter()
            .filter(|s| s.status == StudioStepStatus::Active && s.total_count > 0)
            .map(|s| (s.done_count as f64 / s.total_count as f64).clamp(0.0, 1.0))
            .sum();
        (((done + partial) / self.steps.len() as f64) * 100.0).round() as u8
    }

    #[allow(dead_code)]
    pub fn render_markdown(&self, spinner: &str) -> String {
        self.render_markdown_in_workspace(spinner, None)
    }

    pub fn render_markdown_in_workspace(
        &self,
        spinner: &str,
        workspace_root: Option<&std::path::Path>,
    ) -> String {
        let heading = match self.kind {
            StudioJobKind::Video => format!("**Video Pipeline** · `{}`", self.title),
            StudioJobKind::Image => format!("**Image Pipeline** · `{}`", self.title),
        };
        let mut lines = vec![heading];
        for (idx, step) in self.steps.iter().enumerate() {
            let glyph = match step.status {
                StudioStepStatus::Done => "✓",
                StudioStepStatus::Active => spinner,
                StudioStepStatus::Pending => "○",
                StudioStepStatus::Failed => "✗",
            };
            let timing = step
                .elapsed_ms
                .map(|ms| format!(" ({:.1}s)", ms as f64 / 1000.0))
                .unwrap_or_default();
            let detail = step
                .detail
                .as_deref()
                .filter(|d| !d.trim().is_empty())
                .map(|d| format!(" · {}", sanitize_footer_paths(d)))
                .unwrap_or_default();
            lines.push(format!(
                "{glyph} {}. {}{timing}{detail}",
                idx + 1,
                step.label
            ));
        }
        if let Some(out) = &self.output_path {
            let openable = format_openable_output_path(out, workspace_root);
            lines.push(format!("\nOutput: `{openable}` · `[o]` open output"));
        }
        lines.join("\n")
    }
}

/// Return a real openable path (workspace-relative when inside `workspace_root`,
/// otherwise the exact full path). Never middle-truncates to `~/…/file`.
pub fn format_openable_output_path(path: &str, workspace_root: Option<&std::path::Path>) -> String {
    let trimmed = path.trim();
    if let Some(root) = workspace_root
        && let Ok(rel) = std::path::Path::new(trimmed).strip_prefix(root)
    {
        let rel_str = rel.to_string_lossy();
        if !rel_str.is_empty() {
            return rel_str.into_owned();
        }
    }
    trimmed.to_string()
}

/// Strip raw `/home/<user>/...` prefixes from user-facing footer/timeline text.
pub fn sanitize_footer_paths(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(pos) = rest.find("/home/") {
        out.push_str(&rest[..pos]);
        let after_home = &rest[pos + "/home/".len()..];
        let seg_end = after_home
            .find(|c: char| c.is_whitespace() || c == ')' || c == ']' || c == ',')
            .unwrap_or(after_home.len());
        let path_tail = &after_home[..seg_end];
        if let Some((_user, inner)) = path_tail.split_once('/') {
            out.push_str("~/");
            out.push_str(inner);
        } else {
            out.push('~');
        }
        rest = &after_home[seg_end..];
    }
    out.push_str(rest);
    out
}

/// Width-aware single-line footer ticker with zero `/home/` path leaks.
pub fn format_studio_footer_ticker(
    job: &ActiveStudioJob,
    spinner: &str,
    max_width: usize,
) -> String {
    let kind = match job.kind {
        StudioJobKind::Video => "Video",
        StudioJobKind::Image => "Image",
    };
    let stage = job.active_stage_index();
    let total = job.steps.len().max(1);
    let step = &job.steps[stage.saturating_sub(1).min(total - 1)];
    let short_label = match job.kind {
        StudioJobKind::Video => match stage {
            1 => "Ground storyboard",
            2 => "Capture clips",
            3 => "Local voiceover",
            4 => "Route & captions",
            5 => "Render & QA",
            _ => "Encode MP4",
        },
        StudioJobKind::Image => match stage {
            1 => "Load brand kit",
            2 => "Validate prompt",
            3 => "Generating",
            _ => "Save & inspect",
        },
    };
    let count_suffix = if step.total_count > 0 {
        format!(" ({}/{})", step.done_count, step.total_count)
    } else if job.kind == StudioJobKind::Image && stage == 3 {
        format!(" via {}", job.title)
    } else {
        String::new()
    };
    let secs = job.started_at.elapsed().as_secs();
    let clock = format!("{:02}:{:02}", secs / 60, secs % 60);
    let tail = match job.kind {
        StudioJobKind::Video => " · [t] tools · /dev-studio",
        StudioJobKind::Image => " · [t] tools",
    };
    let full = sanitize_footer_paths(&format!(
        "{spinner} {kind} [{stage}/{total}] {short_label}{count_suffix} · {clock}{tail}"
    ));
    let display_width = unicode_width::UnicodeWidthStr::width(full.as_str());
    if max_width == 0 || display_width <= max_width {
        return full;
    }
    if max_width <= 1 {
        return "…".to_string();
    }
    let budget = max_width - 1;
    let mut used = 0usize;
    let mut clipped = String::new();
    for ch in full.chars() {
        let w = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + w > budget {
            break;
        }
        clipped.push(ch);
        used += w;
    }
    clipped.push('…');
    clipped
}

/// Live activity phase for an in-flight turn. Display priority is derived in
/// `ui::phase1::live_phase_label` (Warden approval, tool, writing, reasoning,
/// starting/waiting, thinking). This field tracks states that cannot be inferred
/// from buffers alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LiveRunPhase {
    Queued,
    #[default]
    Starting,
    LaunchingWarden,
    WaitingForModel,
    Thinking,
    Reasoning,
    Writing,
    Tool,
    AwaitingWardenApproval,
}

#[derive(Debug, Clone)]
pub struct ThreadRunState {
    pub thread_id: String,
    pub bot_handle: String,
    pub placeholder_idx: Option<usize>,
    pub spinner_tick: usize,
    pub started_at: std::time::Instant,
    pub runtime_label: String,
    pub phase: LiveRunPhase,
    pub queued_position: Option<usize>,
    pub queued_reason: Option<String>,
    pub thinking_buffer: String,
    pub stream_buffer: String,
    pub tool_calls: Vec<ToolCallRecord>,
    pub tool_started_at: Vec<std::time::Instant>,
    pub delegation_origin: Option<DelegationOrigin>,
    pub is_kickoff: bool,
    /// Backend turn id + token of the run (set by `bind_turn`) so cancel/failure can be targeted per turn.
    pub turn_id: u64,
    pub cancel: Option<CancellationToken>,
    /// Original prepared turn request so Warden egress-block inline cards can retry cleanly.
    pub retry_request: Option<(Box<PendingExecutionApproval>, PermissionMode)>,
    /// Interactive question captured from a headless CLI `question` / `AskUserQuestion` tool call.
    pub captured_ask_card: Option<AskQuestionCard>,
    /// Observational status for an external provider tool that has already started executing.
    /// Never represents a pre-execution approval gate.
    pub observational_tool: Option<ObservationalToolNotice>,
}

impl ThreadRunState {
    pub fn bind_turn(mut self, turn_id: u64, cancel: CancellationToken) -> Self {
        self.turn_id = turn_id;
        self.cancel = Some(cancel);
        self
    }

    pub fn with_retry(mut self, req: PendingExecutionApproval, mode: PermissionMode) -> Self {
        self.retry_request = Some((Box::new(req), mode));
        self
    }

    pub fn with_target(
        mut self,
        thread_id: impl Into<String>,
        bot_handle: impl Into<String>,
        placeholder_idx: Option<usize>,
    ) -> Self {
        self.thread_id = thread_id.into();
        self.bot_handle = bot_handle.into();
        self.placeholder_idx = placeholder_idx;
        self
    }

    pub fn with_phase(mut self, phase: LiveRunPhase) -> Self {
        self.phase = phase;
        self
    }

    pub fn note_spawned(&mut self) {
        if matches!(
            self.phase,
            LiveRunPhase::Starting | LiveRunPhase::LaunchingWarden
        ) {
            self.phase = LiveRunPhase::WaitingForModel;
        }
    }

    pub fn set_activity_phase(&mut self, next: LiveRunPhase) {
        if self.phase != LiveRunPhase::AwaitingWardenApproval {
            self.phase = next;
        }
    }

    pub fn refresh_phase(&mut self) {
        if self.phase == LiveRunPhase::AwaitingWardenApproval {
            return;
        }
        if self.tool_calls.iter().any(|tc| tc.ok.is_none()) {
            self.phase = LiveRunPhase::Tool;
        } else if !self.stream_buffer.trim().is_empty() {
            self.phase = LiveRunPhase::Writing;
        } else if !self.thinking_buffer.trim().is_empty() {
            self.phase = LiveRunPhase::Reasoning;
        } else if matches!(
            self.phase,
            LiveRunPhase::Starting | LiveRunPhase::LaunchingWarden | LiveRunPhase::WaitingForModel
        ) {
            // Keep pre-token phases until the first thinking/stream/tool event.
        } else {
            self.phase = LiveRunPhase::Thinking;
        }
    }

    pub fn new(
        runtime_label: String,
        delegation_origin: Option<DelegationOrigin>,
        is_kickoff: bool,
    ) -> Self {
        Self {
            thread_id: String::new(),
            bot_handle: String::new(),
            placeholder_idx: None,
            spinner_tick: 0,
            started_at: std::time::Instant::now(),
            runtime_label,
            phase: LiveRunPhase::Starting,
            queued_position: None,
            queued_reason: None,
            thinking_buffer: String::new(),
            stream_buffer: String::new(),
            tool_calls: Vec::new(),
            tool_started_at: Vec::new(),
            delegation_origin,
            is_kickoff,
            turn_id: 0,
            cancel: None,
            retry_request: None,
            captured_ask_card: None,
            observational_tool: None,
        }
    }
}

/// Live observational status for a provider tool that is already executing inside Warden.
/// Displayed as status-only with optional `[Esc] Stop` — never as an actionable Approve/Reject gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservationalToolNotice {
    pub tool_name: String,
    pub summary: String,
    pub state: quel_core::ApprovalExecutionState,
    pub supports_cancel: bool,
}

#[derive(Debug, Clone)]
pub struct CachedMessageRender {
    pub body_len: usize,
    pub body_hash: u64,
    pub thinking_expanded: bool,
    pub tools_len: usize,
    pub duration_ms: Option<u64>,
    pub width: u16,
    pub lines: Vec<ratatui::text::Line<'static>>,
    pub wrapped_height: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingQuickSpawn {
    pub handle: String,
    pub prompt: String,
    pub thread_id: String,
}

/// Isolated `/thread btw` overlay. Q&A stays off the parent chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BtwCard {
    pub question: String,
    pub answer: String,
    pub parent_thread_id: String,
    pub btw_thread_id: String,
}

#[derive(Debug, Clone)]
pub enum PendingActionKind {
    /// Reserved for genuinely pre-execution-gated Quel-controlled file edits.
    #[allow(dead_code)]
    FileEdit { path: String, diff_preview: String },
    /// Reserved for genuinely pre-execution-gated Quel-controlled shell commands
    /// (never constructed from observational provider `ToolStarted` events).
    #[allow(dead_code)]
    ShellCommand { command: String },
    CreatePrivilegedBot {
        bot: Box<Bot>,
        warden_yaml: String,
        access_tag: String,
    },
    WardenEgressBlocked {
        host: String,
        runtime: String,
        project_key: String,
        retry_request: Option<(Box<PendingExecutionApproval>, PermissionMode)>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BoardTab {
    #[default]
    NeedsYou,
    Active,
    DraftsQueue,
    Done,
}

impl BoardTab {
    pub const ALL: [BoardTab; 4] = [
        BoardTab::NeedsYou,
        BoardTab::Active,
        BoardTab::DraftsQueue,
        BoardTab::Done,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::NeedsYou => "Needs You",
            Self::Active => "Active",
            Self::DraftsQueue => "Drafts & Queue",
            Self::Done => "Done",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::NeedsYou => Self::Active,
            Self::Active => Self::DraftsQueue,
            Self::DraftsQueue => Self::Done,
            Self::Done => Self::NeedsYou,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Self::NeedsYou => Self::Done,
            Self::Active => Self::NeedsYou,
            Self::DraftsQueue => Self::Active,
            Self::Done => Self::DraftsQueue,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardItemKind {
    WardenApproval,
    MissionNeedsYou,
    MergeReview,
    Running,
    Draft,
    Queued,
    Done,
}

#[derive(Debug, Clone)]
pub struct BoardItem {
    pub id: String,
    pub title: String,
    pub detail: String,
    pub thread_id: String,
    pub bot_handle: String,
    pub kind: BoardItemKind,
    pub task_id: Option<String>,
    pub diff_stat: String,
    pub test_badge: String,
}

#[derive(Debug, Clone)]
pub struct PendingActionApproval {
    pub thread_id: String,
    pub bot_handle: String,
    pub kind: PendingActionKind,
    /// Enforcement state of this card. Only `ApprovalExecutionState::PendingApproval`
    /// may be enqueued as an actionable execution gate.
    pub state: quel_core::ApprovalExecutionState,
    /// 0-based highlighted option in the 3-choice inline approval card.
    pub selected: usize,
}

fn pending_actions_match(a: &PendingActionApproval, b: &PendingActionApproval) -> bool {
    if a.thread_id != b.thread_id {
        return false;
    }
    match (&a.kind, &b.kind) {
        (
            PendingActionKind::ShellCommand { command: left },
            PendingActionKind::ShellCommand { command: right },
        ) => left == right,
        (
            PendingActionKind::FileEdit { path: left, .. },
            PendingActionKind::FileEdit { path: right, .. },
        ) => left == right,
        (
            PendingActionKind::WardenEgressBlocked { host: left, .. },
            PendingActionKind::WardenEgressBlocked { host: right, .. },
        ) => left == right,
        (
            PendingActionKind::CreatePrivilegedBot { bot: left, .. },
            PendingActionKind::CreatePrivilegedBot { bot: right, .. },
        ) => left.handle == right.handle,
        _ => false,
    }
}

pub fn is_dangerous_command(cmd: &str) -> bool {
    let trimmed = cmd.trim();
    if trimmed.contains("&&")
        || trimmed.contains("||")
        || trimmed.contains(';')
        || trimmed.contains('|')
        || trimmed.contains("$(")
        || trimmed.contains('`')
    {
        return true;
    }
    let first = trimmed.split_whitespace().next().unwrap_or("");
    let bin = std::path::Path::new(first)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(first);
    matches!(
        bin,
        "rm" | "rmdir"
            | "sudo"
            | "su"
            | "dd"
            | "mkfs"
            | "fdisk"
            | "chmod"
            | "chown"
            | "shutdown"
            | "reboot"
            | "kill"
            | "pkill"
            | "killall"
    )
}

/// Extract a scoped command prefix (e.g. `cargo test --workspace` -> `cargo test`, `ls -la` -> `ls`)
/// for session allowlisting. Returns `None` for dangerous/chained commands so they are never wildcard-unlocked.
pub fn command_prefix_for_allowlist(cmd: &str) -> Option<String> {
    if is_dangerous_command(cmd) {
        return None;
    }
    quel_core::safe_command_prefix(cmd)
}

pub fn risk_card_for_pending(card: &PendingActionApproval) -> ApprovalRiskCard {
    match &card.kind {
        PendingActionKind::ShellCommand { command } => {
            let cmd = if command.trim().is_empty() {
                "<shell command>"
            } else {
                command.as_str()
            };
            ApprovalRiskCard::from_exec(&card.bot_handle, cmd)
        }
        PendingActionKind::WardenEgressBlocked { host, .. } => {
            ApprovalRiskCard::from_egress(&card.bot_handle, host)
        }
        PendingActionKind::FileEdit { path, .. } => {
            let p = if path.trim().is_empty() {
                "<workspace file>"
            } else {
                path.as_str()
            };
            ApprovalRiskCard::from_write(&card.bot_handle, p, 1)
        }
        PendingActionKind::CreatePrivilegedBot { bot, .. } => ApprovalRiskCard {
            bot_handle: card.bot_handle.clone(),
            action_summary: format!(
                "{} wants to create privileged bot {}",
                card.bot_handle, bot.handle
            ),
            blocked_reason: "Creating a bot with extra powers needs your approval".into(),
            blast_radius: BlastRadius::System,
        },
    }
}

fn live_phase_board_label(run: &ThreadRunState) -> String {
    match run.phase {
        LiveRunPhase::Queued => match (run.queued_position, run.queued_reason.as_deref()) {
            (Some(pos), Some(reason)) => format!("Queued #{pos} ({reason})"),
            (Some(pos), None) => format!("Queued #{pos}"),
            (None, Some(reason)) => format!("Queued ({reason})"),
            (None, None) => "Queued".into(),
        },
        LiveRunPhase::Thinking | LiveRunPhase::Reasoning | LiveRunPhase::WaitingForModel => {
            "Thinking".into()
        }
        LiveRunPhase::Writing | LiveRunPhase::Tool => "Editing".into(),
        LiveRunPhase::AwaitingWardenApproval => "Waiting Warden approval".into(),
        LiveRunPhase::LaunchingWarden | LiveRunPhase::Starting => "Starting".into(),
    }
}

#[derive(Debug, Clone)]
pub struct PendingExecutionApproval {
    pub thread_id: String,
    pub bot_handle: String,
    pub runtime: String,
    pub model: String,
    pub effort: String,
    pub cwd: std::path::PathBuf,
    pub system_prompt: String,
    pub user_prompt: String,
    pub original_text: String,
    pub delegation_origin: Option<DelegationOrigin>,
    pub is_kickoff: bool,
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum BackendDispatch {
    ChatTurn {
        turn_id: u64,
        cancel: CancellationToken,
        thread_id: String,
        bot_handle: String,
        runtime: String,
        model: String,
        effort: String,
        /// Bot worktree: always the spawned CLI's `current_dir`.
        worktree: std::path::PathBuf,
        /// Per-bot least-privilege policy (`WardenPolicySpec::for_bot`).
        warden_policy: WardenPolicySpec,
        /// Explicit user opt-in (`--allow-unsandboxed`) to run on the host when warden is unavailable.
        allow_unsandboxed: bool,
        sandbox_network_mode: SandboxNetworkMode,
        permission_mode: PermissionMode,
        system_prompt: String,
        user_prompt: String,
        /// Saved CLI session ID for Turn 2+ (`--session` for opencode, `--resume` for claude).
        resume_session: Option<String>,
    },
    /// Abort the running job of `thread_id` (drops the child process; `kill_on_drop` + group kill).
    CancelTurn {
        thread_id: String,
    },
    SyncModels {
        provider: String,
        request_id: u64,
    },
    SyncAllModels {
        requests: Vec<(String, u64)>,
    },
    DiscoverTailscale,
    StartMcpOAuth {
        server_id: String,
        endpoint_url: Option<String>,
        cancel: CancellationToken,
    },
    TestRemoteBoxWarden {
        box_id: String,
        ssh_target: String,
        key_path: Option<String>,
    },
    EnsureQuelSshKey,
    SaveSecret {
        alias: String,
        value: String,
    },
    GenerateImage {
        turn_id: u64,
        cancel: CancellationToken,
        thread_id: String,
        prompt: String,
        provider: ImageGenProvider,
        out_dir: std::path::PathBuf,
        project_dir: std::path::PathBuf,
        reference_images: Vec<std::path::PathBuf>,
        aspect_ratio: Option<String>,
    },
    StartOpenRouterPkce {
        cancel: CancellationToken,
    },
    CompleteHeadlessOpenRouter {
        code: String,
        verifier: String,
    },
    ValidateAndSaveProviderKey {
        provider: CloudProviderId,
        secret: String,
        secondary: Option<String>,
        cancel: CancellationToken,
    },
    StartAgentLogin {
        agent: String,
        cancel: CancellationToken,
    },
    SubmitAgentLogin {
        agent: String,
        input: String,
    },
    CancelAgentLogin {
        agent: String,
    },
    DetectWranglerAccountId,
    ProbeCloudKeyStatuses,
    ReadClipboard {
        attach_dir: std::path::PathBuf,
        try_image: bool,
    },
    /// Run an already-approved computer-use capture plan (approval is granted in the
    /// TUI only after the user reviews the exact plan and presses `y`/`m`).
    RunCapture {
        plan: quel_core::CapturePlan,
        approval: quel_core::CaptureApproval,
        abort: quel_core::AbortFlag,
    },
    /// List video modes through quel-studio `list_video_modes`.
    ListVideoModes {
        thread_id: String,
    },
    /// Render through quel-studio `generate_video` (spawned lazily).
    GenerateVideo {
        mode: String,
        prompt: Option<String>,
        storyboard: Option<std::path::PathBuf>,
        project_dir: std::path::PathBuf,
        out_dir: std::path::PathBuf,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposerPopupKind {
    Slash,
    AtTrigger,
    Skill,
    Provider,
    Model,
    Effort,
}

#[derive(Debug, Clone)]
pub struct PopupOption {
    pub value: String,
    pub hint: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusPane {
    Sidebar,
    Main,
    Composer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SidebarNode {
    Section {
        id: &'static str,
        label: &'static str,
    },
    Project {
        name: String,
    },
    Bot {
        handle: String,
        pool: PoolState,
    },
    Playground {
        session_id: String,
        title: String,
        alive: bool,
        unread: bool,
    },
}

/// Visible marker appended to a partial reply when the user cancels a running turn.
pub const CANCELLED_TAG: &str = "⏹ Cancelled by user";

fn tag_cancelled(last: &mut ChatMessage) {
    if last.body.trim().is_empty()
        || (last.body.starts_with("(running ") && last.body.ends_with("...)"))
    {
        last.body = CANCELLED_TAG.into();
    } else if !last.body.trim_end().ends_with(CANCELLED_TAG) {
        last.body.push_str("\n\n");
        last.body.push_str(CANCELLED_TAG);
    }
}

pub const FOOTER_TIPS: &[&str] = &[
    "Tip: Shift+Tab switches permission mode · Ctrl+V pastes screenshots · @bot joins mid-chat · /thread new to branch",
    "Tip: Press t in chat to expand/collapse Thinking & tool pills · y copies · c copies code",
    "Tip: Shift+Enter / Alt+Enter inserts a newline · Enter sends · /clear resets thread",
    "Tip: /connect for VPS & MCP · /lab for ModelCheck A/B · /help for all shortcuts",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposerAttachment {
    pub label: String,
    pub path: std::path::PathBuf,
}

#[derive(Debug, Clone)]
pub struct StudioImageEntry {
    pub path: std::path::PathBuf,
    pub name: String,
    pub bytes: u64,
    pub modified: std::time::SystemTime,
}

impl StudioImageEntry {
    pub fn ext(&self) -> String {
        self.path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default()
    }

    pub fn is_video(&self) -> bool {
        matches!(self.ext().as_str(), "mp4" | "webm" | "mov")
    }

    pub fn is_clip(&self) -> bool {
        self.name.contains("clips/") || self.name.starts_with("clips")
    }

    pub fn is_image(&self) -> bool {
        matches!(
            self.ext().as_str(),
            "png" | "jpg" | "jpeg" | "webp" | "svg" | "gif"
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StudioMediaFilter {
    #[default]
    FinalVideos,
    Images,
    Clips,
    All,
}

impl StudioMediaFilter {
    pub const ALL: [StudioMediaFilter; 4] = [
        StudioMediaFilter::FinalVideos,
        StudioMediaFilter::Images,
        StudioMediaFilter::Clips,
        StudioMediaFilter::All,
    ];

    pub fn label(self) -> &'static str {
        match self {
            StudioMediaFilter::FinalVideos => "Final Videos",
            StudioMediaFilter::Images => "Images",
            StudioMediaFilter::Clips => "Clips",
            StudioMediaFilter::All => "All",
        }
    }

    pub fn next(self) -> Self {
        match self {
            StudioMediaFilter::FinalVideos => StudioMediaFilter::Images,
            StudioMediaFilter::Images => StudioMediaFilter::Clips,
            StudioMediaFilter::Clips => StudioMediaFilter::All,
            StudioMediaFilter::All => StudioMediaFilter::FinalVideos,
        }
    }

    pub fn matches(self, entry: &StudioImageEntry) -> bool {
        match self {
            StudioMediaFilter::FinalVideos => entry.is_video() && !entry.is_clip(),
            StudioMediaFilter::Images => entry.is_image(),
            StudioMediaFilter::Clips => entry.is_clip(),
            StudioMediaFilter::All => true,
        }
    }
}

fn collect_studio_images(
    dir: &std::path::Path,
    root: &std::path::Path,
    depth: u8,
    out: &mut Vec<StudioImageEntry>,
) {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                collect_studio_images(&path, root, depth - 1, out);
            }
            continue;
        }
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(
            ext.as_str(),
            "png" | "jpg" | "jpeg" | "webp" | "svg" | "gif" | "mp4" | "webm" | "mov"
        ) {
            continue;
        }
        let name = path
            .strip_prefix(root)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| entry.file_name().to_string_lossy().to_string());
        let meta = entry.metadata().ok();
        let bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let modified = meta
            .and_then(|m| m.modified().ok())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        out.push(StudioImageEntry {
            path,
            name,
            bytes,
            modified,
        });
    }
}

/// In-flight `/videogen` job, used only for live activity labels.
#[derive(Debug, Clone)]
pub struct PendingVideoPlan {
    pub thread_id: String,
    pub mode_id: String,
    pub attempt: u8,
    /// Short text shown as the user bubble.
    pub display_text: String,
}

#[derive(Debug, Clone)]
pub struct MissionInterviewState {
    pub goal: String,
    pub step_idx: usize,
    pub answers: Vec<String>,
    pub questions: Vec<(String, Vec<crate::ui::subagents::QuickPickOption>)>,
}

impl MissionInterviewState {
    pub fn new(goal: String) -> Self {
        use crate::ui::subagents::QuickPickOption;
        Self {
            goal,
            step_idx: 0,
            answers: Vec::new(),
            questions: vec![
                (
                    "Primary user outcome?".into(),
                    vec![
                        QuickPickOption {
                            label: "Smallest working MVP with real tests".into(),
                            recommended: true,
                        },
                        QuickPickOption {
                            label: "Hardened production-ready slice".into(),
                            recommended: false,
                        },
                        QuickPickOption {
                            label: "Prototype to validate the idea".into(),
                            recommended: false,
                        },
                    ],
                ),
                (
                    "Main non-goal to pin?".into(),
                    vec![
                        QuickPickOption {
                            label: "No unrequested refactors or extra dependencies".into(),
                            recommended: true,
                        },
                        QuickPickOption {
                            label: "No cloud telemetry or external auth".into(),
                            recommended: false,
                        },
                        QuickPickOption {
                            label: "No UI redesign outside target screen".into(),
                            recommended: false,
                        },
                    ],
                ),
                (
                    "Verification bar?".into(),
                    vec![
                        QuickPickOption {
                            label: "Unit tests + real CLI/PTY black-box check".into(),
                            recommended: true,
                        },
                        QuickPickOption {
                            label: "Unit tests only (fast local check)".into(),
                            recommended: false,
                        },
                        QuickPickOption {
                            label: "Full E2E + diff audit before /merge".into(),
                            recommended: false,
                        },
                    ],
                ),
            ],
        }
    }

    pub fn current_quick_pick(&self) -> Option<crate::ui::subagents::QuickPickState> {
        let (question, options) = self.questions.get(self.step_idx)?;
        Some(crate::ui::subagents::QuickPickState {
            step: (self.step_idx + 1) as u8,
            total: self.questions.len() as u8,
            question: question.clone(),
            options: options.clone(),
            allow_other: true,
            typing_other: false,
        })
    }
}

/// Chat output density mode toggled via `/density cards|compact`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardDensity {
    Cards,
    Compact,
}

/// State for the Right Diff Side Panel (slides open in place of the right `THREADS` sidebar).
#[derive(Debug, Clone)]
pub struct DiffSidePanelState {
    pub worktree: std::path::PathBuf,
    pub snapshot_ref: String,
    pub files: Vec<quel_core::ChangedFileStat>,
    pub selected_file_idx: usize,
    pub hunks: Vec<quel_core::DiffHunk>,
    pub scroll_y: u16,
}

impl DiffSidePanelState {
    pub fn reload_selected_hunks(&mut self) {
        self.scroll_y = 0;
        if let Some(f) = self.files.get(self.selected_file_idx) {
            self.hunks =
                quel_core::load_file_diff_hunks(&self.worktree, &self.snapshot_ref, &f.path);
        } else {
            self.hunks.clear();
        }
    }
}

/// State for the Right MCP Data Inspector Side Panel.
#[derive(Debug, Clone)]
pub struct McpInspectorState {
    pub cards: Vec<quel_core::McpCollectedCard>,
    pub selected_card_idx: usize,
    pub show_raw_json: bool,
    pub scroll_y: u16,
}

/// Unified Right Side Panel slot (replaces `THREADS` when inspecting diffs or MCP collected data).
#[derive(Debug, Clone)]
pub enum RightSidePanel {
    Diff(DiffSidePanelState),
    McpInspector(McpInspectorState),
}

pub struct App {
    pub state: QuelState,
    pub focus: FocusPane,
    pub should_quit: bool,

    // Sidebar tree state
    pub sidebar_cursor: usize,
    pub collapsed_sections: Vec<&'static str>,

    // Composer & inline popup state (/, $, @provider, @model, @effort)
    pub composer_lines: Vec<String>,
    pub composer_row: usize,
    pub composer_attachments: Vec<ComposerAttachment>,
    pub attachment_seq: usize,
    pub attachment_chip_rects: std::cell::RefCell<Vec<ratatui::layout::Rect>>,
    pub tip_index: usize,
    pub slash_popup_open: bool,
    pub popup_kind: ComposerPopupKind,
    pub slash_selected: usize,
    pub slash_explicitly_selected: bool,
    pub pending_destructive_command: Option<String>,
    pub pending_quick_spawn: Option<PendingQuickSpawn>,

    // Active chat bot / project / provider / model / effort controls
    pub active_project_idx: usize,
    pub active_bot: Option<String>,
    pub active_provider: String,
    pub active_model: String,
    pub active_effort: String,
    pub permission_mode: PermissionMode,
    pub sandbox_network_mode: SandboxNetworkMode,
    pub pending_action_approval: Option<PendingActionApproval>,
    pub pending_action_queue: std::collections::VecDeque<PendingActionApproval>,
    pub pending_egress_queue: std::collections::VecDeque<PendingActionApproval>,
    /// Per-thread Warden allowlists. Never written into global or workspace policy.
    pub thread_allowlists: std::collections::HashMap<String, ThreadApprovalAllowlist>,
    pub approval_diff_open: bool,
    pub approval_diff_scroll: u16,
    /// `Some` while the user is typing an optional 1-line reject reason.
    pub approval_reject_reason: Option<String>,
    pub last_rejection_for_bot: Option<(String, String)>,
    pub board_tab: BoardTab,
    pub board_cursor: usize,
    pub board_diff_open: bool,
    pub board_preview: Option<quel_core::orchestrator::mission::RacePreview>,
    pub board_diff_scroll: u16,
    pub workspace_warden_allow_hosts: std::collections::HashMap<(String, String), Vec<String>>,
    pub synced_models: std::collections::HashMap<String, Vec<String>>,
    /// Concise model-sync warning per provider, shown in `/providers`.
    pub model_sync_warnings: std::collections::HashMap<String, String>,
    /// Concise source counts per provider, shown in `/providers`.
    pub model_sync_summaries: std::collections::HashMap<String, String>,
    /// Latest applied sync request number per provider; older replies are ignored.
    pub model_sync_last_applied: std::collections::HashMap<String, u64>,
    /// Guided `[a] Add Custom Provider / CLI` form state.
    pub custom_add_form: Option<CustomAddForm>,
    pub sidebar_open: bool,
    /// Right THREADS column; shown when open and the terminal is at least 118 cols.
    pub threads_sidebar_open: bool,
    /// Bottom-right ABILITIES mini-strip badges for the current turn.
    pub active_abilities: Vec<crate::ui::subagents::ActiveAbilityBadge>,
    /// Optional collapsible SUB-AGENTS dock anchored above the input divider.
    pub subagent_dock: Option<crate::ui::subagents::SubAgentDockState>,
    /// Whether keyboard navigation is currently focused inside the SUB-AGENTS dock.
    pub subagent_dock_focused: bool,
    /// Optional inline 1/2/3/4 Quick-Pick card for `/mission` & `brainstorm`.
    pub quick_pick: Option<crate::ui::subagents::QuickPickState>,
    /// Latest selection emitted by the Quick-Pick card for downstream phases to consume.
    pub last_quick_pick_event: Option<crate::ui::subagents::QuickPickSelection>,
    /// Active mode-less `/mission` interview state driving `quick_pick` -> `.quel/mission.md`.
    pub mission_interview: Option<MissionInterviewState>,
    /// Lightweight read-only peer mode toggled by `/unsure [topic|off]`.
    pub unsure_mode: bool,
    /// Pending `reflector.rs` heal patch waiting for `[y/n]` confirmation.
    pub pending_heal_patch: Option<quel_core::abilities::LessonPatch>,
    /// Prompt cache hit percentage displayed in the top status bar (`—` when `None`).
    pub cache_hit_pct: Option<u8>,
    /// Live session token/cost counters & hard BudgetGuard (Phase 6 Usage Binding).
    pub budget_guard: quel_core::BudgetGuard,
    pub session_tokens_used: u64,
    pub session_cost_usd: f64,

    // Multi-session concurrent background PTY playground manager (replaces blocking TTY handoff)
    pub pty_manager: crate::pty_manager::PtyManager,

    // Modals & split pane
    pub help_open: bool,
    /// Utility screen shown as a floating modal over the chat canvas.
    pub active_modal: Option<Screen>,
    pub command_palette_open: bool,
    pub command_palette_query: String,
    pub command_palette_selected: usize,
    pub wizard: Option<CreateBotWizard>,
    pub skill_wizard: Option<CreateSkillWizard>,
    pub schedule_wizard: Option<ScheduleWizard>,
    pub mcp_connect_modal: Option<McpConnectModal>,
    pub provider_auth_prompt: Option<ProviderAuthPrompt>,
    pub agent_login_prompt: Option<AgentLoginPrompt>,
    pub folder_picker: Option<FolderPickerState>,
    pub connect: ConnectState,
    pub lessons: Vec<Qlesson>,
    pub lesson_domain_idx: usize,
    pub studio_image_provider: ImageGenProvider,
    pub studio_images: Vec<StudioImageEntry>,
    pub studio_media_filter: StudioMediaFilter,
    /// Capture plan waiting for explicit user approval in Dev Studio (`y` approve, `m` manual-guided, `n`/Esc reject).
    pub capture_plan: Option<quel_core::CapturePlan>,
    /// Kill-switch handle for the running capture job (`Esc`/`x` triggers it).
    pub capture_abort: Option<quel_core::AbortFlag>,
    /// True while this TUI window has an active video render job.
    pub video_render_active: bool,
    pub pending_video_plan: Option<PendingVideoPlan>,
    /// Active live auto-todo studio pipeline (video or image).
    pub active_studio_job: Option<ActiveStudioJob>,
    pub connected_cloud_providers: std::collections::HashSet<CloudProviderId>,
    /// Native HTTP providers whose API key was found in the OS keychain (`openai`, `anthropic`, ...).
    pub native_keychain_providers: std::collections::HashSet<String>,
    pub split_pty_open: bool,
    pub active_pty_idx: usize,
    /// Hybrid Card-Based Agent Output density (`Cards` default, toggleable via `/density`).
    pub card_density: CardDensity,
    /// Active Right Side Panel (Diff or MCP Inspector) replacing the right `THREADS` sidebar.
    pub side_panel: Option<RightSidePanel>,
    /// Deterministic end-of-turn `Files Changed` summaries keyed by `(thread_id, msg_idx)`.
    pub turn_files_by_msg: std::collections::HashMap<(String, usize), quel_core::TurnFilesSummary>,
    /// Pre-turn invisible WIP git snapshots keyed by `turn_id` -> `(worktree, snapshot_ref)`.
    pub turn_snapshots_in_flight: std::collections::HashMap<u64, (std::path::PathBuf, String)>,

    // List cursors for screens
    pub main_scroll: u16,
    pub last_max_scroll: std::cell::Cell<u16>,
    pub auto_follow: bool,
    pub list_cursor: usize,

    // Clickable mouse hit-boxes (populated during ui::render)
    pub btn_wizard_browse: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub btn_sidebar_add_project: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub btn_sidebar_add_bot: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub btn_threads_add: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub btn_bot_edit: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub btn_bot_delete: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub bot_card_rects: std::cell::RefCell<Vec<(ratatui::layout::Rect, String)>>,
    pub pty_row_rects: std::cell::RefCell<Vec<(ratatui::layout::Rect, String)>>,
    pub thread_row_rects: std::cell::RefCell<Vec<(ratatui::layout::Rect, usize)>>,
    pub threads_sidebar_rect: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub side_panel_rect: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub pty_panel_rect: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub btn_folder_choose: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub folder_list_rect: std::cell::Cell<Option<ratatui::layout::Rect>>,
    /// Clickable `▸ / ▾` tool-call header rows: `(rect, thread_id, msg_idx)`.
    pub tool_header_rects: std::cell::RefCell<Vec<(ratatui::layout::Rect, String, usize)>>,
    pub composer_rect: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub main_rect: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub sidebar_rect: std::cell::Cell<Option<ratatui::layout::Rect>>,

    // Phase 1 real backend wiring (None in --demo mode)
    pub store: Option<QuelStore>,
    pub dispatch_tx: Option<mpsc::Sender<BackendDispatch>>,
    pub first_run_setup: bool,

    // Running / Thinking animation state (derived strictly from `thread_runs` -> 0.0% idle CPU, zero drift)
    pub spinner_tick: usize,
    pub turn_seq: u64,
    pub active_turn_ids: std::collections::HashSet<u64>,
    pub active_turn_tokens: Vec<CancellationToken>,
    pub pending_osc_7501: Option<Osc7501State>,
    pub toast_expires_at: Option<std::time::Instant>,

    // Per-turn parallel run state keyed by `turn_id` (so parallel `@a @b` in the same thread never collide),
    // per-thread message cache, unread badges, project scan cache & delegation jump target
    pub thread_runs: std::collections::HashMap<u64, ThreadRunState>,
    // Saved CLI resume session IDs keyed by `(thread_id, bot_handle)`.
    pub cli_session_ids: std::collections::HashMap<(String, String), String>,
    pub thread_messages_cache: std::collections::HashMap<String, Vec<ChatMessage>>,
    pub markdown_render_cache:
        std::cell::RefCell<std::collections::HashMap<(String, usize), CachedMessageRender>>,
    pub project_scan_cache:
        std::collections::HashMap<std::path::PathBuf, quel_core::ProjectScanSummary>,
    pub thread_artifacts_cache: std::collections::HashMap<String, Vec<ThreadArtifact>>,
    pub last_dispatched_image_meta: std::collections::HashMap<String, (String, String, String)>,
    pub unread_threads: std::collections::HashSet<String>,
    pub workspace_threads: Vec<WorkspaceThread>,
    pub active_thread_idx: usize,
    pub thread_switcher_open: bool,
    pub thread_switcher_cursor: usize,
    pub mission_picker_open: bool,
    pub mission_picker_cursor: usize,
    pub active_mission_id: Option<String>,
    pub mission_clarify_id: Option<String>,
    pub mission_brief_open: bool,
    pub btw_card: Option<BtwCard>,
    pub needs_you_reason: Option<String>,
    pub last_delegation_target: Option<String>,
    pub sequential_bot_queue: std::collections::VecDeque<(String, String, String)>,

    // Mouse drag selection, Alt+M / F2 toggle & 3-layer clipboard copy
    pub mouse_capture_enabled: bool,
    pub pending_mouse_capture_toggle: Option<bool>,
    pub pending_clipboard_copy: Option<String>,
    pub mouse_selection: Option<MouseTextSelection>,
    pub main_pane_rendered_lines: std::cell::RefCell<Vec<String>>,
    /// Actual `scroll_y` used on the last chat render (tracks `auto_follow` top row).
    pub last_chat_scroll_y: std::cell::Cell<u16>,
    /// Full wrapped plain-text lines of the active chat pane (populated ONLY during active drag).
    pub chat_wrapped_plain_lines: std::cell::RefCell<Vec<String>>,

    // Security / reliability state
    pub allow_unsandboxed: bool,
    /// `Some(true)` = `warden doctor` READY, `Some(false)` = unavailable (UNSANDBOXED banner), `None` = probing / demo.
    pub warden_ready: Option<bool>,
    /// Live `quel-mux` Hot/Warm/Cold tracker (None in --demo mode).
    pub pool: Option<PoolTracker>,
    /// Managed host-reachable dev-server preview (`/preview`), killed cleanly on Drop.
    pub preview_server: Option<PreviewServer>,
}

impl App {
    #[cfg(test)]
    pub fn new() -> Self {
        Self::new_demo()
    }

    pub fn new_demo() -> Self {
        Self {
            state: QuelState::mock(),
            focus: FocusPane::Composer,
            should_quit: false,
            sidebar_cursor: 0,
            collapsed_sections: Vec::new(),
            composer_lines: vec![String::new()],
            composer_row: 0,
            composer_attachments: Vec::new(),
            attachment_seq: 0,
            attachment_chip_rects: std::cell::RefCell::new(Vec::new()),
            tip_index: 0,
            slash_popup_open: false,
            popup_kind: ComposerPopupKind::Slash,
            slash_selected: 0,
            slash_explicitly_selected: false,
            pending_destructive_command: None,
            pending_quick_spawn: None,
            active_project_idx: 0,
            active_bot: Some("@builder".into()),
            active_provider: "claude".into(),
            active_model: "claude-sonnet-4-6".into(),
            active_effort: "high".into(),
            permission_mode: PermissionMode::AutoAcceptEdits,
            sandbox_network_mode: SandboxNetworkMode::Dev,
            pending_action_approval: None,
            pending_action_queue: std::collections::VecDeque::new(),
            pending_egress_queue: std::collections::VecDeque::new(),
            thread_allowlists: std::collections::HashMap::new(),
            approval_diff_open: false,
            approval_diff_scroll: 0,
            approval_reject_reason: None,
            last_rejection_for_bot: None,
            board_tab: BoardTab::NeedsYou,
            board_cursor: 0,
            board_diff_open: false,
            board_preview: None,
            board_diff_scroll: 0,
            workspace_warden_allow_hosts: std::collections::HashMap::new(),
            synced_models: std::collections::HashMap::new(),
            model_sync_warnings: std::collections::HashMap::new(),
            model_sync_summaries: std::collections::HashMap::new(),
            model_sync_last_applied: std::collections::HashMap::new(),
            custom_add_form: None,
            sidebar_open: true,
            threads_sidebar_open: true,
            active_abilities: Vec::new(),
            subagent_dock: None,
            subagent_dock_focused: false,
            quick_pick: None,
            last_quick_pick_event: None,
            mission_interview: None,
            unsure_mode: false,
            pending_heal_patch: None,
            cache_hit_pct: None,
            budget_guard: quel_core::BudgetGuard::default(),
            session_tokens_used: 0,
            session_cost_usd: 0.0,
            pty_manager: crate::pty_manager::PtyManager::default(),
            help_open: false,
            active_modal: None,
            command_palette_open: false,
            command_palette_query: String::new(),
            command_palette_selected: 0,
            wizard: None,
            skill_wizard: None,
            schedule_wizard: None,
            mcp_connect_modal: None,
            provider_auth_prompt: None,
            agent_login_prompt: None,
            folder_picker: None,
            connect: ConnectState::default(),
            lessons: starter_lessons(),
            lesson_domain_idx: 0,
            studio_image_provider: ImageGenProvider::LocalSvg,
            studio_media_filter: StudioMediaFilter::FinalVideos,
            capture_plan: None,
            capture_abort: None,
            video_render_active: false,
            pending_video_plan: None,
            active_studio_job: None,
            studio_images: Vec::new(),
            connected_cloud_providers: std::collections::HashSet::new(),
            native_keychain_providers: std::collections::HashSet::new(),
            split_pty_open: false,
            active_pty_idx: 0,
            card_density: CardDensity::Cards,
            side_panel: None,
            turn_files_by_msg: std::collections::HashMap::new(),
            turn_snapshots_in_flight: std::collections::HashMap::new(),
            main_scroll: 0,
            last_max_scroll: std::cell::Cell::new(0),
            auto_follow: true,
            list_cursor: 0,
            btn_wizard_browse: std::cell::Cell::new(None),
            btn_sidebar_add_project: std::cell::Cell::new(None),
            btn_sidebar_add_bot: std::cell::Cell::new(None),
            btn_threads_add: std::cell::Cell::new(None),
            btn_bot_edit: std::cell::Cell::new(None),
            btn_bot_delete: std::cell::Cell::new(None),
            bot_card_rects: std::cell::RefCell::new(Vec::new()),
            pty_row_rects: std::cell::RefCell::new(Vec::new()),
            thread_row_rects: std::cell::RefCell::new(Vec::new()),
            threads_sidebar_rect: std::cell::Cell::new(None),
            side_panel_rect: std::cell::Cell::new(None),
            pty_panel_rect: std::cell::Cell::new(None),
            btn_folder_choose: std::cell::Cell::new(None),
            folder_list_rect: std::cell::Cell::new(None),
            tool_header_rects: std::cell::RefCell::new(Vec::new()),
            composer_rect: std::cell::Cell::new(None),
            main_rect: std::cell::Cell::new(None),
            sidebar_rect: std::cell::Cell::new(None),
            store: None,
            dispatch_tx: None,
            first_run_setup: false,
            spinner_tick: 0,
            turn_seq: 0,
            active_turn_ids: std::collections::HashSet::new(),
            active_turn_tokens: Vec::new(),
            pending_osc_7501: None,
            toast_expires_at: None,
            thread_runs: std::collections::HashMap::new(),
            cli_session_ids: std::collections::HashMap::new(),
            thread_messages_cache: std::collections::HashMap::new(),
            markdown_render_cache: std::cell::RefCell::new(std::collections::HashMap::new()),
            project_scan_cache: std::collections::HashMap::new(),
            thread_artifacts_cache: std::collections::HashMap::new(),
            last_dispatched_image_meta: std::collections::HashMap::new(),
            unread_threads: std::collections::HashSet::new(),
            workspace_threads: vec![WorkspaceThread {
                id: "direct:@builder".into(),
                project_path: ".".into(),
                default_bot_handle: "@builder".into(),
                title: "default".into(),
                owner_bot_id: "@builder".into(),
                ..WorkspaceThread::default()
            }],
            active_thread_idx: 0,
            thread_switcher_open: false,
            thread_switcher_cursor: 0,
            mission_picker_open: false,
            mission_picker_cursor: 0,
            active_mission_id: None,
            mission_clarify_id: None,
            mission_brief_open: false,
            btw_card: None,
            needs_you_reason: None,
            last_delegation_target: None,
            sequential_bot_queue: std::collections::VecDeque::new(),
            mouse_capture_enabled: true,
            pending_mouse_capture_toggle: None,
            pending_clipboard_copy: None,
            mouse_selection: None,
            main_pane_rendered_lines: std::cell::RefCell::new(Vec::new()),
            last_chat_scroll_y: std::cell::Cell::new(0),
            chat_wrapped_plain_lines: std::cell::RefCell::new(Vec::new()),
            allow_unsandboxed: false,
            warden_ready: None,
            pool: None,
            preview_server: None,
        }
    }

    pub fn new_live(store: QuelStore, dispatch_tx: mpsc::Sender<BackendDispatch>) -> Self {
        let mut state = QuelState::empty_live();
        state.runtimes = probe_local_runtimes();
        state.providers = build_live_providers(&state.runtimes);
        state.skills = scan_local_skills();
        let saved_mcp_ids = store.list_enabled_mcp_ids().unwrap_or_default();
        let saved_boxes = store.list_remote_boxes().unwrap_or_default();
        let ssh_hosts = quel_core::discover_ssh_config_hosts();
        let detected_clis: Vec<String> = quel_core::detect_installed_cloud_clis()
            .into_iter()
            .map(str::to_string)
            .collect();
        let default_connect = ConnectState {
            connected_mcps: saved_mcp_ids.clone(),
            remote_boxes: saved_boxes,
            ssh_config_hosts: ssh_hosts,
            detected_cloud_clis: detected_clis,
            ..Default::default()
        };
        state.plugins = CURATED_MCP_CATALOG
            .iter()
            .map(|entry| {
                let enabled = saved_mcp_ids.iter().any(|id| id == entry.id);
                catalog_entry_to_plugin(entry, enabled)
            })
            .collect();

        let saved_sandbox_mode = load_sandbox_network_mode(&store);
        let default_provider = state
            .providers
            .first()
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "ollama".into());
        let default_model = default_model_for_provider(&default_provider).to_string();

        if let Ok(saved_bots) = store.list_bots() {
            if let Some(proj) = state.projects.first_mut() {
                proj.active_bots = saved_bots.len();
            }
            state.bots = saved_bots;
        }
        if let Ok(saved_msgs) = store.list_messages("team", 100) {
            state.team_messages = saved_msgs;
        }
        if let Ok(saved_jobs) = store.list_scheduled_jobs() {
            for job in saved_jobs {
                state.workflows.push(WorkflowLoop {
                    name: job.name,
                    owner: job.bot_handle,
                    schedule: job.on_calendar,
                    objective: job.prompt,
                    last_run: "systemd timer".into(),
                    active: job.enabled,
                });
            }
        }
        if let Ok(saved_approvals) = store.list_approvals() {
            state.approvals = saved_approvals;
        }

        let first_run_setup = state.bots.is_empty();
        state.status_toast = Some(if first_run_setup {
            "First run: Press [1] Quick-Create @builder, [2] /create-bot Wizard, or [r] Rescan"
                .into()
        } else {
            format!(
                "Live mode · {} · {} bots · /create-bot to add",
                store.db_path().display(),
                state.bots.len()
            )
        });

        let config_warnings = quel_core::load_custom_registry().warnings;
        if !config_warnings.is_empty() {
            state.status_toast = Some(format!("Config warning: {}", config_warnings.join("; ")));
        }
        let active_proj_path = state
            .projects
            .first()
            .map(|p| p.path.clone())
            .unwrap_or_else(|| ".".into());
        let cli_session_ids = store.list_cli_session_ids().unwrap_or_default();
        let saved_permission_mode = store
            .get_setting("permission_mode")
            .ok()
            .flatten()
            .and_then(|s| PermissionMode::from_str_loose(&s))
            .unwrap_or(PermissionMode::AutoAcceptEdits);
        let saved_studio_image_provider = store
            .get_setting("studio_image_provider")
            .ok()
            .flatten()
            .and_then(|s| ImageGenProvider::from_str_loose(&s))
            .unwrap_or(ImageGenProvider::LocalSvg);
        let saved_last_bot = store.get_setting("last_active_bot").ok().flatten();
        let initial_bot_obj = saved_last_bot
            .as_deref()
            .and_then(|h| state.bots.iter().find(|b| b.handle == h))
            .or_else(|| state.bots.first());
        let (initial_bot, initial_provider, initial_model, initial_effort) =
            if let Some(bot) = initial_bot_obj {
                let prov = if !bot.provider.trim().is_empty() {
                    bot.provider.clone()
                } else {
                    bot.runtime.clone()
                };
                let mdl = if !bot.model.trim().is_empty() {
                    bot.model.clone()
                } else {
                    default_model_for_provider(&prov).to_string()
                };
                let eff = if !bot.effort.trim().is_empty() {
                    bot.effort.clone()
                } else {
                    "high".to_string()
                };
                (Some(bot.handle.clone()), prov, mdl, eff)
            } else {
                let prov = store
                    .get_setting("last_provider")
                    .ok()
                    .flatten()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(default_provider);
                let mdl = store
                    .get_setting("last_model")
                    .ok()
                    .flatten()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(default_model);
                let eff = store
                    .get_setting("last_effort")
                    .ok()
                    .flatten()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "high".into());
                (None, prov, mdl, eff)
            };

        let _ = store.delete_orphan_bot_threads();
        let mut workspace_threads = if let Some(bot) = initial_bot.clone() {
            store
                .list_workspace_threads_for_bot(&active_proj_path, &bot)
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if initial_bot.is_some()
            && workspace_threads.is_empty()
            && let Some(bot) = initial_bot.as_deref()
            && let Ok(t) = store.ensure_direct_bot_thread(&active_proj_path, bot)
        {
            workspace_threads.push(t);
        }

        Self {
            state,
            focus: if first_run_setup {
                FocusPane::Main
            } else {
                FocusPane::Composer
            },
            should_quit: false,
            sidebar_cursor: 0,
            collapsed_sections: Vec::new(),
            composer_lines: vec![String::new()],
            composer_row: 0,
            composer_attachments: Vec::new(),
            attachment_seq: 0,
            attachment_chip_rects: std::cell::RefCell::new(Vec::new()),
            tip_index: 0,
            slash_popup_open: false,
            popup_kind: ComposerPopupKind::Slash,
            slash_selected: 0,
            slash_explicitly_selected: false,
            pending_destructive_command: None,
            pending_quick_spawn: None,
            active_project_idx: 0,
            active_bot: initial_bot,
            active_provider: initial_provider,
            active_model: initial_model,
            active_effort: initial_effort,
            permission_mode: saved_permission_mode,
            sandbox_network_mode: saved_sandbox_mode,
            pending_action_approval: None,
            pending_action_queue: std::collections::VecDeque::new(),
            pending_egress_queue: std::collections::VecDeque::new(),
            thread_allowlists: std::collections::HashMap::new(),
            approval_diff_open: false,
            approval_diff_scroll: 0,
            approval_reject_reason: None,
            last_rejection_for_bot: None,
            board_tab: BoardTab::NeedsYou,
            board_cursor: 0,
            board_diff_open: false,
            board_preview: None,
            board_diff_scroll: 0,
            workspace_warden_allow_hosts: std::collections::HashMap::new(),
            synced_models: std::collections::HashMap::new(),
            model_sync_warnings: std::collections::HashMap::new(),
            model_sync_summaries: std::collections::HashMap::new(),
            model_sync_last_applied: std::collections::HashMap::new(),
            custom_add_form: None,
            sidebar_open: true,
            threads_sidebar_open: true,
            active_abilities: Vec::new(),
            subagent_dock: None,
            subagent_dock_focused: false,
            quick_pick: None,
            last_quick_pick_event: None,
            mission_interview: None,
            unsure_mode: false,
            pending_heal_patch: None,
            cache_hit_pct: None,
            budget_guard: quel_core::BudgetGuard::default(),
            session_tokens_used: 0,
            session_cost_usd: 0.0,
            pty_manager: crate::pty_manager::PtyManager::default(),
            help_open: false,
            active_modal: None,
            command_palette_open: false,
            command_palette_query: String::new(),
            command_palette_selected: 0,
            wizard: None,
            skill_wizard: None,
            schedule_wizard: None,
            mcp_connect_modal: None,
            provider_auth_prompt: None,
            agent_login_prompt: None,
            folder_picker: None,
            connect: default_connect,
            lessons: starter_lessons(),
            lesson_domain_idx: 0,
            studio_image_provider: saved_studio_image_provider,
            studio_media_filter: StudioMediaFilter::FinalVideos,
            capture_plan: None,
            capture_abort: None,
            video_render_active: false,
            pending_video_plan: None,
            active_studio_job: None,
            studio_images: Vec::new(),
            connected_cloud_providers: std::collections::HashSet::new(),
            native_keychain_providers: std::collections::HashSet::new(),
            split_pty_open: false,
            active_pty_idx: 0,
            card_density: CardDensity::Cards,
            side_panel: None,
            turn_files_by_msg: std::collections::HashMap::new(),
            turn_snapshots_in_flight: std::collections::HashMap::new(),
            main_scroll: 0,
            last_max_scroll: std::cell::Cell::new(0),
            auto_follow: true,
            list_cursor: 0,
            btn_wizard_browse: std::cell::Cell::new(None),
            btn_sidebar_add_project: std::cell::Cell::new(None),
            btn_sidebar_add_bot: std::cell::Cell::new(None),
            btn_threads_add: std::cell::Cell::new(None),
            btn_bot_edit: std::cell::Cell::new(None),
            btn_bot_delete: std::cell::Cell::new(None),
            bot_card_rects: std::cell::RefCell::new(Vec::new()),
            pty_row_rects: std::cell::RefCell::new(Vec::new()),
            thread_row_rects: std::cell::RefCell::new(Vec::new()),
            threads_sidebar_rect: std::cell::Cell::new(None),
            side_panel_rect: std::cell::Cell::new(None),
            pty_panel_rect: std::cell::Cell::new(None),
            btn_folder_choose: std::cell::Cell::new(None),
            folder_list_rect: std::cell::Cell::new(None),
            tool_header_rects: std::cell::RefCell::new(Vec::new()),
            composer_rect: std::cell::Cell::new(None),
            main_rect: std::cell::Cell::new(None),
            sidebar_rect: std::cell::Cell::new(None),
            store: Some(store),
            dispatch_tx: Some(dispatch_tx),
            first_run_setup,
            spinner_tick: 0,
            turn_seq: 0,
            active_turn_ids: std::collections::HashSet::new(),
            active_turn_tokens: Vec::new(),
            pending_osc_7501: None,
            toast_expires_at: None,
            thread_runs: std::collections::HashMap::new(),
            cli_session_ids,
            thread_messages_cache: std::collections::HashMap::new(),
            markdown_render_cache: std::cell::RefCell::new(std::collections::HashMap::new()),
            project_scan_cache: std::collections::HashMap::new(),
            thread_artifacts_cache: std::collections::HashMap::new(),
            last_dispatched_image_meta: std::collections::HashMap::new(),
            unread_threads: std::collections::HashSet::new(),
            workspace_threads,
            active_thread_idx: 0,
            thread_switcher_open: false,
            thread_switcher_cursor: 0,
            mission_picker_open: false,
            mission_picker_cursor: 0,
            active_mission_id: None,
            mission_clarify_id: None,
            mission_brief_open: false,
            btw_card: None,
            needs_you_reason: None,
            last_delegation_target: None,
            sequential_bot_queue: std::collections::VecDeque::new(),
            mouse_capture_enabled: true,
            pending_mouse_capture_toggle: None,
            pending_clipboard_copy: None,
            mouse_selection: None,
            main_pane_rendered_lines: std::cell::RefCell::new(Vec::new()),
            last_chat_scroll_y: std::cell::Cell::new(0),
            chat_wrapped_plain_lines: std::cell::RefCell::new(Vec::new()),
            allow_unsandboxed: false,
            warden_ready: None,
            pool: Some(PoolTracker::new()),
            preview_server: None,
        }
    }

    pub fn start_cloud_provider_auth(&mut self, provider: CloudProviderId) {
        let spec = provider_auth_spec(provider);
        match spec.auth_kind {
            ProviderAuthKind::OAuthPkce => {
                if let Some(tx) = self.dispatch_tx.clone() {
                    let (_tid, cancel) = self.allocate_turn_token();
                    let _ = tx.try_send(BackendDispatch::StartOpenRouterPkce { cancel });
                    self.state.status_toast = Some(
                        "Opening OpenRouter 1-Click OAuth PKCE in browser (Esc to cancel)..."
                            .into(),
                    );
                } else {
                    self.provider_auth_prompt = Some(ProviderAuthPrompt {
                        provider,
                        masked_input: String::new(),
                        secondary_input: String::new(),
                        editing_secondary: false,
                        headless_pkce_verifier: None,
                        status_line:
                            "Demo mode: paste OpenRouter key or run in live mode for 1-Click PKCE"
                                .into(),
                    });
                }
            }
            ProviderAuthKind::DeepLinkApiKey | ProviderAuthKind::DeepLinkApiKeyAndAccountId => {
                let _ = open_provider_key_page(provider);
                if provider == CloudProviderId::CloudflareWorkersAi
                    && let Some(tx) = &self.dispatch_tx
                {
                    let _ = tx.try_send(BackendDispatch::DetectWranglerAccountId);
                }
                self.provider_auth_prompt = Some(ProviderAuthPrompt {
                    provider,
                    masked_input: String::new(),
                    secondary_input: String::new(),
                    editing_secondary: false,
                    headless_pkce_verifier: None,
                    status_line: format!(
                        "Opened {} · paste key below (stored strictly in OS keychain)",
                        spec.deep_link_url
                    ),
                });
            }
            ProviderAuthKind::ColabBootstrap => {
                self.state.status_toast = Some("Colab GPU setup moved to quel-studio. Use /connect mcp for the companion hint.".into());
            }
        }
    }

    pub fn active_project(&self) -> Option<&Project> {
        self.state
            .projects
            .get(self.active_project_idx)
            .or_else(|| self.state.projects.first())
    }

    pub fn active_project_dir(&self) -> std::path::PathBuf {
        if let Some(proj) = self.active_project() {
            let p = std::path::PathBuf::from(&proj.path);
            if p.is_dir() {
                return p;
            }
        }
        std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
    }

    pub fn select_project_by_name(&mut self, name: &str) {
        if let Some(idx) = self.state.projects.iter().position(|p| p.name == name) {
            self.active_project_idx = idx;
        }
        self.reload_workspace_threads_for_active_project();
    }

    pub fn reload_workspace_threads_for_active_project(&mut self) {
        let default_bot = self
            .resolved_active_bot()
            .unwrap_or_else(|| "@builder".to_string());
        self.reload_workspace_threads_for_bot(&default_bot);
    }

    pub fn reload_workspace_threads_for_bot(&mut self, bot_handle: &str) {
        let handle = quel_core::store::normalize_bot_handle(bot_handle);
        let proj_path = self.active_project_dir().to_string_lossy().into_owned();
        let prev_id = self
            .workspace_threads
            .get(self.active_thread_idx)
            .map(|t| t.id.clone());
        if let Some(store) = &self.store {
            let mut threads = store
                .list_workspace_threads_for_bot(&proj_path, &handle)
                .unwrap_or_default();
            if threads.is_empty()
                && let Ok(t) = store.ensure_direct_bot_thread(&proj_path, &handle)
            {
                threads.push(t);
            }
            let mut seen = std::collections::HashSet::new();
            threads.retain(|t| seen.insert(t.id.clone()));
            self.workspace_threads = threads;
        } else {
            let owned: Vec<WorkspaceThread> = self
                .workspace_threads
                .iter()
                .filter(|t| {
                    quel_core::store::thread_belongs_to_bot(
                        &t.id,
                        &t.default_bot_handle,
                        &t.default_bot_handle,
                        &handle,
                    )
                })
                .cloned()
                .collect();
            self.workspace_threads = if owned.is_empty() {
                vec![WorkspaceThread {
                    id: format!("direct:{handle}"),
                    project_path: proj_path,
                    default_bot_handle: handle.clone(),
                    title: "main".into(),
                    owner_bot_id: handle,
                    ..WorkspaceThread::default()
                }]
            } else {
                owned
            };
        }
        if let Some(prev) = prev_id
            && let Some(pos) = self.workspace_threads.iter().position(|t| t.id == prev)
        {
            self.active_thread_idx = pos;
        } else {
            self.active_thread_idx = 0;
        }
        self.thread_switcher_cursor = self.active_thread_idx;
    }

    pub fn left_sidebar_width(term_width: u16) -> u16 {
        if term_width >= 130 { 30 } else { 28 }
    }

    pub fn threads_sidebar_visible(&self, term_width: u16) -> bool {
        self.threads_sidebar_open && term_width >= 118
    }

    pub fn toggle_threads_sidebar(&mut self) {
        self.threads_sidebar_open = !self.threads_sidebar_open;
        self.state.status_toast = Some(if self.threads_sidebar_open {
            "THREADS column shown (Ctrl+Shift+T or Ctrl+R to hide)".into()
        } else {
            "THREADS column hidden (Ctrl+Shift+T or Ctrl+R to show)".into()
        });
    }

    pub fn toggle_subagent_dock(&mut self) {
        let Some(dock) = self.subagent_dock.as_mut() else {
            self.state.status_toast = Some("No active sub-agents".into());
            return;
        };
        dock.toggle_collapse();
        self.subagent_dock_focused = dock.mode == crate::ui::subagents::SubAgentDockMode::Expanded;
        self.state.status_toast = Some(match dock.mode {
            crate::ui::subagents::SubAgentDockMode::Expanded => {
                "SUB-AGENTS dock expanded (Ctrl+S to collapse)".into()
            }
            crate::ui::subagents::SubAgentDockMode::Collapsed => {
                "SUB-AGENTS dock collapsed (Ctrl+S to expand)".into()
            }
            crate::ui::subagents::SubAgentDockMode::Hidden => "SUB-AGENTS dock hidden".into(),
        });
    }

    pub fn prompt_delete_bot(&mut self, handle: &str) {
        let handle = quel_core::store::normalize_bot_handle(handle);
        self.pending_destructive_command = Some(format!("/delete-bot {handle}"));
        self.state.status_toast = Some(format!("Delete {handle}? [y/N]"));
    }

    pub fn select_bot_card(&mut self, handle: &str) {
        self.open_direct_chat(handle);
        self.reload_workspace_threads_for_bot(handle);
        self.state.status_toast = Some(format!(
            "Chatting with {handle} ({}/{})",
            self.active_provider, self.active_model
        ));
    }

    pub fn focus_split_pty_session(&mut self, session_id: &str) {
        if self.pty_manager.get(session_id).is_none() {
            return;
        }
        self.split_pty_open = true;
        self.pty_manager.set_focused(Some(session_id));
        if matches!(
            self.state.screen,
            Screen::Playground { .. } | Screen::Pty { .. }
        ) {
            self.focus_playground(session_id);
        }
        self.state.status_toast = Some(format!("Focused PTY `{session_id}` in split pane"));
    }

    /// Bot handles currently running a turn (in either their `direct:<handle>` or a shared thread).
    /// Handles of bots with an actively running (non-queued) turn right now.
    pub fn running_bot_handles(&self) -> std::collections::HashSet<String> {
        let mut out = std::collections::HashSet::new();
        for run in self.thread_runs.values() {
            if run.phase == LiveRunPhase::Queued {
                continue;
            }
            if !run.bot_handle.is_empty() {
                out.insert(run.bot_handle.clone());
            }
            if let Some(h) = run.thread_id.strip_prefix("direct:") {
                out.insert(h.to_string());
            }
        }
        out
    }

    /// If `handle` currently has a queued turn, return `(queue_position, reason)`.
    pub fn queued_bot_status(&self, handle: &str) -> Option<(usize, &str)> {
        self.thread_runs.values().find_map(|run| {
            if run.phase == LiveRunPhase::Queued && run.bot_handle.eq_ignore_ascii_case(handle) {
                Some((
                    run.queued_position.unwrap_or(1),
                    run.queued_reason.as_deref().unwrap_or("waiting for slot"),
                ))
            } else {
                None
            }
        })
    }

    /// Mark an in-flight turn as `Queued` with explicit position and admission reason.
    pub fn mark_turn_queued(
        &mut self,
        turn_id: u64,
        thread_id: &str,
        position: usize,
        reason: String,
    ) {
        let resolved_id = if self.thread_runs.contains_key(&turn_id) {
            Some(turn_id)
        } else {
            self.latest_turn_id_for_thread(thread_id)
        };
        if let Some(id) = resolved_id
            && let Some(run) = self.thread_runs.get_mut(&id)
        {
            run.phase = LiveRunPhase::Queued;
            run.queued_position = Some(position);
            run.queued_reason = Some(reason.clone());
            self.state.status_toast = Some(format!(
                "⏳ Queued {} (#{position} · {reason}) · Esc cancels",
                run.bot_handle
            ));
        }
    }

    /// Mark a queued turn as admitted and starting execution.
    pub fn mark_turn_admitted(&mut self, turn_id: u64, thread_id: &str) {
        let allow_unsandboxed = self.allow_unsandboxed;
        let resolved_id = if self.thread_runs.contains_key(&turn_id) {
            Some(turn_id)
        } else {
            self.latest_turn_id_for_thread(thread_id)
        };
        if let Some(id) = resolved_id
            && let Some(run) = self.thread_runs.get_mut(&id)
        {
            run.queued_position = None;
            run.queued_reason = None;
            if run.phase == LiveRunPhase::Queued {
                run.phase = if allow_unsandboxed {
                    LiveRunPhase::Starting
                } else {
                    LiveRunPhase::LaunchingWarden
                };
            }
        }
    }

    /// Update cached host pressure from an off-thread sample without blocking the TUI loop.
    pub fn update_pool_host_pressure(&mut self, pressure: quel_mux::MemoryPressure) {
        if let Some(pool) = self.pool.as_mut() {
            pool.update_host_pressure(pressure);
        }
    }

    /// Reconcile `quel-mux` Hot/Warm/Cold tiers with real running threads and copy them (plus
    /// measured RSS) onto the sidebar `Bot` rows. No-op in demo mode. Returns `true` if tiers changed.
    pub fn reconcile_pool(&mut self) -> bool {
        let running = self.running_bot_handles();
        let Some(pool) = self.pool.as_mut() else {
            return false;
        };
        let changed = pool.reconcile(&self.state.bots, &running, std::time::Instant::now());
        pool.apply_to_bots(&mut self.state.bots);
        changed
    }

    /// Compact sidebar memory badge distinguishing PSS, RSS fallback, mixed, partial, and unknown.
    pub fn bot_memory_badge(&self, handle: &str) -> Option<String> {
        self.pool.as_ref()?.format_memory_badge(handle)
    }

    /// Start a new off-thread `/proc` sampling epoch, returning `(epoch, [(bot_handle, pid)])`
    /// for every in-flight worker with a known PID.
    pub fn begin_pool_rss_sample(&mut self) -> Option<(u64, Vec<(String, u32)>)> {
        self.pool.as_mut().and_then(|p| p.begin_sample_batch())
    }

    /// Apply off-thread `/proc` RSS/PSS readings onto the sidebar `Bot` rows,
    /// discarding stale epochs or mismatched PIDs.
    pub fn apply_pool_rss_samples(
        &mut self,
        epoch: u64,
        samples: &[(String, u32, quel_mux::ProcessTreeMemory)],
    ) -> bool {
        let Some(pool) = self.pool.as_mut() else {
            return false;
        };
        let changed = pool.apply_accounting_samples(epoch, samples);
        pool.apply_to_bots(&mut self.state.bots);
        changed
    }

    pub fn record_turn_pid(&mut self, turn_id: u64, thread_id: &str, pid: u32) {
        if let Some(run) = self.thread_runs.get_mut(&turn_id) {
            run.note_spawned();
        } else if let Some(fallback_id) = self.latest_turn_id_for_thread(thread_id)
            && let Some(run) = self.thread_runs.get_mut(&fallback_id)
        {
            run.note_spawned();
        }
        if let (Some(pool), Some(handle)) = (self.pool.as_mut(), thread_id.strip_prefix("direct:"))
        {
            pool.set_pid(handle, pid);
        }
    }

    /// Store a CLI session ID emitted during a turn, keyed by `(thread_id, bot_handle)`, and
    /// persist it in SQLite. An empty ID clears the saved session.
    pub fn record_cli_session_id_for_turn(
        &mut self,
        turn_id: u64,
        thread_id: &str,
        session_id: String,
    ) {
        let bot_handle = self
            .thread_runs
            .get(&turn_id)
            .map(|r| r.bot_handle.clone())
            .filter(|h| !h.is_empty())
            .or_else(|| {
                thread_id
                    .strip_prefix("direct:")
                    .or_else(|| thread_id.strip_prefix("dm:"))
                    .map(str::to_string)
            })
            .unwrap_or_default();
        if bot_handle.is_empty() {
            return;
        }
        self.record_cli_session_id(thread_id, &bot_handle, session_id);
    }

    /// Whether a native Rust HTTP provider is configured (env key, connected keychain provider,
    /// or local Ollama binary/host).
    pub fn native_provider_configured(&self, provider: &str) -> bool {
        let env_set = |key: &str| {
            std::env::var(key)
                .map(|v| !v.trim().is_empty())
                .unwrap_or(false)
        };
        let keychain_has = |p: &str| self.native_keychain_providers.contains(p);
        match provider {
            "anthropic" => env_set("ANTHROPIC_API_KEY") || keychain_has("anthropic"),
            "openai" => env_set("OPENAI_API_KEY") || keychain_has("openai"),
            "gemini" => {
                env_set("GEMINI_API_KEY")
                    || env_set("GOOGLE_API_KEY")
                    || self
                        .connected_cloud_providers
                        .contains(&CloudProviderId::GoogleAiStudio)
            }
            "openrouter" => {
                env_set("OPENROUTER_API_KEY")
                    || self
                        .connected_cloud_providers
                        .contains(&CloudProviderId::OpenRouter)
            }
            "ollama" => env_set("OLLAMA_HOST") || quel_core::find_in_path("ollama").is_some(),
            _ => false,
        }
    }

    /// Route non-coding `opencode` bots to a native Rust HTTP provider when one is configured.
    fn route_non_coding_native(
        &self,
        bot: Option<&Bot>,
        runtime: String,
        model: String,
    ) -> (String, String) {
        match quel_core::resolve_non_coding_native_route_with(bot, &runtime, &model, |p| {
            self.native_provider_configured(p)
        }) {
            Some(route) => route,
            None => (runtime, model),
        }
    }

    pub fn record_cli_session_id(&mut self, thread_id: &str, bot_handle: &str, session_id: String) {
        let trimmed = session_id.trim().to_string();
        let key = (thread_id.to_string(), bot_handle.to_string());
        if trimmed.is_empty() {
            self.cli_session_ids.remove(&key);
            if let Some(store) = &self.store {
                let _ = store.clear_cli_session_id(thread_id, bot_handle);
            }
        } else {
            self.cli_session_ids.insert(key, trimmed.clone());
            if let Some(store) = &self.store {
                let _ = store.save_cli_session_id(thread_id, bot_handle, &trimmed);
            }
        }
    }

    pub fn pool_next_deadline(&self) -> Option<std::time::Instant> {
        self.pool.as_ref().and_then(|p| p.next_deadline())
    }

    /// Run the idle sweep; returns handles that just went Cold plus the host caps for the reclaim hook.
    pub fn sweep_pool(&mut self) -> Option<(Vec<String>, quel_mux::CgroupCaps)> {
        let pool = self.pool.as_mut()?;
        let cold = pool.sweep(std::time::Instant::now());
        let caps = pool.caps().clone();
        pool.apply_to_bots(&mut self.state.bots);
        Some((cold, caps))
    }

    pub fn active_turn_count(&self) -> usize {
        self.thread_runs.len()
    }

    pub fn is_busy(&self) -> bool {
        !self.thread_runs.is_empty()
            || self.active_studio_job.as_ref().is_some_and(|j| !j.finished)
            || self.video_render_active
            || self.capture_abort.is_some()
    }

    pub fn has_running_turn_in_thread(&self, thread_id: &str) -> bool {
        self.thread_runs.values().any(|r| r.thread_id == thread_id)
    }

    pub fn latest_run_for_thread(&self, thread_id: &str) -> Option<&ThreadRunState> {
        self.thread_runs
            .values()
            .filter(|r| r.thread_id == thread_id)
            .max_by_key(|r| (r.started_at, r.turn_id))
    }

    pub fn run_for_thread_message(
        &self,
        thread_id: &str,
        msg_idx: usize,
        total_msgs: usize,
    ) -> Option<&ThreadRunState> {
        if let Some(run) = self
            .thread_runs
            .values()
            .find(|r| r.thread_id == thread_id && r.placeholder_idx == Some(msg_idx))
        {
            return Some(run);
        }
        if msg_idx + 1 == total_msgs {
            return self
                .thread_runs
                .values()
                .filter(|r| r.thread_id == thread_id && r.placeholder_idx.is_none())
                .max_by_key(|r| (r.started_at, r.turn_id));
        }
        None
    }

    pub(crate) fn latest_turn_id_for_thread(&self, thread_id: &str) -> Option<u64> {
        self.thread_runs
            .iter()
            .filter(|(_, r)| r.thread_id == thread_id)
            .max_by_key(|(id, r)| (r.started_at, **id))
            .map(|(id, _)| *id)
    }

    pub fn is_bot_working(&self, handle: &str) -> bool {
        let direct_tid = format!("direct:{handle}");
        self.thread_runs
            .values()
            .any(|r| r.bot_handle == handle || r.thread_id == direct_tid)
    }

    /// Single-source read accessor for DirectChat messages (prefers `thread_messages_cache`,
    /// falling back to `state.direct_messages` only if populated directly in unit tests).
    pub fn direct_messages_for_thread(&self, thread_id: &str) -> &[ChatMessage] {
        if let Some(cached) = self.thread_messages_cache.get(thread_id) {
            cached.as_slice()
        } else {
            &self.state.direct_messages
        }
    }

    /// Return cached lightweight `ProjectScanSummary` for `dir` (never opens `.codeatlas/context.db`).
    pub fn cached_project_scan(&mut self, dir: &std::path::Path) -> quel_core::ProjectScanSummary {
        if let Some(cached) = self.project_scan_cache.get(dir) {
            return cached.clone();
        }
        let summary = quel_core::scan_project_readonly_light(&dir.to_string_lossy());
        self.project_scan_cache
            .insert(dir.to_path_buf(), summary.clone());
        summary
    }

    pub fn is_bot_unread(&self, handle: &str) -> bool {
        let direct = format!("direct:{handle}");
        let active = self.active_thread_key_for_bot(handle);
        self.unread_threads.contains(&direct) || self.unread_threads.contains(&active)
    }

    pub fn active_run_summary(&self) -> (String, f32) {
        let current_tid = match &self.state.screen {
            Screen::DirectChat { bot_handle } => Some(self.active_thread_key_for_bot(bot_handle)),
            Screen::TeamChat => Some("team".to_string()),
            _ => None,
        };
        if let Some(tid) = current_tid
            && let Some(run) = self.latest_run_for_thread(&tid)
        {
            let count = self.active_turn_count();
            let label = if count > 1 {
                format!("{} (+{} more)", run.runtime_label, count - 1)
            } else {
                run.runtime_label.clone()
            };
            return (label, run.started_at.elapsed().as_secs_f32());
        }
        if let Some(run) = self.thread_runs.values().next() {
            let count = self.active_turn_count();
            let label = if count > 1 {
                format!("{} (+{} more)", run.runtime_label, count - 1)
            } else {
                run.runtime_label.clone()
            };
            return (label, run.started_at.elapsed().as_secs_f32());
        }
        ("agent".into(), 0.0)
    }

    /// Load `active_provider`, `active_model`, and `active_effort` from the given `Bot`
    /// and record `last_active_bot` in `kv_settings`.
    pub fn sync_active_brain_from_bot(&mut self, handle: &str) {
        self.active_bot = Some(handle.to_string());
        if let Some(bot) = self.state.bots.iter().find(|b| b.handle == handle) {
            let prov = if !bot.provider.trim().is_empty() {
                bot.provider.clone()
            } else {
                bot.runtime.clone()
            };
            let mdl = if !bot.model.trim().is_empty() {
                bot.model.clone()
            } else {
                default_model_for_provider(&prov).to_string()
            };
            let eff = if !bot.effort.trim().is_empty() {
                bot.effort.clone()
            } else {
                "high".to_string()
            };
            self.active_provider = prov;
            self.active_model = mdl;
            self.active_effort = eff;
        }
        if let Some(store) = &self.store {
            let _ = store.set_setting("last_active_bot", handle);
            let _ = store.set_setting("last_provider", &self.active_provider);
            let _ = store.set_setting("last_model", &self.active_model);
            let _ = store.set_setting("last_effort", &self.active_effort);
        }
    }

    /// Persist current `active_provider`, `active_model`, and `active_effort` onto the active `Bot`
    /// in memory and SQLite, plus `kv_settings`.
    pub fn persist_active_brain_to_bot(&mut self) {
        let active_handle = self.resolved_active_bot();
        if let Some(handle) = active_handle {
            let mut updated_bot: Option<Bot> = None;
            if let Some(bot) = self.state.bots.iter_mut().find(|b| b.handle == handle) {
                bot.provider = self.active_provider.clone();
                bot.runtime = self.active_provider.clone();
                bot.model = self.active_model.clone();
                bot.effort = self.active_effort.clone();
                updated_bot = Some(bot.clone());
            }
            if let Some(store) = &self.store {
                if let Some(bot) = &updated_bot {
                    let yaml = WardenPolicySpec::for_bot(Vec::new(), bot).to_yaml();
                    let _ = store.save_bot(bot, &yaml);
                }
                let _ = store.set_setting("last_active_bot", &handle);
            }
        }
        if let Some(store) = &self.store {
            let _ = store.set_setting("last_provider", &self.active_provider);
            let _ = store.set_setting("last_model", &self.active_model);
            let _ = store.set_setting("last_effort", &self.active_effort);
        }
    }

    /// Open a bot's direct chat: sync brain, clear unread dot, load messages, and focus composer.
    pub fn open_direct_chat(&mut self, handle: &str) {
        self.sync_active_brain_from_bot(handle);
        self.unread_threads.remove(&format!("direct:{handle}"));
        self.state.screen = Screen::DirectChat {
            bot_handle: handle.to_string(),
        };
        self.reload_workspace_threads_for_bot(handle);
        self.load_direct_history(handle);
        self.active_modal = None;
        self.focus = FocusPane::Composer;
        self.auto_follow = true;
        self.main_scroll = 0;
    }

    /// Screen that currently receives key routing (modal overlay wins over the chat canvas).
    /// Organic thinking shimmer glyph (`· ✢ ✳ ✶`) synced to the active animation tick.
    pub fn shimmer_glyph(&self) -> &'static str {
        const SHIMMER: &[&str] = &["·", "✢", "✳", "✶"];
        SHIMMER[(self.spinner_tick / 2) % SHIMMER.len()]
    }

    /// Open the Right Diff Side Panel for the latest changed-files turn in the active thread
    /// (falling back to live `git diff HEAD` in the active worktree).
    pub fn open_diff_side_panel(&mut self) {
        let active_tid = self.active_chat_thread_id();
        let latest = self
            .turn_files_by_msg
            .iter()
            .filter(|((tid, _), _)| tid == &active_tid)
            .max_by_key(|((_, idx), _)| *idx)
            .map(|(_, s)| s.clone());

        let summary = latest.unwrap_or_else(|| {
            let wt = self.active_worktree_path();
            quel_core::compute_files_changed_since(&wt, "HEAD")
        });

        if summary.files.is_empty() {
            self.state.status_toast = Some("No changed files in active worktree".into());
            return;
        }
        let mut diff_state = DiffSidePanelState {
            worktree: std::path::PathBuf::from(&summary.worktree),
            snapshot_ref: summary.snapshot_ref,
            files: summary.files,
            selected_file_idx: 0,
            hunks: Vec::new(),
            scroll_y: 0,
        };
        diff_state.reload_selected_hunks();
        self.side_panel = Some(RightSidePanel::Diff(diff_state));
        self.state.status_toast = Some(
            "Opened Right Diff Side Panel · [Tab] next file · [r] revert · [u] undo · [Esc] close"
                .into(),
        );
    }

    /// Open the Right MCP Data Inspector Panel for the latest turn with MCP tool calls.
    pub fn open_mcp_inspector_panel(&mut self) {
        let msgs: Vec<ChatMessage> = match &self.state.screen {
            Screen::TeamChat => self.state.team_messages.clone(),
            Screen::DirectChat { bot_handle } => {
                let tid = self.active_thread_key_for_bot(bot_handle);
                self.direct_messages_for_thread(&tid).to_vec()
            }
            _ => self.state.team_messages.clone(),
        };
        let mut found_cards = Vec::new();
        for msg in msgs.iter().rev() {
            let cards = quel_core::extract_mcp_cards_from_tool_calls(&msg.tool_calls);
            if !cards.is_empty() {
                found_cards = cards;
                break;
            }
        }
        if found_cards.is_empty() {
            self.state.status_toast = Some("No MCP collected data in this thread yet".into());
            return;
        }
        self.side_panel = Some(RightSidePanel::McpInspector(McpInspectorState {
            cards: found_cards,
            selected_card_idx: 0,
            show_raw_json: false,
            scroll_y: 0,
        }));
        self.state.status_toast = Some(
            "Opened MCP Data Inspector · [Tab] next · [r] raw JSON · [y] copy · [Esc] close".into(),
        );
    }

    /// Atomically undo the latest mutating turn's file edits using its pre-turn WIP snapshot.
    pub fn undo_latest_turn_snapshot(&mut self) {
        let active_tid = self.active_chat_thread_id();
        let latest = self
            .turn_files_by_msg
            .iter()
            .filter(|((tid, _), _)| tid == &active_tid)
            .max_by_key(|((_, idx), _)| *idx)
            .map(|((tid, idx), s)| (tid.clone(), *idx, s.clone()));
        let Some((tid, idx, summary)) = latest else {
            self.state.status_toast = Some("No pre-turn WIP snapshot available to undo".into());
            return;
        };
        let wt = std::path::PathBuf::from(&summary.worktree);
        match quel_core::undo_turn_snapshot(&wt, &summary.snapshot_ref) {
            Ok(msg) => {
                self.turn_files_by_msg.remove(&(tid, idx));
                self.side_panel = None;
                self.state.status_toast = Some(format!("✓ {msg}"));
            }
            Err(e) => {
                self.state.status_toast = Some(format!("Undo turn failed: {e}"));
            }
        }
    }

    pub fn active_chat_thread_id(&self) -> String {
        match &self.state.screen {
            Screen::DirectChat { bot_handle } => self.active_thread_key_for_bot(bot_handle),
            _ => "team".into(),
        }
    }

    pub fn active_worktree_path(&self) -> std::path::PathBuf {
        self.active_project_dir()
    }

    /// Handle keyboard navigation when the Right Side Panel (Diff or MCP Inspector) is open.
    pub fn handle_side_panel_key(&mut self, key: KeyEvent) -> bool {
        let Some(mut panel) = self.side_panel.take() else {
            return false;
        };
        match &mut panel {
            RightSidePanel::Diff(diff) => match key.code {
                KeyCode::Esc | KeyCode::Char('d') => {
                    self.state.status_toast = Some("Closed Diff Side Panel".into());
                    return true;
                }
                KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => {
                    if !diff.files.is_empty() {
                        diff.selected_file_idx = (diff.selected_file_idx + 1) % diff.files.len();
                        diff.reload_selected_hunks();
                    }
                }
                KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => {
                    if !diff.files.is_empty() {
                        diff.selected_file_idx =
                            (diff.selected_file_idx + diff.files.len() - 1) % diff.files.len();
                        diff.reload_selected_hunks();
                    }
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    diff.scroll_y = diff.scroll_y.saturating_add(3);
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    diff.scroll_y = diff.scroll_y.saturating_sub(3);
                }
                KeyCode::Char('y') => {
                    let text: String = diff
                        .hunks
                        .iter()
                        .flat_map(|h| std::iter::once(h.header.clone()).chain(h.lines.clone()))
                        .collect::<Vec<_>>()
                        .join("\n");
                    crate::clipboard::copy_to_clipboard(&text);
                    self.state.status_toast = Some("Copied file diff to clipboard".into());
                }
                KeyCode::Char('r') => {
                    if let Some(f) = diff.files.get(diff.selected_file_idx).cloned() {
                        match quel_core::revert_single_file(
                            &diff.worktree,
                            &diff.snapshot_ref,
                            &f.path,
                        ) {
                            Ok(()) => {
                                diff.files.remove(diff.selected_file_idx);
                                if diff.selected_file_idx >= diff.files.len()
                                    && !diff.files.is_empty()
                                {
                                    diff.selected_file_idx = diff.files.len() - 1;
                                }
                                diff.reload_selected_hunks();
                                self.state.status_toast = Some(format!("✓ Reverted `{}`", f.path));
                            }
                            Err(e) => {
                                self.state.status_toast = Some(format!("Revert failed: {e}"));
                            }
                        }
                    }
                }
                KeyCode::Char('u') => {
                    match quel_core::undo_turn_snapshot(&diff.worktree, &diff.snapshot_ref) {
                        Ok(msg) => {
                            self.state.status_toast = Some(format!("✓ {msg}"));
                            return true; // closes panel cleanly
                        }
                        Err(e) => {
                            self.state.status_toast = Some(format!("Undo turn failed: {e}"));
                        }
                    }
                }
                _ => {
                    self.side_panel = Some(panel);
                    return false;
                }
            },
            RightSidePanel::McpInspector(mcp) => match key.code {
                KeyCode::Esc | KeyCode::Char('i') => {
                    self.state.status_toast = Some("Closed MCP Data Inspector".into());
                    return true;
                }
                KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => {
                    if !mcp.cards.is_empty() {
                        mcp.selected_card_idx = (mcp.selected_card_idx + 1) % mcp.cards.len();
                        mcp.scroll_y = 0;
                    }
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    mcp.scroll_y = mcp.scroll_y.saturating_add(3);
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    mcp.scroll_y = mcp.scroll_y.saturating_sub(3);
                }
                KeyCode::Char('r') => {
                    mcp.show_raw_json = !mcp.show_raw_json;
                    mcp.scroll_y = 0;
                }
                KeyCode::Char('y') => {
                    if let Some(card) = mcp.cards.get(mcp.selected_card_idx) {
                        crate::clipboard::copy_to_clipboard(&card.redacted_payload);
                        self.state.status_toast = Some(format!(
                            "Copied redacted {} payload to clipboard",
                            card.display_name
                        ));
                    }
                }
                _ => {
                    self.side_panel = Some(panel);
                    return false;
                }
            },
        }
        self.side_panel = Some(panel);
        true
    }

    pub fn active_screen(&self) -> Screen {
        self.active_modal
            .clone()
            .unwrap_or_else(|| self.state.screen.clone())
    }

    /// Open a utility screen as a floating modal over the chat canvas.
    pub fn open_modal(&mut self, screen: Screen) {
        self.focus = FocusPane::Main;
        self.list_cursor = 0;
        if screen == Screen::DevStudio {
            self.studio_media_filter = StudioMediaFilter::FinalVideos;
        }
        if screen == Screen::Board {
            self.board_tab = BoardTab::NeedsYou;
            self.board_cursor = 0;
            self.board_diff_open = false;
            self.board_diff_scroll = 0;
        }
        self.active_modal = Some(screen);
        self.slash_popup_open = false;
        self.slash_explicitly_selected = false;
    }

    /// Close the active modal and return focus to the composer without touching chat state.
    pub fn close_modal(&mut self) {
        self.active_modal = None;
        self.focus = FocusPane::Composer;
    }

    pub fn command_palette_items(&self) -> Vec<CommandPaletteItem> {
        let mut items = Vec::new();
        for (screen, label, hint) in [
            (Screen::Skills, "Skills", "/skills"),
            (Screen::Plugins, "Plugins", "/plugins"),
            (Screen::Providers, "Providers", "/providers"),
            (Screen::Settings, "Settings", "/settings"),
            (Screen::Vault, "Vault", "/vault"),
            (Screen::Workflows, "Workflows", "/workflows"),
            (Screen::DevStudio, "Dev Studio", "/dev-studio"),
            (Screen::Connect, "Connect", "/connect"),
            (Screen::Board, "Board", "/board"),
            (Screen::Lessons, "Lessons", "/lessons"),
        ] {
            items.push(CommandPaletteItem {
                label: format!("Open {label}"),
                hint: hint.to_string(),
                action: CommandPaletteAction::OpenModal(screen),
            });
        }
        for bot in &self.state.bots {
            items.push(CommandPaletteItem {
                label: format!("Switch to {}", bot.handle),
                hint: "bot".into(),
                action: CommandPaletteAction::SwitchBot(bot.handle.clone()),
            });
        }
        items.push(CommandPaletteItem {
            label: "Toggle sidebar".into(),
            hint: "Ctrl+B".into(),
            action: CommandPaletteAction::ToggleSidebar,
        });
        items.push(CommandPaletteItem {
            label: "Toggle permission mode".into(),
            hint: "Shift+Tab".into(),
            action: CommandPaletteAction::TogglePermissionMode,
        });
        items.push(CommandPaletteItem {
            label: "New thread".into(),
            hint: "/thread new".into(),
            action: CommandPaletteAction::NewThread,
        });
        items
    }

    pub fn filtered_command_palette_items(&self) -> Vec<CommandPaletteItem> {
        let query = self.command_palette_query.trim().to_lowercase();
        self.command_palette_items()
            .into_iter()
            .filter(|item| {
                query.is_empty()
                    || fuzzy_subsequence(&query, &item.label.to_lowercase())
                    || fuzzy_subsequence(&query, &item.hint.to_lowercase())
            })
            .collect()
    }

    pub fn execute_command_palette_action(&mut self, action: CommandPaletteAction) {
        match action {
            CommandPaletteAction::OpenModal(screen) => {
                if screen == Screen::DevStudio {
                    self.refresh_studio_images();
                }
                self.open_modal(screen);
            }
            CommandPaletteAction::SwitchBot(handle) => {
                self.open_direct_chat(&handle);
                self.state.status_toast = Some(format!("Chatting with {handle}"));
            }
            CommandPaletteAction::ToggleSidebar => {
                self.sidebar_open = !self.sidebar_open;
                if !self.sidebar_open && self.focus == FocusPane::Sidebar {
                    self.focus = FocusPane::Composer;
                }
            }
            CommandPaletteAction::TogglePermissionMode => {
                let next = self.permission_mode.next();
                self.set_permission_mode(next);
                self.state.status_toast = Some(format!(
                    "Permission mode -> {}",
                    self.permission_mode.badge_label()
                ));
            }
            CommandPaletteAction::NewThread => self.create_workspace_thread(None),
        }
    }

    /// Thread id of the chat currently focused in the main pane.
    pub fn focused_thread_id(&self) -> Option<String> {
        match &self.state.screen {
            Screen::DirectChat { bot_handle } => Some(self.active_thread_key_for_bot(bot_handle)),
            Screen::TeamChat => Some("team".to_string()),
            _ => None,
        }
    }

    pub fn active_workspace_thread(&self) -> Option<(usize, &WorkspaceThread)> {
        self.workspace_threads
            .get(self.active_thread_idx)
            .map(|t| (self.active_thread_idx + 1, t))
    }

    pub fn active_thread_key_for_bot(&self, bot_handle: &str) -> String {
        self.workspace_threads
            .get(self.active_thread_idx)
            .map(|t| t.id.clone())
            .unwrap_or_else(|| format!("direct:{bot_handle}"))
    }

    pub fn create_workspace_thread(&mut self, title: Option<&str>) {
        let proj_path = self.active_project_dir().to_string_lossy().into_owned();
        let default_bot = self
            .resolved_active_bot()
            .unwrap_or_else(|| "@builder".to_string());
        let created = if let Some(store) = &self.store {
            store
                .create_workspace_thread(&proj_path, &default_bot, title)
                .ok()
        } else {
            None
        }
        .unwrap_or_else(|| {
            let n = self.workspace_threads.len() + 1;
            let clean = title
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("Thread #{n}"));
            WorkspaceThread {
                id: format!("thread:demo-{n}"),
                project_path: proj_path,
                default_bot_handle: default_bot.clone(),
                title: clean,
                owner_bot_id: default_bot.clone(),
                ..WorkspaceThread::default()
            }
        });
        let label = created.title.clone();
        self.workspace_threads.push(created);
        let new_idx = self.workspace_threads.len() - 1;
        self.switch_workspace_thread_by_index(new_idx);
        self.state.status_toast = Some(format!(
            "Created & switched to thread #{} ({label})",
            new_idx + 1
        ));
    }

    pub fn switch_workspace_thread_by_index(&mut self, idx: usize) {
        if idx >= self.workspace_threads.len() {
            return;
        }
        self.active_modal = None;
        self.active_thread_idx = idx;
        self.thread_switcher_cursor = idx;
        self.main_scroll = 0;
        self.auto_follow = true;
        // Keep a pending Warden approval when focus moves to another thread.
        // The inline card stays hidden unless the owning thread is focused, and
        // the top bar shows `[!] Needs You` instead of stealing composer focus.

        let bot_handle = self
            .resolved_active_bot()
            .unwrap_or_else(|| "@builder".to_string());
        if !matches!(self.state.screen, Screen::DirectChat { .. }) {
            self.state.screen = Screen::DirectChat {
                bot_handle: bot_handle.clone(),
            };
        }
        self.load_direct_history(&bot_handle);
        if let Some((num, t)) = self.active_workspace_thread() {
            self.state.status_toast = Some(format!("Switched to thread #{num} · {}", t.title));
        }
    }

    pub fn switch_workspace_thread(&mut self, target: &str) {
        let trimmed = target.trim();
        if let Ok(n) = trimmed.parse::<usize>()
            && n >= 1
            && n <= self.workspace_threads.len()
        {
            self.switch_workspace_thread_by_index(n - 1);
            return;
        }
        let lower = trimmed.to_lowercase();
        if let Some(idx) = self
            .workspace_threads
            .iter()
            .position(|t| t.id == trimmed || t.title.to_lowercase().contains(&lower))
        {
            self.switch_workspace_thread_by_index(idx);
        } else {
            self.state.status_toast = Some(format!("Thread not found: {trimmed}"));
        }
    }

    pub fn rename_active_workspace_thread(&mut self, new_title: &str) {
        let clean = new_title.trim();
        if clean.is_empty() {
            self.state.status_toast = Some("Usage: /thread rename <title>".into());
            return;
        }
        if let Some(t) = self.workspace_threads.get_mut(self.active_thread_idx) {
            t.title = clean.to_string();
            let tid = t.id.clone();
            if let Some(store) = &self.store {
                let _ = store.rename_workspace_thread(&tid, clean);
            }
            self.state.status_toast = Some(format!(
                "Renamed thread #{} -> {clean}",
                self.active_thread_idx + 1
            ));
        }
    }

    fn active_engine_thread_id(&self) -> Option<String> {
        match &self.state.screen {
            Screen::DirectChat { bot_handle } => Some(self.active_thread_key_for_bot(bot_handle)),
            Screen::TeamChat => Some("team".into()),
            _ => self.focused_thread_id(),
        }
    }

    fn reload_focused_thread_history(&mut self) {
        if let Screen::DirectChat { bot_handle } = self.state.screen.clone() {
            if let Some(tid) = self.active_engine_thread_id() {
                self.thread_messages_cache.remove(&tid);
            }
            self.load_direct_history(&bot_handle);
        }
    }

    pub fn delete_workspace_thread(&mut self, target: &str) {
        let trimmed = target.trim();
        if trimmed.is_empty() {
            self.state.status_toast = Some("Usage: /thread delete <id|name>".into());
            return;
        }
        let idx = if trimmed == "#1" {
            Some(0).filter(|i| *i < self.workspace_threads.len())
        } else if let Ok(n) = trimmed.trim_start_matches('#').parse::<usize>()
            && n >= 1
            && n <= self.workspace_threads.len()
        {
            Some(n - 1)
        } else {
            let lower = trimmed.to_lowercase();
            self.workspace_threads
                .iter()
                .position(|t| t.id == trimmed || t.title.eq_ignore_ascii_case(trimmed))
                .or_else(|| {
                    self.workspace_threads
                        .iter()
                        .position(|t| t.title.to_lowercase().contains(&lower))
                })
        };
        let Some(idx) = idx else {
            self.state.status_toast = Some(format!("Thread not found: {trimmed}"));
            return;
        };
        let target_thread = self.workspace_threads[idx].clone();
        let is_root_main = idx == 0
            || target_thread
                .id
                .strip_prefix("direct:")
                .is_some_and(|rest| !rest.is_empty() && !rest.contains(':'));
        if is_root_main {
            self.state.status_toast =
                Some("Cannot delete #1 main — use /thread reset to clear it".into());
            return;
        }
        if self.has_running_turn_in_thread(&target_thread.id) {
            self.cancel_thread_turn(&target_thread.id);
        }
        let was_active = idx == self.active_thread_idx;
        let bot = self
            .resolved_active_bot()
            .unwrap_or_else(|| "@builder".to_string());
        if let Some(store) = self.store.clone() {
            match store.delete_workspace_thread(&target_thread.id) {
                Ok(true) => {
                    self.reload_workspace_threads_for_bot(&bot);
                    if was_active {
                        self.reload_focused_thread_history();
                    }
                    self.state.status_toast =
                        Some(format!("Deleted thread · {}", target_thread.title));
                }
                Ok(false) => {
                    self.reload_workspace_threads_for_bot(&bot);
                    self.state.status_toast =
                        Some(format!("Thread not found: {}", target_thread.title));
                }
                Err(err) => {
                    self.state.status_toast = Some(err.to_string());
                }
            }
        } else {
            let prev_id = self
                .workspace_threads
                .get(self.active_thread_idx)
                .map(|t| t.id.clone());
            self.workspace_threads.remove(idx);
            self.active_thread_idx = prev_id
                .and_then(|prev| self.workspace_threads.iter().position(|t| t.id == prev))
                .unwrap_or(0);
            self.thread_switcher_cursor = self.active_thread_idx;
            self.state.status_toast = Some(format!("Deleted thread · {}", target_thread.title));
        }
    }

    pub fn fork_active_workspace_thread(&mut self, title: Option<&str>) {
        let Some(src) = self.active_engine_thread_id() else {
            self.state.status_toast = Some("Open a bot thread to fork".into());
            return;
        };
        let bot = self
            .resolved_active_bot()
            .unwrap_or_else(|| "@builder".to_string());
        if let Some(store) = self.store.clone() {
            let proj = self.active_project_dir().to_string_lossy().into_owned();
            match store.fork_workspace_thread_in_project(&src, &bot, title, Some(&proj)) {
                Ok(created) => {
                    self.reload_workspace_threads_for_bot(&bot);
                    if let Some(idx) = self
                        .workspace_threads
                        .iter()
                        .position(|t| t.id == created.id)
                    {
                        self.switch_workspace_thread_by_index(idx);
                    }
                    self.state.status_toast = Some(format!("Forked thread · {}", created.title));
                }
                Err(err) => {
                    self.state.status_toast = Some(format!("Fork failed: {err}"));
                }
            }
        } else {
            self.create_workspace_thread(title.or(Some("fork")));
        }
    }

    pub fn open_btw_workspace_thread(&mut self, title: Option<&str>) {
        let Some(src) = self.active_engine_thread_id() else {
            self.state.status_toast = Some("Open a bot thread for /thread btw".into());
            return;
        };
        let bot = self
            .resolved_active_bot()
            .unwrap_or_else(|| "@builder".to_string());
        let question = title
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("btw")
            .to_string();
        if let Some(store) = self.store.clone() {
            let proj = self.active_project_dir().to_string_lossy().into_owned();
            match store.create_btw_thread_in_project(&src, &bot, Some(&question), Some(&proj)) {
                Ok(created) => {
                    self.btw_card = Some(BtwCard {
                        question: question.clone(),
                        answer: String::new(),
                        parent_thread_id: src,
                        btw_thread_id: created.id.clone(),
                    });
                    self.state.status_toast = Some(format!("BTW card · {}", created.title));
                    if question != "btw" {
                        self.dispatch_btw_question(&created.id, &bot, &question);
                    }
                }
                Err(err) => {
                    self.state.status_toast = Some(format!("btw failed: {err}"));
                }
            }
        } else {
            let btw_thread_id = format!("btw:{src}");
            self.btw_card = Some(BtwCard {
                question: question.clone(),
                answer: String::new(),
                parent_thread_id: src,
                btw_thread_id: btw_thread_id.clone(),
            });
            self.state.status_toast = Some("BTW card".into());
            if question != "btw" {
                self.dispatch_btw_question(&btw_thread_id, &bot, &question);
            }
        }
    }

    pub fn close_btw_card(&mut self) {
        if self.btw_card.take().is_none() {
            return;
        }
        self.state.status_toast = Some("Closed BTW card".into());
    }

    pub fn pin_active_thread_message(&mut self, arg: &str, pinned: bool) {
        let Some(tid) = self.active_engine_thread_id() else {
            self.state.status_toast = Some("Open a thread to pin a message".into());
            return;
        };
        let trimmed = arg.trim();
        if let Some(store) = self.store.clone() {
            let result = if trimmed.is_empty() || trimmed.parse::<usize>().is_ok() {
                let idx = trimmed.parse::<usize>().unwrap_or(0);
                store.pin_visible_index(&tid, idx, pinned)
            } else if pinned {
                store.pin_thread_text(&tid, trimmed)
            } else {
                store.pin_visible_index(&tid, 0, false)
            };
            match result {
                Ok(seq) => {
                    self.reload_workspace_threads_for_active_project();
                    self.reload_focused_thread_history();
                    if pinned {
                        self.state.status_toast = Some(format!("Pin saved · seq {seq}"));
                    } else {
                        self.state.status_toast = Some(format!("Unpinned message seq {seq}"));
                    }
                }
                Err(err) => {
                    self.state.status_toast = Some(format!("Pin failed: {err}"));
                }
            }
        } else {
            self.state.status_toast = Some("Pin requires the live store".into());
        }
    }

    pub fn list_active_thread_pins(&mut self) {
        let Some(tid) = self.active_engine_thread_id() else {
            self.state.status_toast = Some("Open a thread to list pins".into());
            return;
        };
        let Some(store) = self.store.clone() else {
            self.state.status_toast = Some("Pins require the live store".into());
            return;
        };
        match store.list_pinned_messages(&tid) {
            Ok(pins) if pins.is_empty() => {
                self.state.status_toast = Some("No pins on this thread".into());
            }
            Ok(pins) => {
                let preview = pins
                    .iter()
                    .map(|m| m.body.chars().take(48).collect::<String>())
                    .collect::<Vec<_>>()
                    .join(" · ");
                self.state.status_toast = Some(format!("Pins ({}) · {preview}", pins.len()));
            }
            Err(err) => {
                self.state.status_toast = Some(format!("Pins failed: {err}"));
            }
        }
    }

    pub fn compact_active_workspace_thread(&mut self, arg: &str) {
        let Some(tid) = self.active_engine_thread_id() else {
            self.state.status_toast = Some("Open a thread to compact".into());
            return;
        };
        let keep = arg.trim().parse::<usize>().unwrap_or(8);
        if let Some(store) = self.store.clone() {
            match store.compact_thread_lossless(&tid, keep) {
                Ok(summary) => {
                    self.reload_workspace_threads_for_active_project();
                    self.reload_focused_thread_history();
                    let preview: String = summary.chars().take(48).collect();
                    self.state.status_toast = Some(if preview.is_empty() {
                        "Nothing to compact".into()
                    } else {
                        format!("Compacted losslessly · {preview}")
                    });
                }
                Err(err) => {
                    self.state.status_toast = Some(format!("Compact failed: {err}"));
                }
            }
        } else {
            self.state.status_toast = Some("Compact requires the live store".into());
        }
    }

    pub fn rewind_active_workspace_thread(&mut self, arg: &str) {
        let Some(tid) = self.active_engine_thread_id() else {
            self.state.status_toast = Some("Open a thread to rewind".into());
            return;
        };
        let idx = arg.trim().parse::<usize>().unwrap_or(0);
        if let Some(store) = self.store.clone() {
            match store.rewind_visible_index(&tid, idx) {
                Ok(n) => {
                    self.reload_focused_thread_history();
                    self.reload_workspace_threads_for_active_project();
                    self.state.status_toast =
                        Some(format!("Rewound thread · hid {n} later messages"));
                }
                Err(err) => {
                    self.state.status_toast = Some(format!("Rewind failed: {err}"));
                }
            }
        } else {
            self.state.status_toast = Some("Rewind requires the live store".into());
        }
    }

    pub fn export_active_workspace_thread(&mut self, arg: &str) {
        let Some(tid) = self.active_engine_thread_id() else {
            self.state.status_toast = Some("Open a thread to export".into());
            return;
        };
        let Some(store) = self.store.clone() else {
            self.state.status_toast = Some("Export requires the live store".into());
            return;
        };
        match store.export_thread_markdown(&tid) {
            Ok(export) => {
                let path = if arg.trim().is_empty() {
                    let safe: String = tid
                        .chars()
                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                        .collect();
                    self.active_project_dir()
                        .join(".quel")
                        .join("exports")
                        .join(format!("{safe}.md"))
                } else {
                    std::path::PathBuf::from(arg.trim())
                };
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                match std::fs::write(&path, export.markdown) {
                    Ok(()) => {
                        self.state.status_toast =
                            Some(format!("Exported thread to {}", path.display()));
                    }
                    Err(err) => {
                        self.state.status_toast = Some(format!("Export write failed: {err}"));
                    }
                }
            }
            Err(err) => {
                self.state.status_toast = Some(format!("Export failed: {err}"));
            }
        }
    }

    pub fn set_active_thread_mission(&mut self, mission_task_id: &str) {
        let clean = mission_task_id.trim();
        if clean.is_empty() {
            self.state.status_toast = Some("Usage: /thread mission <task-id>".into());
            return;
        }
        let Some(tid) = self.active_engine_thread_id() else {
            self.state.status_toast = Some("Open a thread to set mission_task_id".into());
            return;
        };
        if let Some(store) = self.store.clone() {
            match store.set_thread_mission_task_id(&tid, clean) {
                Ok(true) => {
                    if let Some(t) = self.workspace_threads.get_mut(self.active_thread_idx) {
                        t.mission_task_id = clean.to_string();
                    }
                    self.reload_workspace_threads_for_active_project();
                    self.state.status_toast = Some(format!("mission_task_id → {clean}"));
                }
                Ok(false) => {
                    self.state.status_toast = Some("Thread not found for mission update".into());
                }
                Err(err) => {
                    self.state.status_toast = Some(format!("Mission update failed: {err}"));
                }
            }
        } else if let Some(t) = self.workspace_threads.get_mut(self.active_thread_idx) {
            t.mission_task_id = clean.to_string();
            self.state.status_toast = Some(format!("mission_task_id → {clean}"));
        }
    }

    fn mission_runner(&self) -> Option<quel_core::MissionRunner> {
        let store = self.store.clone()?;
        let bot = self
            .resolved_active_bot()
            .unwrap_or_else(|| "@builder".to_string());
        Some(quel_core::MissionRunner::new(
            store,
            self.active_project_dir().to_string_lossy().into_owned(),
            &bot,
        ))
    }

    pub fn needs_you_label(&self) -> Option<String> {
        if self.pending_action_approval.is_some() || !self.pending_action_queue.is_empty() {
            return Some("NeedsYou · approval".into());
        }
        if let Some(reason) = &self.needs_you_reason {
            return Some(format!("NeedsYou · {reason}"));
        }
        None
    }

    /// Pending Warden approvals + NeedsYou/Failed mission tasks + unmerged finished worktrees.
    pub fn needs_you_count(&self) -> usize {
        self.board_items_for_tab(BoardTab::NeedsYou).len()
    }

    pub fn sync_needs_you_osc(&mut self) {
        let count = self.needs_you_count();
        if count > 0 {
            self.emit_osc(Osc7501State::NeedsApproval { count });
        } else if !self.is_busy() {
            self.emit_osc(Osc7501State::Idle);
        }
    }

    fn mission_status_eq(status: &str, expected: &str) -> bool {
        status.eq_ignore_ascii_case(expected)
    }

    fn project_missions_and_tasks(&self) -> (Vec<Mission>, Vec<MissionTask>) {
        let Some(store) = &self.store else {
            return (Vec::new(), Vec::new());
        };
        let proj = self.active_project_dir().to_string_lossy().into_owned();
        let missions = store.list_missions_for_project(&proj).unwrap_or_default();
        let tasks = store
            .list_mission_tasks_for_project(&proj)
            .unwrap_or_default();
        (missions, tasks)
    }

    fn thread_is_running(&self, thread_id: &str) -> bool {
        self.thread_runs.values().any(|r| r.thread_id == thread_id)
    }

    fn task_awaiting_merge(&self, task: &MissionTask) -> bool {
        if Self::mission_status_eq(&task.status, "review")
            || Self::mission_status_eq(&task.status, "needs_merge")
        {
            return true;
        }
        let race = !task.race_group.trim().is_empty();
        let finished_running = Self::mission_status_eq(&task.status, "running")
            && !self.thread_is_running(&task.thread_id);
        race && finished_running
    }

    pub fn board_items_for_tab(&self, tab: BoardTab) -> Vec<BoardItem> {
        let mut items = Vec::new();
        let (missions, tasks) = self.project_missions_and_tasks();
        match tab {
            BoardTab::NeedsYou => {
                if let Some(card) = &self.pending_action_approval {
                    items.push(self.board_item_from_approval(card, "pending"));
                }
                for (idx, card) in self.pending_action_queue.iter().enumerate() {
                    items.push(self.board_item_from_approval(card, &format!("queued-{idx}")));
                }
                for (idx, card) in self.pending_egress_queue.iter().enumerate() {
                    items.push(self.board_item_from_approval(card, &format!("egress-{idx}")));
                }
                for run in self.thread_runs.values() {
                    if let Some((req, _)) = &run.retry_request
                        && run.phase == LiveRunPhase::AwaitingWardenApproval
                        && self
                            .pending_action_approval
                            .as_ref()
                            .is_none_or(|c| c.thread_id != req.thread_id)
                        && self
                            .pending_action_queue
                            .iter()
                            .all(|c| c.thread_id != req.thread_id)
                    {
                        items.push(BoardItem {
                            id: format!("exec:{}", req.thread_id),
                            title: format!("{} · Warden exec approval", req.bot_handle),
                            detail: req.original_text.clone(),
                            thread_id: req.thread_id.clone(),
                            bot_handle: req.bot_handle.clone(),
                            kind: BoardItemKind::WardenApproval,
                            task_id: None,
                            diff_stat: String::new(),
                            test_badge: String::new(),
                        });
                    }
                }
                for task in &tasks {
                    if Self::mission_status_eq(&task.status, "needsyou")
                        || Self::mission_status_eq(&task.status, "needs_you")
                        || Self::mission_status_eq(&task.status, "failed")
                    {
                        items.push(BoardItem {
                            id: task.id.clone(),
                            title: format!("{} · {}", task.bot_handle, task.title),
                            detail: format!("status {}", task.status),
                            thread_id: task.thread_id.clone(),
                            bot_handle: task.bot_handle.clone(),
                            kind: BoardItemKind::MissionNeedsYou,
                            task_id: Some(task.id.clone()),
                            diff_stat: String::new(),
                            test_badge: String::new(),
                        });
                    } else if self.task_awaiting_merge(task) {
                        items.push(BoardItem {
                            id: task.id.clone(),
                            title: format!("{} · merge review", task.title),
                            detail: task.worktree_path.clone(),
                            thread_id: task.thread_id.clone(),
                            bot_handle: task.bot_handle.clone(),
                            kind: BoardItemKind::MergeReview,
                            task_id: Some(task.id.clone()),
                            diff_stat: self.board_stat(&task.id),
                            test_badge: String::new(),
                        });
                    }
                }
            }
            BoardTab::Active => {
                for run in self.thread_runs.values() {
                    let elapsed = run.started_at.elapsed().as_secs();
                    let phase = live_phase_board_label(run);
                    let cap = quel_core::PerBotCgroupLimits::DEFAULT;
                    items.push(BoardItem {
                        id: format!("run:{}", run.turn_id),
                        title: format!("{} · {phase}", run.bot_handle),
                        detail: format!(
                            "{elapsed}s · cgroup {}/{} MiB · {} tasks",
                            cap.memory_high_mb, cap.memory_max_mb, cap.tasks_max
                        ),
                        thread_id: run.thread_id.clone(),
                        bot_handle: run.bot_handle.clone(),
                        kind: BoardItemKind::Running,
                        task_id: None,
                        diff_stat: String::new(),
                        test_badge: String::new(),
                    });
                }
                for task in &tasks {
                    if Self::mission_status_eq(&task.status, "running")
                        && self.thread_is_running(&task.thread_id)
                    {
                        items.push(BoardItem {
                            id: task.id.clone(),
                            title: format!("{} · {}", task.bot_handle, task.title),
                            detail: "mission subtask running".into(),
                            thread_id: task.thread_id.clone(),
                            bot_handle: task.bot_handle.clone(),
                            kind: BoardItemKind::Running,
                            task_id: Some(task.id.clone()),
                            diff_stat: String::new(),
                            test_badge: String::new(),
                        });
                    }
                }
            }
            BoardTab::DraftsQueue => {
                for mission in &missions {
                    if Self::mission_status_eq(&mission.status, "draft")
                        || Self::mission_status_eq(&mission.status, "clarifying")
                    {
                        items.push(BoardItem {
                            id: mission.id.clone(),
                            title: format!("Draft · {}", mission.goal),
                            detail: mission.mode.clone(),
                            thread_id: String::new(),
                            bot_handle: mission.owner_bot_id.clone(),
                            kind: BoardItemKind::Draft,
                            task_id: None,
                            diff_stat: String::new(),
                            test_badge: String::new(),
                        });
                    }
                }
                for task in &tasks {
                    if Self::mission_status_eq(&task.status, "queued") {
                        items.push(BoardItem {
                            id: task.id.clone(),
                            title: format!("{} · {}", task.bot_handle, task.title),
                            detail: "queued for a concurrency slot".into(),
                            thread_id: task.thread_id.clone(),
                            bot_handle: task.bot_handle.clone(),
                            kind: BoardItemKind::Queued,
                            task_id: Some(task.id.clone()),
                            diff_stat: String::new(),
                            test_badge: String::new(),
                        });
                    }
                }
            }
            BoardTab::Done => {
                for task in &tasks {
                    if Self::mission_status_eq(&task.status, "done") {
                        items.push(BoardItem {
                            id: task.id.clone(),
                            title: format!("{} · {}", task.bot_handle, task.title),
                            detail: task.worktree_path.clone(),
                            thread_id: task.thread_id.clone(),
                            bot_handle: task.bot_handle.clone(),
                            kind: BoardItemKind::Done,
                            task_id: Some(task.id.clone()),
                            diff_stat: self.board_stat(&task.id),
                            test_badge: "tests ?".into(),
                        });
                    }
                }
            }
        }
        items
    }

    fn board_item_from_approval(&self, card: &PendingActionApproval, suffix: &str) -> BoardItem {
        let risk = risk_card_for_pending(card);
        BoardItem {
            id: format!("approval:{}:{suffix}", card.thread_id),
            title: risk.action_summary.clone(),
            detail: risk.blocked_reason.clone(),
            thread_id: card.thread_id.clone(),
            bot_handle: card.bot_handle.clone(),
            kind: BoardItemKind::WardenApproval,
            task_id: None,
            diff_stat: String::new(),
            test_badge: String::new(),
        }
    }

    fn board_stat(&self, id: &str) -> String {
        self.board_preview
            .as_ref()
            .filter(|p| p.task_id() == id)
            .map(|p| format!("{} diff lines", p.patch().lines().count()))
            .unwrap_or_default()
    }

    fn git_permit(
        &mut self,
        write: bool,
    ) -> Option<quel_core::runtime::exec_gate::HeavyExecPermit> {
        if write
            && !matches!(
                self.effective_permission_mode(),
                PermissionMode::AutoAcceptEdits | PermissionMode::FullAccess
            )
        {
            self.state.status_toast = Some("Git mutation requires edit permission".into());
            return None;
        }
        let permit = quel_core::runtime::exec_gate::global_heavy_exec_gate().try_git_permit();
        if permit.is_none() {
            self.state.status_toast = Some("Build slot unavailable".into());
        }
        permit
    }

    fn toggle_board_preview(&mut self) {
        self.board_preview = None;
        self.board_diff_open = !self.board_diff_open;
        self.board_diff_scroll = 0;
        if !self.board_diff_open {
            return;
        }
        let Some(_permit) = self.git_permit(false) else {
            return;
        };
        let Some(id) = self.selected_board_item().and_then(|item| item.task_id) else {
            return;
        };
        let Some(runner) = self.mission_runner() else {
            return;
        };
        let Ok(tasks) = runner
            .store
            .list_mission_tasks_for_project(&runner.project_path)
        else {
            return;
        };
        let Some(task) = tasks.iter().find(|t| t.id == id) else {
            return;
        };
        match runner.preview_race(&task.mission_id, &id) {
            Ok(p) => {
                self.board_preview = Some(p);
                self.state.status_toast = Some("Review diff · m to merge".into());
            }
            Err(e) => self.state.status_toast = Some(format!("Preview refused: {e}")),
        }
    }

    pub fn selected_board_item(&self) -> Option<BoardItem> {
        self.board_items_for_tab(self.board_tab)
            .into_iter()
            .nth(self.board_cursor)
    }

    pub fn jump_to_board_item(&mut self) {
        let Some(item) = self.selected_board_item() else {
            return;
        };
        self.close_modal();
        if !item.bot_handle.is_empty() {
            self.open_direct_chat(&item.bot_handle);
        }
        if !item.thread_id.is_empty()
            && let Some(idx) = self
                .workspace_threads
                .iter()
                .position(|t| t.id == item.thread_id)
        {
            self.switch_workspace_thread_by_index(idx);
        }
        self.focus = FocusPane::Composer;
    }

    pub fn resolve_board_approval(&mut self, choice: u8) {
        let Some(item) = self.selected_board_item() else {
            return;
        };
        if item.kind != BoardItemKind::WardenApproval {
            return;
        }
        if self
            .pending_action_approval
            .as_ref()
            .is_some_and(|c| c.thread_id != item.thread_id)
        {
            if let Some(pos) = self
                .pending_action_queue
                .iter()
                .position(|c| c.thread_id == item.thread_id)
            {
                let selected = self.pending_action_queue.remove(pos).unwrap();
                if let Some(current) = self.pending_action_approval.replace(selected) {
                    self.pending_action_queue.push_front(current);
                }
            } else if let Some(pos) = self
                .pending_egress_queue
                .iter()
                .position(|c| c.thread_id == item.thread_id)
            {
                let selected = self.pending_egress_queue.remove(pos).unwrap();
                if let Some(current) = self.pending_action_approval.replace(selected) {
                    self.pending_egress_queue.push_front(current);
                }
            }
        }
        if choice == 3 {
            self.begin_reject_with_reason();
        } else {
            self.resolve_inline_action_approval(choice);
        }
        self.sync_needs_you_osc();
        let len = self.board_items_for_tab(self.board_tab).len();
        if self.board_cursor >= len {
            self.board_cursor = len.saturating_sub(1);
        }
    }

    pub fn merge_selected_board_worktree(&mut self) {
        let Some(item) = self.selected_board_item() else {
            return;
        };
        if item.kind != BoardItemKind::MergeReview {
            self.state.status_toast = Some("Select a completed split worktree to merge".into());
            return;
        }
        if !self.board_diff_open {
            self.toggle_board_preview();
            return;
        }
        self.board_diff_open = false;
        let Some(preview) = self
            .board_preview
            .take()
            .filter(|p| Some(p.task_id()) == item.task_id.as_deref())
        else {
            self.state.status_toast = Some("Preview required".into());
            return;
        };
        let Some(_permit) = self.git_permit(true) else {
            return;
        };
        let Some(runner) = self.mission_runner() else {
            return;
        };
        self.state.status_toast = Some(match runner.apply_race(preview) {
            Ok(task) => format!("Merged winner {}", task.title),
            Err(e) => format!("Merge refused: {e}"),
        });
        self.sync_needs_you_osc();
    }

    pub fn abort_selected_board_worker(&mut self) {
        let Some(item) = self.selected_board_item() else {
            return;
        };
        if !item.thread_id.is_empty() {
            self.cancel_thread_turn(&item.thread_id);
        }
        if let (Some(store), Some(task_id)) = (&self.store, item.task_id.as_deref()) {
            let _ = store.update_mission_task_status(task_id, "aborted");
        }
        self.sync_needs_you_osc();
        self.state.status_toast = Some(format!("Aborted {}", item.title));
    }

    pub fn mark_mission_task_for_thread(&self, thread_id: &str, status: &str) {
        let Some(store) = &self.store else {
            return;
        };
        let proj = self.active_project_dir().to_string_lossy().into_owned();
        if let Ok(tasks) = store.list_mission_tasks_for_project(&proj) {
            for task in tasks {
                if task.thread_id == thread_id
                    && !Self::mission_status_eq(&task.status, "done")
                    && !Self::mission_status_eq(&task.status, "aborted")
                {
                    let next = if status == "review" && !task.race_group.is_empty() {
                        "review"
                    } else {
                        status
                    };
                    let _ = store.update_mission_task_status(&task.id, next);
                }
            }
        }
    }

    /// Mark a mission worker task complete and roll up a concise summary onto the parent thread.
    pub fn complete_mission_task_for_thread(
        &mut self,
        thread_id: &str,
        status: &str,
        summary: &str,
    ) {
        self.mark_mission_task_for_thread(thread_id, status);
        let Some(store) = self.store.clone() else {
            return;
        };
        let proj = self.active_project_dir().to_string_lossy().into_owned();
        let Ok(tasks) = store.list_mission_tasks_for_project(&proj) else {
            return;
        };
        let Some(task) = tasks.into_iter().find(|t| t.thread_id == thread_id) else {
            return;
        };
        let Ok(Some(worker_thread)) = store.get_workspace_thread(thread_id) else {
            return;
        };
        let parent_id = worker_thread.parent_thread_id.trim().to_string();
        if parent_id.is_empty() || parent_id == thread_id {
            return;
        }
        let clipped: String = summary.trim().chars().take(360).collect();
        let rollup_body = format!(
            "[Worker summary · {} ({})] {}",
            task.title,
            task.bot_handle,
            if clipped.is_empty() {
                "Finished turn (ready for review)."
            } else {
                clipped.as_str()
            }
        );
        let rollup_msg = quel_core::ChatMessage {
            sender: format!("Worker {}", task.title),
            handle: task.bot_handle.clone(),
            timestamp: "now".into(),
            body: rollup_body,
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: false,
        };
        let _ = store.append_message(&parent_id, "direct", &rollup_msg, None);
        self.thread_messages_cache
            .entry(parent_id.clone())
            .or_default()
            .push(rollup_msg.clone());
        if self.thread_matches_active_direct(&parent_id) {
            self.state.direct_messages.push(rollup_msg);
        }
    }

    pub fn handle_mission_command(&mut self, arg: Option<&str>, tail: &str) {
        match arg.map(|s| s.to_ascii_lowercase()).as_deref() {
            None => {
                self.mission_picker_open = true;
                self.mission_picker_cursor = 0;
                self.state.status_toast =
                    Some("Mission modes · 1-6 or ↑↓ Enter · Esc close".into());
            }
            Some("lock") => self.lock_active_mission(),
            Some("run") => self.run_locked_mission_split(None),
            Some("brief") => self.show_mission_brief(),
            Some("goal") => {
                self.start_mission_mode(quel_core::MissionMode::Build, tail);
                self.show_mission_brief();
            }
            Some("pin") => self.pin_active_thread_message(tail, true),
            Some(mode) if quel_core::MissionMode::parse(mode).is_some() => {
                let parsed = quel_core::MissionMode::parse(mode).unwrap();
                self.start_mission_mode(parsed, tail);
            }
            Some(other) => {
                let goal = if tail.trim().is_empty() {
                    other.to_string()
                } else {
                    format!("{other} {}", tail.trim())
                };
                self.start_modeless_mission(&goal);
            }
        }
    }

    pub fn active_mission_ability_badge(&self) -> Option<String> {
        let id = self.active_mission_id.as_deref()?;
        let store = self.store.as_ref()?;
        let mission = store.get_mission(id).ok().flatten()?;
        if mission.status == "done" || mission.status == "aborted" {
            return None;
        }
        let ability = quel_core::abilities::AbilityKind::from_mode_str(&mission.mode);
        Some(ability.badge().to_string())
    }

    pub fn start_mission_mode(&mut self, mode: quel_core::MissionMode, goal: &str) {
        self.mission_picker_open = false;
        if !matches!(self.state.screen, Screen::DirectChat { .. })
            && let Some(bot) = self.resolved_active_bot()
        {
            self.open_direct_chat(&bot);
        }
        let effective_goal = if goal.trim().is_empty() && mode == quel_core::MissionMode::Review {
            "Review the entire codebase for bugs, edge cases, panics, and test gaps"
        } else {
            goal.trim()
        };
        let Some(runner) = self.mission_runner() else {
            self.state.status_toast = Some("Mission requires the live store".into());
            return;
        };
        match runner.start(mode, effective_goal) {
            Ok(mission) => {
                self.active_mission_id = Some(mission.id.clone());
                self.mission_brief_open = false;
                if mode == quel_core::MissionMode::Unsure && mission.goal.trim().is_empty() {
                    self.mission_clarify_id = Some(mission.id.clone());
                    self.focus = FocusPane::Composer;
                    self.state.status_toast =
                        Some("Brainstorm · type your idea in the composer and press Enter".into());
                } else {
                    self.mission_clarify_id = None;
                    self.sync_mission_non_goal_pins(&mission);
                    self.execute_active_mission_ability();
                }
            }
            Err(err) => {
                self.state.status_toast = Some(format!("Mission failed: {err}"));
            }
        }
    }

    fn sync_mission_non_goal_pins(&mut self, mission: &quel_core::Mission) {
        if let (Some(store), Some(tid)) = (self.store.clone(), self.active_engine_thread_id()) {
            let _ = store.unpin_mission_non_goals(&tid);
            let existing_pins: Vec<String> = store
                .list_pinned_messages(&tid)
                .unwrap_or_default()
                .into_iter()
                .map(|m| m.body)
                .collect();
            for ng in &mission.non_goals {
                let pin_text = format!("Non-Goal: {ng}");
                if !existing_pins.iter().any(|p| p == &pin_text) {
                    let _ = store.pin_thread_text(&tid, &pin_text);
                }
            }
            self.reload_workspace_threads_for_active_project();
            self.reload_focused_thread_history();
        }
    }

    pub fn execute_active_mission_ability(&mut self) {
        let Some(id) = self.active_mission_id.clone() else {
            self.state.status_toast = Some("No active mission · /mission first".into());
            return;
        };
        let Some(store) = self.store.clone() else {
            return;
        };
        let Ok(Some(mission)) = store.get_mission(&id) else {
            self.state.status_toast = Some("Active mission not found".into());
            return;
        };
        let ability = quel_core::abilities::AbilityKind::from_mode_str(&mission.mode);
        let proj = self.active_project_dir().to_string_lossy().into_owned();
        let dossier = quel_core::abilities::run_ability_preflight(&proj, ability);
        self.dispatch_mission_ability_turn(&mission, &dossier);
        self.state.status_toast = Some(format!(
            "{} · static preflight ({} findings) · running on active thread",
            ability.badge(),
            dossier.static_findings.len()
        ));
    }

    pub fn handle_ask_card_choice(&mut self, idx: usize, chosen_text: String) {
        if let (Some(id), Some(store)) = (self.active_mission_id.clone(), self.store.clone())
            && let Ok(Some(mut mission)) = store.get_mission(&id)
        {
            if mission.mode == "unsure" {
                let next_mode = if chosen_text.to_ascii_lowercase().contains("fix") {
                    quel_core::MissionMode::Fix
                } else {
                    quel_core::MissionMode::Build
                };
                mission.mode = next_mode.as_str().into();
                mission.goal = chosen_text.trim().to_string();
                mission.done_checks =
                    quel_core::orchestrator::mission::default_done_checks(next_mode, &mission.goal);
                mission.non_goals =
                    quel_core::orchestrator::mission::default_non_goals(next_mode, &mission.goal);
                mission.locked = true;
                mission.status = "locked".into();
                mission.updated_at = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                mission.brief =
                    quel_core::orchestrator::mission::format_mission_brief(&mission, &[]);
                let _ = store.update_mission(&mission);
                self.mission_clarify_id = None;
                self.sync_mission_non_goal_pins(&mission);
                self.execute_active_mission_ability();
                return;
            }
            if mission.mode == "review" {
                if idx == 2 || chosen_text.to_ascii_lowercase().starts_with("done") {
                    mission.status = "done".into();
                    mission.updated_at = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs() as i64)
                        .unwrap_or(0);
                    let _ = store.update_mission(&mission);
                    self.active_mission_id = None;
                    self.state.status_toast = Some("Review complete".into());
                    return;
                }
                let next_mode = quel_core::MissionMode::Fix;
                mission.mode = next_mode.as_str().into();
                mission.goal = chosen_text.trim().to_string();
                mission.done_checks =
                    quel_core::orchestrator::mission::default_done_checks(next_mode, &mission.goal);
                mission.non_goals =
                    quel_core::orchestrator::mission::default_non_goals(next_mode, &mission.goal);
                mission.locked = true;
                mission.status = "locked".into();
                mission.updated_at = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                mission.brief =
                    quel_core::orchestrator::mission::format_mission_brief(&mission, &[]);
                let _ = store.update_mission(&mission);
                self.sync_mission_non_goal_pins(&mission);
                self.execute_active_mission_ability();
                return;
            }
        }
        self.state.status_toast = Some(format!("Answered [{}]: {chosen_text}", idx + 1));
        self.send_chat_message(chosen_text);
    }

    pub fn clarify_active_mission(&mut self, answer: &str) -> bool {
        let Some(id) = self.mission_clarify_id.clone() else {
            return false;
        };
        let Some(runner) = self.mission_runner() else {
            return false;
        };
        match runner.clarify(&id, answer) {
            Ok(mission) => {
                self.mission_clarify_id = None;
                self.mission_brief_open = false;
                self.active_mission_id = Some(mission.id.clone());
                self.sync_mission_non_goal_pins(&mission);
                self.execute_active_mission_ability();
                true
            }
            Err(err) => {
                self.state.status_toast = Some(format!("Clarify failed: {err}"));
                true
            }
        }
    }

    fn lock_active_mission(&mut self) {
        let Some(id) = self.active_mission_id.clone() else {
            self.state.status_toast = Some("No active mission · /mission first".into());
            return;
        };
        let Some(runner) = self.mission_runner() else {
            return;
        };
        match runner.lock(&id) {
            Ok(mission) => {
                self.sync_mission_non_goal_pins(&mission);
                self.state.status_toast = Some(format!(
                    "Mission locked · {} · {} non-goals pinned",
                    mission.goal,
                    mission.non_goals.len()
                ));
            }
            Err(err) => {
                self.state.status_toast = Some(format!("Lock failed: {err}"));
            }
        }
    }

    fn show_mission_brief(&mut self) {
        let Some(id) = self.active_mission_id.clone() else {
            self.state.status_toast = Some("No active mission".into());
            return;
        };
        if let Some(store) = &self.store
            && let Ok(Some(mission)) = store.get_mission(&id)
        {
            let tasks = store.list_mission_tasks(&id).unwrap_or_default();
            let brief = quel_core::orchestrator::mission::format_mission_brief(&mission, &tasks);
            self.mission_brief_open = true;
            self.state.status_toast = Some(format!(
                "Mission Brief · {}",
                brief.lines().take(3).collect::<Vec<_>>().join(" · ")
            ));
        }
    }

    pub fn confirm_mission_brief_split(&mut self) {
        if !self.mission_brief_open {
            return;
        }
        self.mission_brief_open = false;
        if let Some(clarify_id) = self.mission_clarify_id.clone() {
            let has_goal = self
                .store
                .as_ref()
                .and_then(|s| s.get_mission(&clarify_id).ok().flatten())
                .is_some_and(|m| !m.goal.trim().is_empty());
            if !has_goal {
                self.focus = FocusPane::Composer;
                self.state.status_toast =
                    Some("Type your goal in the composer and press Enter to start working".into());
                return;
            }
            self.mission_clarify_id = None;
        }
        self.lock_active_mission();
        self.execute_active_mission_ability();
    }

    pub fn handle_split_command(&mut self, arg: Option<&str>, tail: &str) {
        match arg.map(|s| s.to_ascii_lowercase()).as_deref() {
            None => self.run_locked_mission_split(None),
            Some("status") => self.split_status(),
            Some("race") => self.split_race(tail),
            Some("merge") => self.split_merge(tail),
            Some("abort") => self.split_abort(),
            Some(spec) if spec.contains('|') || tail.contains('|') => {
                let raw = if tail.is_empty() {
                    spec.to_string()
                } else {
                    format!("{spec} {tail}")
                };
                self.run_locked_mission_split(Some(raw.trim()));
            }
            Some(other) => {
                self.state.status_toast = Some(format!(
                    "Unknown /split '{other}' · a|b, race, status, merge, abort"
                ));
            }
        }
    }

    fn run_locked_mission_split(&mut self, tracks: Option<&str>) {
        let Some(_permit) = self.git_permit(true) else {
            return;
        };
        let Some(id) = self.active_mission_id.clone() else {
            self.state.status_toast = Some("Lock a mission before /split".into());
            return;
        };
        let Some(runner) = self.mission_runner() else {
            return;
        };
        let src = self
            .active_engine_thread_id()
            .unwrap_or_else(|| "direct:@builder".into());
        if let Some(store) = &self.store
            && store.get_workspace_thread(&src).ok().flatten().is_none()
        {
            let bot = self
                .resolved_active_bot()
                .unwrap_or_else(|| "@builder".into());
            let _ = store.ensure_default_workspace_thread(
                &self.active_project_dir().to_string_lossy(),
                &bot,
            );
            // Fork needs a concrete source row; seed the focused direct thread if missing.
            let seed = quel_core::ChatMessage {
                sender: "Quel".into(),
                handle: "@quel".into(),
                timestamp: "now".into(),
                body: "mission split source".into(),
                thinking: None,
                thinking_expanded: false,
                tool_calls: Vec::new(),
                duration_ms: None,
                ask_card: None,
                is_user: false,
            };
            let _ = store.append_message(&src, "direct", &seed, None);
        }
        let bot = self
            .resolved_active_bot()
            .unwrap_or_else(|| "@builder".into());
        let mission_goal = self
            .store
            .as_ref()
            .and_then(|s| s.get_mission(&id).ok().flatten())
            .map(|m| m.goal)
            .unwrap_or_else(|| "mission".into());
        let pairs: Vec<(String, String, String)> = if let Some(raw) = tracks {
            raw.split('|')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .enumerate()
                .map(|(i, title)| {
                    let inferred = infer_file_scope_from_track(title)
                        .unwrap_or_else(|| format!("scope-{}", i + 1));
                    (title.to_string(), bot.clone(), inferred)
                })
                .collect()
        } else {
            vec![
                (
                    format!("implement: {mission_goal}"),
                    bot.clone(),
                    "scope-a".into(),
                ),
                (
                    format!("verify: {mission_goal}"),
                    bot.clone(),
                    "scope-b".into(),
                ),
            ]
        };
        match runner.split_with_forks(&id, &src, &pairs) {
            Ok(tasks) => {
                if let Some(mission) = self
                    .store
                    .as_ref()
                    .and_then(|s| s.get_mission(&id).ok().flatten())
                {
                    for task in &tasks {
                        self.dispatch_mission_task_turn(task, &mission);
                    }
                }
                self.reload_workspace_threads_for_active_project();
                self.state.status_toast = Some(format!(
                    "Split into {} isolated worktrees · dispatched · max {} workers",
                    tasks.len(),
                    quel_core::max_parallel_bots()
                ));
            }
            Err(err) => {
                self.state.status_toast = Some(format!("Split failed: {err}"));
            }
        }
    }

    fn split_race(&mut self, goal: &str) {
        let Some(_permit) = self.git_permit(true) else {
            return;
        };
        let Some(id) = self.active_mission_id.clone() else {
            self.state.status_toast = Some("Lock a mission before /split race".into());
            return;
        };
        if !goal.trim().is_empty()
            && let Some(store) = &self.store
            && let Ok(Some(mut mission)) = store.get_mission(&id)
        {
            mission.goal = goal.trim().to_string();
            let _ = store.update_mission(&mission);
        }
        let Some(runner) = self.mission_runner() else {
            return;
        };
        let src = self
            .active_engine_thread_id()
            .unwrap_or_else(|| "direct:@builder".into());
        if let Some(store) = &self.store
            && store.get_workspace_thread(&src).ok().flatten().is_none()
        {
            let seed = quel_core::ChatMessage {
                sender: "Quel".into(),
                handle: "@quel".into(),
                timestamp: "now".into(),
                body: "mission race source".into(),
                thinking: None,
                thinking_expanded: false,
                tool_calls: Vec::new(),
                duration_ms: None,
                ask_card: None,
                is_user: false,
            };
            let _ = store.append_message(&src, "direct", &seed, None);
        }
        let mut bots: Vec<String> = self
            .state
            .bots
            .iter()
            .map(|b| b.handle.clone())
            .take(quel_core::max_parallel_bots())
            .collect();
        if bots.is_empty()
            && let Some(active) = self.resolved_active_bot()
        {
            bots.push(active);
        }
        match runner.start_race(&id, &src, &bots) {
            Ok(tasks) => {
                if let Some(mission) = self
                    .store
                    .as_ref()
                    .and_then(|s| s.get_mission(&id).ok().flatten())
                {
                    for task in &tasks {
                        self.dispatch_mission_task_turn(task, &mission);
                    }
                }
                self.reload_workspace_threads_for_active_project();
                self.needs_you_reason = Some("merge review".into());
                self.sync_needs_you_osc();
                self.state.status_toast = Some(format!(
                    "Race started · {} worktrees · dispatched · /split merge <task>",
                    tasks.len()
                ));
            }
            Err(err) => {
                self.state.status_toast = Some(format!("Race failed: {err}"));
            }
        }
    }

    fn split_status(&mut self) {
        let Some(id) = self.active_mission_id.clone() else {
            self.state.status_toast = Some("No active mission".into());
            return;
        };
        if let Some(store) = &self.store {
            let tasks = store.list_mission_tasks(&id).unwrap_or_default();
            let summary = if tasks.is_empty() {
                "No split tasks".into()
            } else {
                tasks
                    .iter()
                    .map(|t| format!("{}:{}", t.title, t.status))
                    .collect::<Vec<_>>()
                    .join(" · ")
            };
            let heavy = quel_core::global_heavy_exec_gate().status();
            self.state.status_toast = Some(format!(
                "{summary} · max {} concurrency · {heavy}",
                quel_core::max_parallel_bots()
            ));
        }
    }

    fn split_merge(&mut self, winner: &str) {
        let Some(_permit) = self.git_permit(true) else {
            return;
        };
        let Some(id) = self.active_mission_id.clone() else {
            self.state.status_toast = Some("No active mission".into());
            return;
        };
        let Some(runner) = self.mission_runner() else {
            return;
        };
        let pick = if winner.trim().is_empty() {
            self.store
                .as_ref()
                .and_then(|s| s.list_mission_tasks(&id).ok())
                .and_then(|t| t.first().map(|x| x.id.clone()))
                .unwrap_or_default()
        } else {
            winner.trim().to_string()
        };
        match runner.merge_race(&id, &pick) {
            Ok(task) => {
                self.needs_you_reason = None;
                self.sync_needs_you_osc();
                self.state.status_toast = Some(format!("Merged winner {}", task.title));
            }
            Err(err) => {
                self.state.status_toast = Some(format!("Merge failed: {err}"));
            }
        }
    }

    fn split_abort(&mut self) {
        let permit = self.git_permit(true);
        let Some(id) = self.active_mission_id.clone() else {
            self.state.status_toast = Some("No active mission".into());
            return;
        };
        if let Some(runner) = self.mission_runner() {
            if let Err(e) = runner.cancel(&id, permit.is_some()) {
                self.state.status_toast = Some(format!("Cancel failed: {e}"));
                return;
            }
            if let Ok(tasks) = runner.store.list_mission_tasks(&id) {
                for task in tasks {
                    self.cancel_thread_turn(&task.thread_id);
                }
            }
            self.needs_you_reason = None;
            self.sync_needs_you_osc();
            self.state.status_toast = Some("Mission aborted".into());
        }
    }
}

fn infer_file_scope_from_track(title: &str) -> Option<String> {
    let tokens: Vec<String> = title
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| matches!(c, ',' | ';' | ':' | '(' | ')' | '`' | '\'' | '"'))
        })
        .filter(|w| {
            w.contains('/')
                || w.ends_with(".rs")
                || w.ends_with(".toml")
                || w.ends_with(".md")
                || w.ends_with(".ts")
                || w.ends_with(".py")
                || w.ends_with(".json")
        })
        .map(str::to_string)
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(", "))
    }
}

impl App {
    pub fn set_timed_toast(&mut self, msg: impl Into<String>, dur: std::time::Duration) {
        self.state.status_toast = Some(msg.into());
        self.toast_expires_at = Some(std::time::Instant::now() + dur);
    }

    pub fn expire_toast_if_needed(&mut self) -> bool {
        if let Some(deadline) = self.toast_expires_at
            && std::time::Instant::now() >= deadline
        {
            self.toast_expires_at = None;
            self.state.status_toast = None;
            return true;
        }
        false
    }

    pub fn advance_spinner(&mut self) {
        if !self.is_busy() {
            return;
        }
        self.spinner_tick = self.spinner_tick.wrapping_add(1);
        for run in self.thread_runs.values_mut() {
            run.spinner_tick = run.spinner_tick.wrapping_add(1);
        }
        if self.active_studio_job.as_ref().is_some_and(|j| !j.finished) {
            self.sync_studio_job_message();
        }
    }

    pub fn rotate_tip(&mut self) {
        self.tip_index = (self.tip_index + 1) % FOOTER_TIPS.len();
    }

    pub fn current_footer_tip(&self) -> &'static str {
        FOOTER_TIPS[self.tip_index % FOOTER_TIPS.len()]
    }

    pub fn spinner_glyph(&self) -> &'static str {
        const FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
        FRAMES[self.spinner_tick % FRAMES.len()]
    }

    pub fn delete_bot_by_handle(&mut self, raw_handle: &str) {
        let handle = if raw_handle.starts_with('@') {
            raw_handle.to_string()
        } else {
            format!("@{raw_handle}")
        };
        let before = self.state.bots.len();
        self.state.bots.retain(|b| b.handle != handle);
        if let Some(store) = &self.store {
            let _ = store.delete_bot(&handle);
        }
        let removed_ids: Vec<String> = self
            .workspace_threads
            .iter()
            .filter(|t| {
                quel_core::store::thread_belongs_to_bot(
                    &t.id,
                    &t.owner_bot_id,
                    &t.default_bot_handle,
                    &handle,
                )
            })
            .map(|t| t.id.clone())
            .collect();
        self.workspace_threads.retain(|t| {
            !quel_core::store::thread_belongs_to_bot(
                &t.id,
                &t.owner_bot_id,
                &t.default_bot_handle,
                &handle,
            )
        });
        for tid in &removed_ids {
            self.thread_messages_cache.remove(tid);
            self.thread_artifacts_cache.remove(tid);
            self.unread_threads.remove(tid);
            self.thread_allowlists.remove(tid);
        }
        if let Some(proj) = self.state.projects.get_mut(self.active_project_idx) {
            proj.active_bots = self.state.bots.len();
        }
        if self.state.bots.len() < before {
            // Cancel any running turns for this bot and clean up caches/unread badges/active_bot.
            let direct_tid = format!("direct:{handle}");
            if self.has_running_turn_in_thread(&direct_tid) {
                self.cancel_thread_turn(&direct_tid);
            }
            let bot_turn_tids: Vec<String> = self
                .thread_runs
                .values()
                .filter(|r| r.bot_handle == handle)
                .map(|r| r.thread_id.clone())
                .collect();
            for tid in bot_turn_tids {
                self.cancel_thread_turn(&tid);
            }
            self.thread_messages_cache.remove(&direct_tid);
            self.thread_artifacts_cache.remove(&direct_tid);
            self.unread_threads.remove(&direct_tid);
            self.sequential_bot_queue
                .retain(|(_, bot, _)| bot != &handle);
            if self.active_bot.as_deref() == Some(handle.as_str()) {
                self.active_bot = self.state.bots.first().map(|b| b.handle.clone());
                if let Some(store) = &self.store {
                    if let Some(next) = &self.active_bot {
                        let _ = store.set_setting("last_active_bot", next);
                    } else {
                        let _ = store.delete_setting("last_active_bot");
                    }
                }
            }
            if let Some(next) = self.active_bot.clone() {
                self.reload_workspace_threads_for_bot(&next);
            } else {
                self.workspace_threads.clear();
                self.active_thread_idx = 0;
                self.thread_switcher_cursor = 0;
            }
            if matches!(&self.state.screen, Screen::DirectChat { bot_handle } if bot_handle == &handle)
            {
                self.state.direct_messages.clear();
                self.state.screen = Screen::Entry;
            }
            if self.store.is_some() && self.state.bots.is_empty() {
                self.first_run_setup = true;
            }
            self.state.status_toast = Some(format!("Deleted {handle} and its threads"));
        } else if !removed_ids.is_empty() {
            self.active_thread_idx = self
                .active_thread_idx
                .min(self.workspace_threads.len().saturating_sub(1));
            self.thread_switcher_cursor = self.active_thread_idx;
            self.state.status_toast = Some(format!("Deleted leftover threads for {handle}"));
        } else {
            self.state.status_toast = Some(format!("Bot {handle} not found"));
        }
    }

    pub fn preferred_detected_runtime(&self) -> String {
        self.state
            .runtimes
            .iter()
            .find(|r| r.detected)
            .map(|r| r.name.clone())
            .unwrap_or_else(|| "ollama/native".into())
    }

    pub fn composer_text(&self) -> String {
        self.composer_lines.join("\n")
    }

    pub fn clear_composer(&mut self) {
        self.composer_lines = vec![String::new()];
        self.composer_row = 0;
        self.composer_attachments.clear();
        self.slash_popup_open = false;
        self.slash_selected = 0;
        self.slash_explicitly_selected = false;
    }

    pub fn attach_composer_image(&mut self, path: std::path::PathBuf) -> String {
        self.attachment_seq += 1;
        let label = format!("paste-{}.png", self.attachment_seq);
        self.composer_attachments.push(ComposerAttachment {
            label: label.clone(),
            path,
        });
        label
    }

    pub fn remove_composer_attachment(&mut self, idx: usize) -> Option<ComposerAttachment> {
        if idx < self.composer_attachments.len() {
            Some(self.composer_attachments.remove(idx))
        } else {
            None
        }
    }

    pub fn set_permission_mode(&mut self, mode: PermissionMode) {
        self.permission_mode = mode;
        if let Some(store) = &self.store {
            let _ = store.set_setting("permission_mode", mode.label());
        }
    }

    /// Effective permission mode for a specific bot: read-only bots (e.g. `@reviewer`) always
    /// run in Plan mode even when the global permission mode is Auto-Accept or Full Access.
    pub fn effective_permission_mode_for_bot(&self, bot_handle: &str) -> PermissionMode {
        if let Some(bot) = self.state.bots.iter().find(|b| b.handle == bot_handle) {
            let policy = WardenPolicySpec::for_bot(Vec::new(), bot);
            if !bot.powers.edit_worktree && !policy.run_shell {
                return PermissionMode::Plan;
            }
        }
        self.permission_mode
    }

    /// Effective permission mode for the currently focused bot/chat.
    pub fn effective_permission_mode(&self) -> PermissionMode {
        if let Some(bot_handle) = self.resolved_active_bot() {
            self.effective_permission_mode_for_bot(&bot_handle)
        } else {
            self.permission_mode
        }
    }

    pub fn set_studio_image_provider(&mut self, provider: ImageGenProvider) {
        self.studio_image_provider = provider;
        if let Some(store) = &self.store {
            let _ = store.set_setting("studio_image_provider", provider.key());
        }
    }

    /// Scan project media folders and benchmark results for `/dev-studio`.
    /// Also auto-imports any new image/clip dropped into `.quel/media_inbox/`
    /// (or `shots/`) before scanning.
    pub fn refresh_studio_images(&mut self) {
        let project = self.active_project_dir();
        let _ = quel_core::import_media_inbox(&project);
        let mut entries = Vec::new();
        let media_root = project.join(".quel/media");
        for (sub, depth) in [("images", 4u8), ("videos", 2), ("clips", 2)] {
            collect_studio_images(&media_root.join(sub), &media_root, depth, &mut entries);
        }
        let bench_root = project.join("bench/dev_studio_results");
        for (sub, depth) in [("images", 2u8), ("videos", 4)] {
            collect_studio_images(&bench_root.join(sub), &bench_root, depth, &mut entries);
        }
        entries.sort_by(|a, b| {
            b.modified
                .cmp(&a.modified)
                .then_with(|| a.name.cmp(&b.name))
        });
        self.studio_images = entries;
        self.clamp_studio_cursor();
    }

    pub fn filtered_studio_images(&self) -> Vec<&StudioImageEntry> {
        self.studio_images
            .iter()
            .filter(|e| self.studio_media_filter.matches(e))
            .collect()
    }

    pub fn selected_studio_image(&self) -> Option<&StudioImageEntry> {
        self.filtered_studio_images()
            .into_iter()
            .nth(self.list_cursor)
    }

    fn clamp_studio_cursor(&mut self) {
        let len = self.filtered_studio_images().len();
        if len == 0 {
            self.list_cursor = 0;
        } else if self.list_cursor >= len {
            self.list_cursor = len - 1;
        }
    }

    pub fn cycle_studio_media_filter(&mut self) {
        self.studio_media_filter = self.studio_media_filter.next();
        self.list_cursor = 0;
    }

    fn bot_powers_for_handle(&self, bot_handle: &str) -> (bool, bool) {
        self.state
            .bots
            .iter()
            .find(|b| b.handle == bot_handle)
            .map(|b| (b.powers.edit_worktree, b.powers.run_shell))
            .unwrap_or((false, false))
    }

    pub fn approval_scope_context_for(
        &self,
        thread_id: &str,
        bot_handle: &str,
        kind: &PendingActionKind,
    ) -> Option<quel_core::ApprovalScopeContext> {
        let ws_path = self.active_project_dir();
        let workspace_root = quel_core::normalize_approval_workspace(&ws_path.to_string_lossy());
        if workspace_root.is_empty() {
            return None;
        }
        let effective_mode = self.effective_permission_mode_for_bot(bot_handle);
        let (allow_edits, allow_shell) = self.bot_powers_for_handle(bot_handle);
        let policy_digest = quel_core::approval_policy_digest(
            &ws_path,
            bot_handle,
            effective_mode,
            allow_edits,
            allow_shell,
            &[],
        );
        let (operation, normalized_target) = match kind {
            PendingActionKind::ShellCommand { command } => {
                (quel_core::ApprovalOperation::ShellCommand, command.clone())
            }
            PendingActionKind::FileEdit { path, .. } => {
                (quel_core::ApprovalOperation::FileEdit, path.clone())
            }
            PendingActionKind::WardenEgressBlocked { host, .. } => {
                (quel_core::ApprovalOperation::EgressHost, host.clone())
            }
            PendingActionKind::CreatePrivilegedBot { bot, .. } => (
                quel_core::ApprovalOperation::CreatePrivilegedBot,
                bot.handle.clone(),
            ),
        };
        Some(quel_core::ApprovalScopeContext {
            operation,
            normalized_target,
            workspace_root,
            thread_id: thread_id.to_string(),
            bot_handle: bot_handle.to_string(),
            permission_mode: effective_mode,
            policy_digest,
        })
    }

    pub fn active_thread_egress_hosts(
        &self,
        thread_id: &str,
        cwd: &std::path::Path,
        bot_handle: &str,
        mode: PermissionMode,
    ) -> Vec<String> {
        let loaded_from_store;
        let list = if let Some(cached) = self.thread_allowlists.get(thread_id) {
            cached
        } else if let Some(store) = &self.store {
            loaded_from_store = store.load_thread_approval_allowlist(thread_id);
            &loaded_from_store
        } else {
            return Vec::new();
        };
        let (allow_edits, allow_shell) = self.bot_powers_for_handle(bot_handle);
        let digest =
            quel_core::approval_policy_digest(cwd, bot_handle, mode, allow_edits, allow_shell, &[]);
        list.active_egress_domains(
            &cwd.to_string_lossy(),
            bot_handle,
            mode,
            &digest,
            quel_core::approval_now_unix(),
        )
    }

    pub fn is_action_auto_allowed_for_thread(
        &self,
        thread_id: &str,
        kind: &PendingActionKind,
    ) -> bool {
        let bot_handle = thread_id
            .strip_prefix("direct:")
            .or_else(|| thread_id.strip_prefix("dm:"))
            .map(str::to_string)
            .or_else(|| self.resolved_active_bot())
            .unwrap_or_else(|| "@bot".into());
        self.is_action_auto_allowed_for_thread_for_bot(thread_id, &bot_handle, kind)
    }

    pub fn is_action_auto_allowed_for_thread_for_bot(
        &self,
        thread_id: &str,
        bot_handle: &str,
        kind: &PendingActionKind,
    ) -> bool {
        if matches!(kind, PendingActionKind::CreatePrivilegedBot { .. }) {
            return false;
        }
        let effective_mode = self.effective_permission_mode_for_bot(bot_handle);
        let (allow_edits, allow_shell) = self.bot_powers_for_handle(bot_handle);
        match kind {
            PendingActionKind::FileEdit { .. } => {
                if !allow_edits || effective_mode == PermissionMode::Plan {
                    return false;
                }
                if matches!(
                    effective_mode,
                    PermissionMode::AutoAcceptEdits | PermissionMode::FullAccess
                ) {
                    return true;
                }
            }
            PendingActionKind::ShellCommand { .. } => {
                if !allow_shell || effective_mode == PermissionMode::Plan {
                    return false;
                }
                if effective_mode == PermissionMode::FullAccess {
                    return true;
                }
            }
            PendingActionKind::WardenEgressBlocked { .. } => {}
            PendingActionKind::CreatePrivilegedBot { .. } => return false,
        }
        self.thread_allowlist_allows_for_bot(thread_id, bot_handle, kind)
    }

    #[cfg(test)]
    fn thread_allowlist_allows(&self, thread_id: &str, kind: &PendingActionKind) -> bool {
        let bot_handle = thread_id
            .strip_prefix("direct:")
            .or_else(|| thread_id.strip_prefix("dm:"))
            .map(str::to_string)
            .or_else(|| self.resolved_active_bot())
            .unwrap_or_else(|| "@bot".into());
        self.thread_allowlist_allows_for_bot(thread_id, &bot_handle, kind)
    }

    fn thread_allowlist_allows_for_bot(
        &self,
        thread_id: &str,
        bot_handle: &str,
        kind: &PendingActionKind,
    ) -> bool {
        let Some(list) = self.thread_allowlists.get(thread_id) else {
            return false;
        };
        let Some(ctx) = self.approval_scope_context_for(thread_id, bot_handle, kind) else {
            return false;
        };
        list.check_grant(&ctx, quel_core::approval_now_unix())
            .is_authorized()
    }

    pub fn thread_allowlist_mut(&mut self, thread_id: &str) -> &mut ThreadApprovalAllowlist {
        if !self.thread_allowlists.contains_key(thread_id)
            && let Some(store) = &self.store
        {
            let loaded = store.load_thread_approval_allowlist(thread_id);
            self.thread_allowlists.insert(thread_id.to_string(), loaded);
        }
        self.thread_allowlists
            .entry(thread_id.to_string())
            .or_insert_with(|| ThreadApprovalAllowlist::new(thread_id))
    }

    pub fn persist_thread_allowlist(&self, thread_id: &str) -> Result<(), String> {
        if let (Some(store), Some(list)) = (&self.store, self.thread_allowlists.get(thread_id)) {
            store
                .save_thread_approval_allowlist(list)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn clear_thread_allowlist(&mut self, thread_id: &str) {
        self.thread_allowlists.remove(thread_id);
        if let Some(store) = &self.store {
            let _ = store.clear_thread_approval_allowlist(thread_id);
        }
    }

    /// Request per-action approval inline in the chat stream if not auto-allowed by the active
    /// `PermissionMode` or scoped durable thread grant. Returns `true` if immediately allowed.
    pub fn request_action_approval(
        &mut self,
        thread_id: String,
        bot_handle: String,
        kind: PendingActionKind,
    ) -> bool {
        if !self.thread_allowlists.contains_key(&thread_id)
            && let Some(store) = &self.store
        {
            let loaded = store.load_thread_approval_allowlist(&thread_id);
            self.thread_allowlists.insert(thread_id.clone(), loaded);
        }
        if self.is_action_auto_allowed_for_thread_for_bot(&thread_id, &bot_handle, &kind) {
            return true;
        }
        let card = PendingActionApproval {
            thread_id,
            bot_handle,
            kind,
            state: quel_core::ApprovalExecutionState::PendingApproval,
            selected: 0,
        };
        self.enqueue_action_approval(card);
        false
    }

    fn enqueue_action_approval(&mut self, card: PendingActionApproval) {
        if !card.state.is_blocking_gate() {
            return;
        }
        let duplicate = self
            .pending_action_approval
            .as_ref()
            .is_some_and(|c| pending_actions_match(c, &card))
            || self
                .pending_action_queue
                .iter()
                .any(|c| pending_actions_match(c, &card));
        if duplicate {
            return;
        }
        if self.pending_action_approval.is_none() {
            self.pending_action_approval = Some(card);
        } else {
            self.pending_action_queue.push_back(card);
        }
        self.auto_follow = true;
        self.sync_needs_you_osc();
    }

    pub(super) fn promote_next_action_approval(&mut self) {
        if self.pending_action_approval.is_some() {
            return;
        }
        self.pending_action_approval = self
            .pending_action_queue
            .pop_front()
            .or_else(|| self.pending_egress_queue.pop_front());
        self.sync_needs_you_osc();
    }

    /// Capture an interactive question emitted by a headless CLI (`opencode` `question`,
    /// `claude` `AskUserQuestion`) so it renders as a clickable/quick-key card in the chat stream.
    pub fn record_turn_ask_card(&mut self, turn_id: u64, thread_id: &str, card: AskQuestionCard) {
        if let Some(run) = self.thread_runs.get_mut(&turn_id) {
            run.captured_ask_card = Some(card);
        } else if let Some(fallback_id) = self.latest_turn_id_for_thread(thread_id)
            && let Some(run) = self.thread_runs.get_mut(&fallback_id)
        {
            run.captured_ask_card = Some(card);
        }
    }

    /// Record a Warden egress-blocked event from a turn and present the inline `1 / 2 / 3` card
    /// in the owning chat thread.
    pub fn record_warden_egress_blocked(&mut self, turn_id: u64, thread_id: &str, host: String) {
        let host = host.trim().to_string();
        if host.is_empty() {
            return;
        }
        let run_opt = self.thread_runs.get(&turn_id).or_else(|| {
            self.latest_turn_id_for_thread(thread_id)
                .and_then(|id| self.thread_runs.get(&id))
        });
        let (bot_handle, runtime, project_key, retry_request) = if let Some(run) = run_opt {
            let rt = run
                .retry_request
                .as_ref()
                .map(|(r, _)| r.runtime.clone())
                .unwrap_or_else(|| self.active_provider.clone());
            let proj = run
                .retry_request
                .as_ref()
                .map(|(r, _)| r.cwd.to_string_lossy().into_owned())
                .unwrap_or_else(|| self.active_project_dir().to_string_lossy().into_owned());
            (run.bot_handle.clone(), rt, proj, run.retry_request.clone())
        } else {
            let handle = self.active_bot.clone().unwrap_or_else(|| {
                thread_id
                    .strip_prefix("direct:")
                    .unwrap_or("@bot")
                    .to_string()
            });
            (
                handle,
                self.active_provider.clone(),
                self.active_project_dir().to_string_lossy().into_owned(),
                None,
            )
        };
        let card = PendingActionApproval {
            thread_id: thread_id.to_string(),
            bot_handle,
            kind: PendingActionKind::WardenEgressBlocked {
                host: host.clone(),
                runtime,
                project_key,
                retry_request,
            },
            state: quel_core::ApprovalExecutionState::PendingApproval,
            selected: 0,
        };
        if let Some(existing) = &self.pending_action_approval {
            let already_active = matches!(
                &existing.kind,
                PendingActionKind::WardenEgressBlocked { host: h, .. }
                    if existing.thread_id == thread_id && h == &host
            );
            let already_queued = self.pending_egress_queue.iter().any(|c| {
                c.thread_id == thread_id
                    && matches!(
                        &c.kind,
                        PendingActionKind::WardenEgressBlocked { host: h, .. } if h == &host
                    )
            });
            if !already_active && !already_queued {
                self.pending_egress_queue.push_back(card);
            }
            let total = 1 + self.pending_egress_queue.len();
            self.emit_osc(Osc7501State::NeedsApproval { count: total });
            self.mark_warden_approval_phase(turn_id, thread_id);
            self.state.status_toast = Some(format!(
                "Warden blocked `{host}` (+{} queued) — ↑/↓ + Enter or 1/2/3 (Esc to keep blocked)",
                self.pending_egress_queue.len()
            ));
            return;
        }
        self.pending_action_approval = Some(card);
        self.auto_follow = true;
        self.emit_osc(Osc7501State::NeedsApproval { count: 1 });
        self.mark_warden_approval_phase(turn_id, thread_id);
        self.state.status_toast = Some(format!(
            "Warden blocked `{host}` — ↑/↓ + Enter or 1/2/3 (Esc to keep blocked)"
        ));
    }

    fn mark_warden_approval_phase(&mut self, turn_id: u64, thread_id: &str) {
        if let Some(run) = self.thread_runs.get_mut(&turn_id) {
            run.phase = LiveRunPhase::AwaitingWardenApproval;
        } else if let Some(fallback_id) = self.latest_turn_id_for_thread(thread_id)
            && let Some(run) = self.thread_runs.get_mut(&fallback_id)
        {
            run.phase = LiveRunPhase::AwaitingWardenApproval;
        }
    }

    fn refresh_live_phase_after_approval(&mut self, thread_id: &str) {
        let still_blocked = self.pending_action_approval.as_ref().is_some_and(|c| {
            c.thread_id == thread_id
                && matches!(c.kind, PendingActionKind::WardenEgressBlocked { .. })
        });
        for run in self.thread_runs.values_mut() {
            if run.thread_id != thread_id {
                continue;
            }
            if still_blocked {
                run.phase = LiveRunPhase::AwaitingWardenApproval;
            } else if run.phase == LiveRunPhase::AwaitingWardenApproval {
                run.refresh_phase();
            }
        }
    }

    pub fn begin_reject_with_reason(&mut self) {
        if self
            .pending_action_approval
            .as_ref()
            .is_some_and(|c| c.state.is_blocking_gate())
        {
            self.approval_reject_reason = Some(String::new());
            self.state.status_toast =
                Some("Reject reason (optional) · Enter to send · n again to skip".into());
        }
    }

    pub fn submit_reject_reason(&mut self) {
        let reason = self.approval_reject_reason.take().unwrap_or_default();
        self.resolve_inline_action_approval_with_reason(3, &reason);
    }

    pub fn toggle_approval_diff(&mut self) {
        self.approval_diff_open = !self.approval_diff_open;
        self.approval_diff_scroll = 0;
        self.state.status_toast = Some(if self.approval_diff_open {
            "Unified diff open · [d] to hide".into()
        } else {
            "Unified diff hidden".into()
        });
    }

    fn inject_rejection_into_bot_turn(
        &mut self,
        thread_id: &str,
        bot_handle: &str,
        reason: &str,
        retry_request: Option<(Box<PendingExecutionApproval>, PermissionMode)>,
    ) {
        let reason = reason.trim();
        let body = if reason.is_empty() {
            "Warden rejected this action. Do not retry the blocked command; pivot to another approach."
                .to_string()
        } else {
            format!(
                "Warden rejected this action: {reason}. Do not retry the blocked command; pivot to another approach."
            )
        };
        self.last_rejection_for_bot = Some((thread_id.to_string(), reason.to_string()));
        let msg = ChatMessage {
            sender: "You".into(),
            handle: "@you".into(),
            timestamp: "now".into(),
            body: body.clone(),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: true,
        };
        if thread_id == "team" {
            self.state.team_messages.push(msg.clone());
        } else {
            self.thread_messages_cache
                .entry(thread_id.to_string())
                .or_default()
                .push(msg.clone());
            if self.thread_matches_active_direct(thread_id) {
                self.state.direct_messages.push(msg.clone());
            }
        }
        self.persist_thread_message(thread_id, &msg);
        if let Some((mut req, mode)) = retry_request {
            req.user_prompt = format!("{}\n\n{body}", req.user_prompt);
            self.dispatch_prepared_turn(*req, mode);
        }
        let _ = bot_handle;
    }

    /// Resolve an inline per-action approval card using quick keys `1`, `2`, `3` or `y`/`a`/`n`.
    pub fn resolve_inline_action_approval(&mut self, choice: u8) {
        self.resolve_inline_action_approval_with_reason(choice, "");
    }

    pub fn resolve_inline_action_approval_with_reason(&mut self, choice: u8, reason: &str) {
        let Some(card) = self.pending_action_approval.take() else {
            return;
        };
        self.approval_reject_reason = None;
        self.approval_diff_open = false;
        if !card.state.is_blocking_gate() {
            if choice >= 3 && self.has_running_turn_in_thread(&card.thread_id) {
                self.cancel_thread_turn(&card.thread_id);
            }
            self.promote_next_action_approval();
            self.sync_needs_you_osc();
            return;
        }
        if let PendingActionKind::WardenEgressBlocked {
            host,
            runtime,
            project_key,
            retry_request,
        } = card.kind
        {
            match choice {
                1 => {
                    if self.has_running_turn_in_thread(&card.thread_id) {
                        self.cancel_thread_turn(&card.thread_id);
                    }
                    if let Some((req, mode)) = retry_request {
                        self.append_retry_placeholder(&req.thread_id, &req.bot_handle);
                        self.dispatch_prepared_turn_with_extra_hosts(
                            *req,
                            mode,
                            std::slice::from_ref(&host),
                        );
                        self.state.status_toast =
                            Some(format!("Allowed `{host}` once — retrying turn"));
                    } else {
                        self.state.status_toast = Some(format!("Allowed `{host}` once"));
                    }
                }
                2 => {
                    let thread_id = card.thread_id.clone();
                    let egress_kind = PendingActionKind::WardenEgressBlocked {
                        host: host.clone(),
                        runtime: runtime.clone(),
                        project_key: project_key.clone(),
                        retry_request: None,
                    };
                    let mut granted_id = None;
                    if let Some(ctx) =
                        self.approval_scope_context_for(&thread_id, &card.bot_handle, &egress_kind)
                        && let Ok(grant) = self.thread_allowlist_mut(&thread_id).grant_scoped(
                            &ctx,
                            "user approved egress host for thread",
                            quel_core::DEFAULT_SCOPED_GRANT_TTL_SECS,
                            quel_core::approval_now_unix(),
                        )
                    {
                        granted_id = Some(grant.approval_id);
                    }
                    let persist_err = if granted_id.is_some() {
                        self.persist_thread_allowlist(&thread_id).err()
                    } else {
                        Some("could not bind egress grant to active workspace/policy".into())
                    };
                    if let Some(err) = persist_err {
                        if let Some(id) = granted_id {
                            self.thread_allowlist_mut(&thread_id).revoke_grant(&id);
                        }
                        self.state.status_toast = Some(format!(
                            "Failed to persist scoped grant for `{host}` (kept blocked): {err}"
                        ));
                    } else {
                        if self.has_running_turn_in_thread(&card.thread_id) {
                            self.cancel_thread_turn(&card.thread_id);
                        }
                        if let Some((req, mode)) = retry_request {
                            self.append_retry_placeholder(&req.thread_id, &req.bot_handle);
                            self.dispatch_prepared_turn_with_extra_hosts(
                                *req,
                                mode,
                                std::slice::from_ref(&host),
                            );
                            self.state.status_toast = Some(format!(
                                "Allowed `{host}` in this thread ({runtime} · expires in 8h) — retrying turn"
                            ));
                        } else {
                            self.state.status_toast = Some(format!(
                                "Allowed `{host}` in this thread only ({runtime} · {project_key} · expires in 8h)"
                            ));
                        }
                    }
                }
                _ => {
                    if self.has_running_turn_in_thread(&card.thread_id) {
                        self.cancel_thread_turn(&card.thread_id);
                    }
                    self.inject_rejection_into_bot_turn(
                        &card.thread_id,
                        &card.bot_handle,
                        reason,
                        retry_request,
                    );
                    self.state.status_toast = Some(format!("Kept `{host}` blocked by Warden"));
                }
            }
            self.promote_next_action_approval();
            self.refresh_live_phase_after_approval(&card.thread_id);
            self.sync_needs_you_osc();
            return;
        }
        if let PendingActionKind::CreatePrivilegedBot {
            mut bot,
            warden_yaml,
            access_tag,
        } = card.kind
        {
            match choice {
                1 => {
                    if let Some(store) = &self.store {
                        let _ = store.save_bot(&bot, &warden_yaml);
                    }
                    let handle = bot.handle.clone();
                    self.state.bots.push(*bot);
                    self.first_run_setup = false;
                    if let Some(proj) = self.state.projects.get_mut(self.active_project_idx) {
                        proj.active_bots = self.state.bots.len();
                    }
                    self.emit_osc(Osc7501State::Idle);
                    self.state.status_toast =
                        Some(format!("Approved & created {handle} ({access_tag})"));
                }
                2 => {
                    bot.powers.edit_worktree = false;
                    bot.powers.run_shell = false;
                    let ro_yaml = WardenPolicySpec::for_bot(Vec::new(), &bot).to_yaml();
                    if let Some(store) = &self.store {
                        let _ = store.save_bot(&bot, &ro_yaml);
                    }
                    let handle = bot.handle.clone();
                    self.state.bots.push(*bot);
                    self.first_run_setup = false;
                    if let Some(proj) = self.state.projects.get_mut(self.active_project_idx) {
                        proj.active_bots = self.state.bots.len();
                    }
                    self.emit_osc(Osc7501State::Idle);
                    self.state.status_toast =
                        Some(format!("Created {handle} as read-only (downgraded)"));
                }
                _ => {
                    self.emit_osc(Osc7501State::Idle);
                    self.state.status_toast =
                        Some(format!("Rejected bot creation for {}", bot.handle));
                }
            }
            return;
        }
        if self.permission_mode == PermissionMode::Plan {
            match choice {
                1 => {
                    self.set_permission_mode(PermissionMode::AutoAcceptEdits);
                    self.emit_osc(Osc7501State::Idle);
                    self.state.status_toast =
                        Some("Switched to Auto-Accept Edits & allowed action".into());
                }
                2 => {
                    self.set_permission_mode(PermissionMode::Manual);
                    self.emit_osc(Osc7501State::Idle);
                    self.state.status_toast = Some("Switched to Manual mode".into());
                }
                _ => {
                    self.emit_osc(Osc7501State::Idle);
                    self.focus = FocusPane::Composer;
                    self.state.status_toast =
                        Some("Kept Plan mode — tell the agent what to do instead".into());
                }
            }
            return;
        }

        match choice {
            1 => {
                self.state.status_toast = Some("Allowed action once".into());
            }
            2 => match &card.kind {
                PendingActionKind::FileEdit { .. } => {
                    self.state.status_toast =
                        Some("Allowed this file edit once (writes stay per-action)".into());
                }
                PendingActionKind::ShellCommand { command } => {
                    let thread_id = card.thread_id.clone();
                    let scope_ctx =
                        self.approval_scope_context_for(&thread_id, &card.bot_handle, &card.kind);
                    let grant_res = scope_ctx
                        .ok_or_else(|| {
                            "could not bind shell grant to active workspace/policy".to_string()
                        })
                        .and_then(|ctx| {
                            self.thread_allowlist_mut(&thread_id).grant_scoped(
                                &ctx,
                                "user approved command prefix for thread",
                                quel_core::DEFAULT_SCOPED_GRANT_TTL_SECS,
                                quel_core::approval_now_unix(),
                            )
                        });
                    match grant_res {
                        Ok(grant) => {
                            if let Err(err) = self.persist_thread_allowlist(&thread_id) {
                                self.thread_allowlist_mut(&thread_id)
                                    .revoke_grant(&grant.approval_id);
                                self.state.status_toast = Some(format!(
                                    "Failed to persist scoped grant (not saved): {err}"
                                ));
                            } else {
                                let prefix = command_prefix_for_allowlist(command)
                                    .unwrap_or(grant.normalized_target);
                                self.state.status_toast = Some(format!(
                                    "Allowlisted `{prefix}` in this thread only (expires in 8h)"
                                ));
                            }
                        }
                        Err(_) => {
                            self.state.status_toast = Some(
                                "Allowed once (destructive/chained commands are not wildcard-allowlisted)".into(),
                            );
                        }
                    }
                }
                PendingActionKind::CreatePrivilegedBot { .. }
                | PendingActionKind::WardenEgressBlocked { .. } => {}
            },
            _ => {
                if self.has_running_turn_in_thread(&card.thread_id) {
                    self.cancel_thread_turn(&card.thread_id);
                }
                self.inject_rejection_into_bot_turn(
                    &card.thread_id,
                    &card.bot_handle,
                    reason,
                    None,
                );
                self.focus = FocusPane::Composer;
                self.state.status_toast =
                    Some("Action cancelled — tell the agent what to do instead".into());
            }
        }
        self.promote_next_action_approval();
        self.sync_needs_you_osc();
    }

    pub fn pending_approvals(&self) -> usize {
        self.state
            .approvals
            .iter()
            .filter(|a| a.status == ApprovalStatus::Pending)
            .count()
    }

    pub fn emit_osc(&mut self, osc: Osc7501State) {
        let seq = osc.to_escape_sequence();
        // Record printable summary in OSC log
        let summary = seq
            .trim_start_matches("\x1b]7501;")
            .trim_end_matches('\x07')
            .to_string();
        self.state.osc_log.push(format!("OSC 7501: {summary}"));
        if self.state.osc_log.len() > 20 {
            self.state.osc_log.remove(0);
        }
        self.pending_osc_7501 = Some(osc);
    }

    pub fn resolved_active_bot(&self) -> Option<String> {
        if let Screen::DirectChat { bot_handle } = &self.state.screen {
            return Some(bot_handle.clone());
        }
        self.active_bot
            .clone()
            .or_else(|| self.state.bots.first().map(|b| b.handle.clone()))
    }

    pub fn sidebar_nodes(&self) -> Vec<SidebarNode> {
        let mut nodes = Vec::new();

        // Projects
        nodes.push(SidebarNode::Section {
            id: "projects",
            label: "PROJECTS",
        });
        if !self.collapsed_sections.contains(&"projects") {
            for p in &self.state.projects {
                nodes.push(SidebarNode::Project {
                    name: p.name.clone(),
                });
            }
        }

        // Bots (clean flat list grouped by live pool)
        nodes.push(SidebarNode::Section {
            id: "bots",
            label: "BOTS",
        });
        if !self.collapsed_sections.contains(&"bots") {
            for pool in [
                PoolState::Hot,
                PoolState::Warm,
                PoolState::Cold,
                PoolState::Tier1,
            ] {
                for b in self.state.bots.iter().filter(|b| b.pool == pool) {
                    nodes.push(SidebarNode::Bot {
                        handle: b.handle.clone(),
                        pool,
                    });
                }
            }
        }

        if !self.pty_manager.is_empty() {
            nodes.push(SidebarNode::Section {
                id: "playgrounds",
                label: "PLAYGROUNDS",
            });
            if !self.collapsed_sections.contains(&"playgrounds") {
                for sess in self.pty_manager.ordered_sessions() {
                    nodes.push(SidebarNode::Playground {
                        session_id: sess.id.clone(),
                        title: sess.title.clone(),
                        alive: sess.is_alive(),
                        unread: sess.is_unread(),
                    });
                }
            }
        }
        nodes
    }

    /// Spawn a concurrent background PTY playground and switch focus into it without blocking Quel.
    pub fn spawn_playground(
        &mut self,
        title: impl Into<String>,
        bin: &str,
        args: Vec<String>,
    ) -> Option<String> {
        let title_str = title.into();
        let cwd = self.active_project_dir();
        let rect = self.main_rect.get();
        let rows = rect.map_or(24, |r| r.height.saturating_sub(2).max(8));
        let cols = rect.map_or(100, |r| r.width.saturating_sub(2).max(40));
        // Resolve bare commands away from stale mise shims so `/pty freebuff` and `/pty claude`
        // start the real installed CLI even when a shim precedes it on PATH.
        let resolved_bin = if bin.contains('/') {
            bin.to_string()
        } else {
            quel_core::find_in_path(bin)
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| bin.to_string())
        };
        match self.pty_manager.spawn_session(
            title_str.clone(),
            &resolved_bin,
            &args,
            Some(&cwd),
            rows,
            cols,
        ) {
            Ok(session_id) => {
                self.state.screen = Screen::Playground {
                    session_id: session_id.clone(),
                };
                self.focus = FocusPane::Main;
                self.pty_manager.set_focused(Some(&session_id));
                self.state.status_toast = Some(format!(
                    "Playground `{title_str}` running · Ctrl+G / F2 to detach · Ctrl+Shift+W to close"
                ));
                Some(session_id)
            }
            Err(e) => {
                self.state.status_toast = Some(format!("Failed to start `{bin}` playground: {e}"));
                None
            }
        }
    }

    pub fn focus_playground(&mut self, session_id: &str) {
        if self.pty_manager.get(session_id).is_some() {
            self.state.screen = Screen::Playground {
                session_id: session_id.to_string(),
            };
            self.focus = FocusPane::Main;
            self.pty_manager.set_focused(Some(session_id));
        }
    }

    pub fn close_playground(&mut self, session_id: &str) {
        let next_id = self
            .pty_manager
            .next_session_id(session_id)
            .filter(|id| id != session_id);
        let closed = self.pty_manager.close_session(session_id);
        if closed {
            if let Some(next) = next_id {
                self.state.screen = Screen::Playground {
                    session_id: next.clone(),
                };
                self.focus = FocusPane::Main;
                self.pty_manager.set_focused(Some(&next));
            } else {
                self.state.screen = Screen::TeamChat;
                self.focus = FocusPane::Composer;
                self.pty_manager.set_focused(None);
            }
            self.state.status_toast = Some(format!("Closed playground `{session_id}`"));
        }
    }

    pub fn active_playground_id(&self) -> Option<&str> {
        match &self.state.screen {
            Screen::Playground { session_id } => Some(session_id.as_str()),
            _ => None,
        }
    }

    pub fn sync_pty_focus(&self) {
        if self.focus == FocusPane::Main {
            self.pty_manager.set_focused(self.active_playground_id());
        } else {
            self.pty_manager.set_focused(None);
        }
    }
}

fn extract_last_code_block(markdown: &str) -> Option<String> {
    let mut blocks = Vec::new();
    let mut in_fence = false;
    let mut cur = String::new();
    for line in markdown.lines() {
        if line.trim_start().starts_with("```") {
            if in_fence {
                blocks.push(cur.trim_end().to_string());
                cur.clear();
                in_fence = false;
            } else {
                in_fence = true;
            }
        } else if in_fence {
            cur.push_str(line);
            cur.push('\n');
        }
    }
    blocks.pop().filter(|b| !b.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_scope_unknown_and_reviewer_never_inherit_builder_grants() {
        let app = App::new_demo();
        let cwd = std::env::temp_dir().join("synthetic-workspace");
        for (handle, mode) in [
            ("@missing-fixture", PermissionMode::FullAccess),
            ("@reviewer", PermissionMode::FullAccess),
            ("@builder", PermissionMode::Plan),
        ] {
            let (_, policy) = app.sandbox_inputs_for(handle, &cwd, "fixture", mode, &[]);
            assert!(policy.read_paths.contains(&cwd));
            assert!(policy.write_paths.is_empty() && !policy.run_shell);
        }
    }

    #[test]
    fn reviewer_effective_permission_is_plan_even_with_global_full_access() {
        let mut app = App::new_demo();
        app.set_permission_mode(PermissionMode::FullAccess);
        assert_eq!(
            app.effective_permission_mode_for_bot("@reviewer"),
            PermissionMode::Plan
        );
        app.state.screen = Screen::DirectChat {
            bot_handle: "@reviewer".into(),
        };
        app.active_bot = Some("@reviewer".into());
        assert_eq!(app.effective_permission_mode(), PermissionMode::Plan);
        assert_eq!(app.effective_permission_mode().badge_label(), "⏸ plan");
        assert!(app.git_permit(true).is_none());
        app.state.screen = Screen::DirectChat {
            bot_handle: "@builder".into(),
        };
        app.active_bot = Some("@builder".into());
        assert_eq!(app.effective_permission_mode(), PermissionMode::FullAccess);
    }

    #[test]
    fn visible_palette_stubs_toast_and_agent_dispatches() {
        let mut app = App::new();
        for cmd in ["/scan", "/learn", "/bench", "/scout"] {
            app.execute_slash_command(cmd);
            assert!(
                app.state
                    .status_toast
                    .as_deref()
                    .is_some_and(|t| t.contains("stub") && t.contains(cmd)),
                "{cmd}"
            );
            assert!(app.wizard.is_none());
            assert_ne!(app.state.screen, Screen::Lab);
        }
        app.execute_slash_command("/agent @growth");
        assert!(app.wizard.is_some());
        assert_eq!(app.wizard.as_ref().unwrap().handle, "@growth");
        app.wizard = None;
        app.execute_slash_command("/lab");
        assert_eq!(app.state.screen, Screen::Lab);
        app.execute_slash_command("/board");
        assert_eq!(app.active_modal, Some(Screen::Board));
        app.execute_slash_command("/vault");
        assert_eq!(app.active_modal, Some(Screen::Vault));
    }

    #[test]
    fn slash_command_navigation_and_wizard_spawn() {
        let mut app = App::new();
        app.execute_slash_command("/create-bot @growth");
        assert!(app.wizard.is_some());
        let w = app.wizard.as_ref().unwrap();
        assert_eq!(w.handle, "@growth");
        assert_eq!(w.role(), BotRole::GrowthBot);

        // Advance through streamlined 3-step wizard (Name -> Avatar -> Warden) and spawn
        let before = app.state.bots.len();
        app.wizard.as_mut().unwrap().step = 2;
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.state.bots.len(), before + 1);
        assert!(app.state.bots.iter().any(|b| b.handle == "@growth"));
    }

    #[test]
    fn approval_updates_pending_count_and_osc_log() {
        let mut app = App::new();
        let initial = app.pending_approvals();
        app.execute_slash_command("/approve");
        app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
        assert_eq!(app.pending_approvals(), initial - 1);
        assert!(app.state.osc_log.last().unwrap().contains("OSC 7501"));
    }

    #[test]
    fn esc_priority_modal_then_hard_cancel_then_focus() {
        let mut app = App::new();
        app.state.screen = Screen::DirectChat {
            bot_handle: "@builder".into(),
        };
        app.state.direct_messages.push(ChatMessage {
            sender: "builder".into(),
            handle: "@builder".into(),
            timestamp: "now".into(),
            body: "Partial streamed reply".into(),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: false,
        });
        let (turn_id, token) = app.allocate_turn_token();
        app.thread_runs.insert(
            turn_id,
            ThreadRunState::new("claude/sonnet".into(), None, false)
                .with_target("direct:@builder", "@builder", Some(0))
                .bind_turn(turn_id, token.clone()),
        );
        app.help_open = true;
        app.slash_popup_open = true;

        // 1. Modal open -> Esc closes modal, does NOT cancel running turn
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(!app.help_open);
        assert!(!token.is_cancelled());
        assert!(app.is_busy());

        // 2. Inline popup open -> Esc closes popup, does NOT cancel running turn
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(!app.slash_popup_open);
        assert!(!token.is_cancelled());
        assert!(app.is_busy());

        // 3. Running turn -> Esc hard-cancels token, keeps partial text + [cancelled], sets Idle + OSC 7501
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(token.is_cancelled());
        assert!(!app.is_busy());
        let body = &app.state.direct_messages.last().unwrap().body;
        assert!(body.contains("Partial streamed reply"));
        assert!(body.ends_with(CANCELLED_TAG));
        assert_eq!(app.pending_osc_7501, Some(Osc7501State::Idle));

        // 4. Idle in Composer -> Esc returns focus cleanly to Main
        app.focus = FocusPane::Composer;
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.focus, FocusPane::Main);
    }

    #[test]
    fn copy_hotkeys_y_ctrl_y_c_shift_y_and_alt_m() {
        let mut app = App::new();
        app.state.screen = Screen::DirectChat {
            bot_handle: "@builder".into(),
        };
        app.state.direct_messages = vec![
            ChatMessage {
                sender: "You".into(),
                handle: "@you".into(),
                timestamp: "now".into(),
                body: "Show hello world".into(),
                thinking: None,
                thinking_expanded: false,
                tool_calls: Vec::new(),
                duration_ms: None,
                ask_card: None,
                is_user: true,
            },
            ChatMessage {
                sender: "builder".into(),
                handle: "@builder".into(),
                timestamp: "now".into(),
                body: "Here is code:\n```rust\nfn main() {}\n```".into(),
                thinking: None,
                thinking_expanded: false,
                tool_calls: Vec::new(),
                duration_ms: None,
                ask_card: None,
                is_user: false,
            },
        ];

        // `y` in Main copies clean message body + 2s toast
        app.focus = FocusPane::Main;
        app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(
            app.pending_clipboard_copy
                .take()
                .unwrap()
                .contains("Here is code:")
        );
        assert_eq!(
            app.state.status_toast.as_deref(),
            Some("Copied to clipboard")
        );
        assert!(app.toast_expires_at.is_some());

        // `c` copies latest code block directly
        app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE));
        assert_eq!(
            app.pending_clipboard_copy.take().as_deref(),
            Some("fn main() {}")
        );

        // `Y` copies full active thread as clean Markdown
        app.handle_key(KeyEvent::new(KeyCode::Char('Y'), KeyModifiers::SHIFT));
        let md = app.pending_clipboard_copy.take().unwrap();
        assert!(md.contains("### You"));
        assert!(md.contains("### @builder"));

        // `Ctrl+Y` works even while focused in Composer
        app.focus = FocusPane::Composer;
        app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL));
        assert!(
            app.pending_clipboard_copy
                .take()
                .unwrap()
                .contains("fn main() {}")
        );

        // `Alt+M` toggles mouse capture
        assert!(app.mouse_capture_enabled);
        app.handle_key(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::ALT));
        assert!(!app.mouse_capture_enabled);
        assert_eq!(app.pending_mouse_capture_toggle, Some(false));
    }

    #[test]
    fn mouse_drag_at_top_edge_auto_scrolls_and_copies_scrolled_lines() {
        let mut app = App::new();
        app.state.screen = Screen::TeamChat;
        let main_r = ratatui::layout::Rect::new(24, 2, 80, 5);
        app.main_rect.set(Some(main_r));
        app.last_max_scroll.set(10);
        app.auto_follow = false;
        app.main_scroll = 5;
        app.last_chat_scroll_y.set(5);
        *app.chat_wrapped_plain_lines.borrow_mut() =
            (0..15).map(|i| format!("Line {i:02} content")).collect();

        // Start drag at end of visible row 4 (doc line 5 + 2 = 7)
        assert!(app.handle_mouse_click(40, 4));
        // Drag to top edge (row == main_r.y) -> auto-scrolls up!
        assert!(app.handle_mouse_drag(24, 2));
        assert!(app.main_scroll < 5, "dragging at top edge must scroll up");
        assert!(app.drag_edge_scroll_active());
        assert!(app.tick_drag_auto_scroll());
        // Release mouse at top edge -> copies across scrolled range
        assert!(app.handle_mouse_up(24, 2));
        let copied = app.pending_clipboard_copy.take().expect("copied text");
        assert!(
            copied.contains("Line 03"),
            "missing scrolled line: {copied}"
        );
        assert!(copied.contains("Line 07"), "missing anchor line: {copied}");
    }

    #[test]
    fn mouse_drag_selection_copies_clean_main_pane_text() {
        let mut app = App::new();
        let main_r = ratatui::layout::Rect::new(24, 1, 80, 20);
        app.main_rect.set(Some(main_r));
        *app.main_pane_rendered_lines.borrow_mut() = vec![
            "  │ Hello world from Quel".into(),
            "  │ Second line of reply".into(),
        ];

        assert!(app.handle_mouse_click(24, 1));
        assert!(app.handle_mouse_drag(48, 2));
        assert!(app.handle_mouse_up(48, 2));

        let copied = app
            .pending_clipboard_copy
            .take()
            .expect("should copy drag selection");
        assert!(!copied.contains('│'));
        assert!(copied.contains("Hello world from Quel"));
        assert!(copied.contains("Second line of reply"));
        assert_eq!(
            app.state.status_toast.as_deref(),
            Some("Copied to clipboard")
        );
    }

    #[test]
    fn providers_masked_prompt_accepts_paste_tab_and_esc() {
        let mut app = App::new();
        app.provider_auth_prompt = Some(ProviderAuthPrompt {
            provider: CloudProviderId::CloudflareWorkersAi,
            masked_input: String::new(),
            secondary_input: String::new(),
            editing_secondary: false,
            headless_pkce_verifier: None,
            status_line: "Paste token".into(),
        });
        app.handle_paste("cf_secret_token");
        app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        app.handle_paste("0123456789abcdef0123456789abcdef");

        let p = app.provider_auth_prompt.as_ref().unwrap();
        assert_eq!(p.masked_input, "cf_secret_token");
        assert_eq!(p.secondary_input, "0123456789abcdef0123456789abcdef");

        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.provider_auth_prompt.is_none());
    }

    #[test]
    fn connect_vps_paths_tabs_and_mcp_search_never_get_stuck() {
        let mut app = App::new();
        app.state.screen = Screen::TeamChat;
        app.execute_slash_command("/connect");
        assert_eq!(app.focus, FocusPane::Main);
        assert_eq!(app.active_modal, Some(Screen::Connect));
        assert_eq!(app.state.screen, Screen::TeamChat);

        // Press 1 -> VPS tab, then a/b/c switch Path A / B / C cleanly
        app.handle_key(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE));
        assert_eq!(app.connect.tab, ConnectTab::VpsQuelBox);
        app.handle_key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE));
        assert_eq!(app.connect.vps_mode, 1);
        app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE));
        assert_eq!(app.connect.vps_mode, 2);
        app.handle_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
        assert_eq!(app.connect.vps_mode, 0);

        // Press 2 -> MCP Marketplace, Down/Up move cursor
        app.handle_key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE));
        assert_eq!(app.connect.tab, ConnectTab::McpMarketplace);
        app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.connect.mcp_cursor, 1);
        app.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(app.connect.mcp_cursor, 0);

        // Press s -> inline search: typing 'q' or '1'/'2' must NOT quit or switch tabs!
        app.handle_key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::NONE));
        assert!(app.connect.mcp_search_active);
        app.handle_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE));
        assert!(!app.should_quit);
        assert_eq!(app.connect.tab, ConnectTab::McpMarketplace);
        assert_eq!(app.connect.mcp_search, "q1");

        // Esc cleanly exits & clears MCP search
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(!app.connect.mcp_search_active);
        assert!(app.connect.mcp_search.is_empty());

        // Press 3 -> GPU & Colab (10), f cycles tier filter; Press 4 -> Brains & CLIs
        app.handle_key(KeyEvent::new(KeyCode::Char('3'), KeyModifiers::NONE));
        assert_eq!(app.connect.tab, ConnectTab::GpuColab);
        app.handle_key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::NONE));
        assert_eq!(
            app.connect.gpu_tier_filter,
            Some(quel_core::GpuProviderTier::Free)
        );
        app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.connect.gpu_cursor, 1);

        app.handle_key(KeyEvent::new(KeyCode::Char('4'), KeyModifiers::NONE));
        assert_eq!(app.connect.tab, ConnectTab::BrainsClis);
    }

    #[test]
    fn phase5_density_toggle_and_mcp_inspector_side_panel_work() {
        let mut app = App::new();
        app.state.screen = Screen::TeamChat;
        assert_eq!(app.card_density, CardDensity::Cards);

        app.execute_slash_command("/density compact");
        assert_eq!(app.card_density, CardDensity::Compact);
        app.execute_slash_command("/density cards");
        assert_eq!(app.card_density, CardDensity::Cards);

        app.state.team_messages.push(ChatMessage {
            sender: "Researcher".into(),
            handle: "@researcher".into(),
            timestamp: "12:00".into(),
            body: "Checked your inbox.".into(),
            thinking: None,
            thinking_expanded: false,
            tool_calls: vec![ToolCallRecord {
                name: "mcp__gmail__search_messages".into(),
                summary: r#"{"threads":[{"subject":"Invoice #42","from":"billing@stripe.com"}]}"#
                    .into(),
                ok: Some(true),
                duration_ms: Some(120),
            }],
            duration_ms: Some(300),
            ask_card: None,
            is_user: false,
        });
        app.focus = FocusPane::Main;
        app.handle_key(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE));
        assert!(matches!(
            app.side_panel,
            Some(RightSidePanel::McpInspector(_))
        ));

        // Toggle raw JSON with 'r' and close with Esc
        app.handle_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE));
        if let Some(RightSidePanel::McpInspector(ref mcp)) = app.side_panel {
            assert!(mcp.show_raw_json);
        } else {
            panic!("expected McpInspector panel");
        }
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.side_panel.is_none());
    }

    #[test]
    fn selecting_project_routes_chat_turn_cwd_and_context_to_chosen_project() {
        let tmp = std::env::temp_dir().join("quel-test-axiom-project");
        let _ = std::fs::create_dir_all(&tmp);
        let _ = std::fs::write(tmp.join("README.md"), "# Axiom\nAutonomous browser engine");

        let (tx, mut rx) = mpsc::channel(128);
        let mut app = App::new();
        app.dispatch_tx = Some(tx);
        app.state.projects.push(Project {
            name: "axiom".into(),
            path: tmp.to_string_lossy().into_owned(),
            branch: "main".into(),
            active_bots: 1,
        });

        app.select_project_by_name("axiom");
        assert_eq!(app.active_project().unwrap().name, "axiom");
        assert_eq!(app.active_project_dir(), tmp);

        // Turns start thinking/reading immediately with NO blocking pre-prompt modal!
        app.send_chat_message("scan this project and create a video".into());

        let dispatched = rx
            .try_recv()
            .expect("should dispatch ChatTurn immediately without blocking modal");
        match dispatched {
            BackendDispatch::ChatTurn {
                worktree,
                warden_policy,
                permission_mode,
                system_prompt,
                ..
            } => {
                assert_eq!(worktree, tmp);
                assert!(warden_policy.read_paths.contains(&tmp));
                assert_eq!(permission_mode, PermissionMode::AutoAcceptEdits);
                assert!(system_prompt.contains("Project Name: axiom"));
                assert!(system_prompt.contains("Autonomous browser engine"));
            }
            other => panic!("expected ChatTurn, got {other:?}"),
        }

        // Alt+P and /mode cycle permission modes cleanly
        app.permission_mode = PermissionMode::Plan;
        app.handle_key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::ALT));
        assert_eq!(app.permission_mode, PermissionMode::Manual);
        app.execute_slash_command("/mode full");
        assert_eq!(app.permission_mode, PermissionMode::FullAccess);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn create_bot_modal_accepts_paste_in_identity_and_rules_steps() {
        let mut app = App::new();
        app.open_wizard(Some("@imagegen"));

        // Step 1 (Name / @Handle / Worktree): paste into name and worktree
        assert_eq!(app.wizard.as_ref().unwrap().step, 0);
        app.wizard.as_mut().unwrap().field_focus = 0;
        app.wizard.as_mut().unwrap().name.clear();
        app.handle_paste("Image Director");
        assert_eq!(app.wizard.as_ref().unwrap().name, "Image Director");

        app.wizard.as_mut().unwrap().field_focus = 2;
        app.wizard.as_mut().unwrap().worktree.clear();
        app.handle_paste("/home/abullah/Projects/Axiom");
        assert_eq!(
            app.wizard.as_ref().unwrap().worktree,
            "/home/abullah/Projects/Axiom"
        );
    }

    #[test]
    fn bot_brain_persists_across_switch_and_update_synced_models_never_overwrites() {
        let store = QuelStore::open_in_memory().unwrap();
        let (tx, _rx) = mpsc::channel(128);
        let mut app = App::new_live(store.clone(), tx);

        let b1 = Bot {
            name: "Coder".into(),
            handle: "@coder".into(),
            role: BotRole::CodingBuilder,
            pool: PoolState::Hot,
            runtime: "claude".into(),
            provider: "claude".into(),
            model: "claude-opus-4-6".into(),
            effort: "max".into(),
            worktree: ".".into(),
            rss_mib: 0.0,
            status_text: "Ready".into(),
            instructions: "Code".into(),
            powers: BotRole::CodingBuilder.default_powers(),
            avatar: BotRole::CodingBuilder.default_avatar().into(),
        };
        let b2 = Bot {
            name: "Marketing".into(),
            handle: "@marketing".into(),
            role: BotRole::GrowthBot,
            pool: PoolState::Hot,
            runtime: "gemini".into(),
            provider: "gemini".into(),
            model: "gemini-2.5-flash".into(),
            effort: "medium".into(),
            worktree: ".".into(),
            rss_mib: 0.0,
            status_text: "Ready".into(),
            instructions: "Growth".into(),
            powers: BotRole::GrowthBot.default_powers(),
            avatar: BotRole::GrowthBot.default_avatar().into(),
        };
        store.save_bot(&b1, "").unwrap();
        store.save_bot(&b2, "").unwrap();
        app.state.bots = vec![b1, b2];

        app.open_direct_chat("@coder");
        assert_eq!(app.active_provider, "claude");
        assert_eq!(app.active_model, "claude-opus-4-6");
        assert_eq!(app.active_effort, "max");

        // Background model sync must NOT overwrite the bot's saved model
        app.update_synced_models(
            "claude".into(),
            vec!["claude-sonnet-4-6".into(), "claude-haiku-4-5".into()],
        );
        assert_eq!(app.active_model, "claude-opus-4-6");

        // Switching to @marketing loads its own saved brain
        app.open_direct_chat("@marketing");
        assert_eq!(app.active_provider, "gemini");
        assert_eq!(app.active_model, "gemini-2.5-flash");
        assert_eq!(app.active_effort, "medium");

        // Restarting App::new_live restores last_active_bot (@marketing) and its brain
        let (tx2, _rx2) = mpsc::channel(128);
        let restarted = App::new_live(store, tx2);
        assert_eq!(restarted.active_bot.as_deref(), Some("@marketing"));
        assert_eq!(restarted.active_provider, "gemini");
        assert_eq!(restarted.active_model, "gemini-2.5-flash");
        assert_eq!(restarted.active_effort, "medium");
    }

    #[test]
    fn thinking_and_tool_calls_persist_after_finish_stream_turn() {
        let store = QuelStore::open_in_memory().unwrap();
        let (tx, _rx) = mpsc::channel(128);
        let mut app = App::new_live(store.clone(), tx);
        app.open_direct_chat("@builder");
        let tid = "direct:@builder";
        app.push_message_to_thread(
            tid,
            ChatMessage {
                sender: "builder".into(),
                handle: "@builder".into(),
                timestamp: "now".into(),
                body: String::new(),
                thinking: None,
                thinking_expanded: false,
                tool_calls: Vec::new(),
                duration_ms: None,
                ask_card: None,
                is_user: false,
            },
        );
        app.thread_runs.insert(
            1,
            ThreadRunState::new("claude/sonnet".into(), None, false)
                .with_target(tid, "@builder", None)
                .bind_turn(1, CancellationToken::new()),
        );

        app.append_thinking_delta(tid, "Inspecting workspace files...");
        app.record_tool_started(tid, "read_file".into(), "Cargo.toml".into());
        app.record_tool_finished(tid, "read_file".into(), true, "Cargo.toml".into());
        app.append_stream_delta(tid, "All checks pass.");
        app.finish_stream_turn(tid, "All checks pass.".into(), "claude/sonnet");

        let last = app.state.direct_messages.last().unwrap();
        assert_eq!(last.body, "All checks pass.");
        assert_eq!(
            last.thinking.as_deref(),
            Some("Inspecting workspace files...")
        );
        assert_eq!(last.tool_calls.len(), 1);
        assert_eq!(last.tool_calls[0].name, "read_file");
        assert_eq!(last.tool_calls[0].ok, Some(true));
        assert!(last.duration_ms.is_some());

        // Persisted in SQLite too
        let persisted = store.list_messages(tid, 10).unwrap();
        let saved = persisted.last().unwrap();
        assert_eq!(
            saved.thinking.as_deref(),
            Some("Inspecting workspace files...")
        );
        assert_eq!(saved.tool_calls.len(), 1);
        assert_eq!(saved.tool_calls[0].name, "read_file");
    }

    #[test]
    fn split_thread_delegation_isolates_threads_and_handles_parallel_runs() {
        let store = QuelStore::open_in_memory().unwrap();
        let (tx, mut rx) = mpsc::channel(128);
        let mut app = App::new_live(store, tx);
        app.permission_mode = PermissionMode::AutoAcceptEdits;
        app.state.bots = vec![
            Bot {
                name: "Bot1".into(),
                handle: "@bot1".into(),
                role: BotRole::CodingBuilder,
                pool: PoolState::Hot,
                runtime: "claude".into(),
                provider: "claude".into(),
                model: "claude-sonnet-4-6".into(),
                effort: "high".into(),
                worktree: ".".into(),
                rss_mib: 0.0,
                status_text: "Ready".into(),
                instructions: "Lead".into(),
                powers: BotRole::CodingBuilder.default_powers(),
                avatar: BotRole::CodingBuilder.default_avatar().into(),
            },
            Bot {
                name: "Bot2".into(),
                handle: "@bot2".into(),
                role: BotRole::GrowthBot,
                pool: PoolState::Hot,
                runtime: "gemini".into(),
                provider: "gemini".into(),
                model: "gemini-2.5-pro".into(),
                effort: "high".into(),
                worktree: ".".into(),
                rss_mib: 0.0,
                status_text: "Ready".into(),
                instructions: "Marketing".into(),
                powers: BotRole::GrowthBot.default_powers(),
                avatar: BotRole::GrowthBot.default_avatar().into(),
            },
        ];

        app.open_direct_chat("@bot1");
        app.send_chat_message("Please ask @bot2 to draft a hero image concept".into());

        // Dispatched turn must target direct:@bot2 with @bot2's own provider/model and read-only Plan mode
        let dispatched = rx.try_recv().expect("should dispatch delegated turn");
        match dispatched {
            BackendDispatch::ChatTurn {
                thread_id,
                bot_handle,
                runtime,
                model,
                permission_mode,
                ..
            } => {
                assert_eq!(thread_id, "direct:@bot2");
                assert_eq!(bot_handle, "@bot2");
                assert_eq!(runtime, "gemini");
                assert_eq!(model, "gemini-2.5-pro");
                assert_eq!(permission_mode, PermissionMode::Plan);
            }
            other => panic!("expected ChatTurn, got {other:?}"),
        }

        // Caller thread direct:@bot1 has user message + handoff card (no @bot2 streaming placeholder)
        assert_eq!(app.state.direct_messages.len(), 2);
        assert!(
            app.state.direct_messages[1]
                .body
                .contains("Delegated to @bot2")
        );
        assert!(app.is_bot_working("@bot2"));
        assert!(!app.is_bot_working("@bot1"));

        // Start a parallel run in direct:@bot1 to ensure thread_runs never collide
        let (bot1_turn_id, bot1_tok) = app.allocate_turn_token();
        app.thread_runs.insert(
            bot1_turn_id,
            ThreadRunState::new("claude/sonnet".into(), None, false)
                .with_target("direct:@bot1", "@bot1", None)
                .bind_turn(bot1_turn_id, bot1_tok),
        );
        app.record_tool_started("direct:@bot1", "repospine".into(), "App".into());
        app.append_thinking_delta("direct:@bot2", "Brainstorming 3 hero concepts");
        app.record_tool_started(
            "direct:@bot2",
            "imagegen".into(),
            "studio/bot2/hero.png".into(),
        );
        app.record_tool_finished(
            "direct:@bot2",
            "imagegen".into(),
            true,
            "studio/bot2/hero.png".into(),
        );
        app.append_stream_delta(
            "direct:@bot2",
            "Hero concept ready!\nSaved asset to studio/bot2/hero.png",
        );

        // Verify direct:@bot1 never received @bot2's thinking or tool calls
        let bot1_run = app.latest_run_for_thread("direct:@bot1").unwrap();
        assert_eq!(bot1_run.tool_calls.len(), 1);
        assert_eq!(bot1_run.tool_calls[0].name, "repospine");
        assert!(
            app.state
                .direct_messages
                .iter()
                .all(|m| !m.body.contains("Hero concept ready!"))
        );

        // Finish @bot2's turn -> direct:@bot2 keeps full details, direct:@bot1 gets Completion Summary Card
        app.finish_stream_turn(
            "direct:@bot2",
            "Hero concept ready!\nSaved asset to studio/bot2/hero.png".into(),
            "gemini/gemini-2.5-pro",
        );

        assert!(!app.is_bot_working("@bot2"));
        assert!(app.is_bot_unread("@bot2"));
        assert!(app.is_bot_working("@bot1"));

        // Caller thread direct:@bot1 now has: user msg + updated handoff card + completion summary card
        assert_eq!(app.state.direct_messages.len(), 3);
        assert!(app.state.direct_messages[1].body.contains("✓ Completed in"));
        let summary = &app.state.direct_messages[2];
        assert!(summary.body.contains("✓ **@bot2 completed task"));
        assert!(summary.body.contains("Hero concept ready!"));
        assert!(summary.body.contains("studio/bot2/hero.png"));

        // Target thread direct:@bot2 has incoming task + full reply with thinking & tool_calls
        let bot2_msgs = app.thread_messages_cache.get("direct:@bot2").unwrap();
        assert_eq!(bot2_msgs.len(), 2);
        assert!(bot2_msgs[0].body.contains("← Delegated from @bot1"));
        assert_eq!(
            bot2_msgs[1].thinking.as_deref(),
            Some("Brainstorming 3 hero concepts")
        );
        assert_eq!(bot2_msgs[1].tool_calls.len(), 1);
        assert_eq!(bot2_msgs[1].tool_calls[0].name, "imagegen");
    }

    fn test_bot(handle: &str, role: BotRole) -> Bot {
        Bot {
            name: handle.trim_start_matches('@').into(),
            handle: handle.into(),
            role,
            pool: PoolState::Cold,
            runtime: "claude".into(),
            provider: "claude".into(),
            model: "default".into(),
            effort: "high".into(),
            worktree: ".".into(),
            rss_mib: 0.0,
            status_text: "Ready".into(),
            instructions: String::new(),
            powers: role.default_powers(),
            avatar: role.default_avatar().into(),
        }
    }

    fn placeholder(handle: &str, body: &str) -> ChatMessage {
        ChatMessage {
            sender: handle.trim_start_matches('@').into(),
            handle: handle.into(),
            timestamp: "now".into(),
            body: body.into(),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: false,
        }
    }

    /// Live app with two bots; `@bot1` focused and `@bot2` running in the background.
    fn live_app_two_bots() -> (App, mpsc::Receiver<BackendDispatch>) {
        let (tx, rx) = mpsc::channel(128);
        let mut app = App::new_live(QuelStore::open_in_memory().unwrap(), tx);
        app.state.bots = vec![
            test_bot("@bot1", BotRole::CodingBuilder),
            test_bot("@bot2", BotRole::GrowthBot),
        ];
        app.open_direct_chat("@bot1");
        (app, rx)
    }

    fn start_run(app: &mut App, thread: &str) -> CancellationToken {
        let (turn_id, tok) = app.allocate_turn_token();
        let handle = thread.strip_prefix("direct:").unwrap_or("");
        app.thread_runs.insert(
            turn_id,
            ThreadRunState::new("claude/default".into(), None, false)
                .with_target(thread, handle, None)
                .bind_turn(turn_id, tok.clone()),
        );
        tok
    }

    #[test]
    fn esc_cancels_only_focused_thread_dispatches_cancel_turn_and_persists_tag() {
        let (mut app, mut rx) = live_app_two_bots();
        app.state
            .direct_messages
            .push(placeholder("@bot1", "Partial reply"));
        app.thread_messages_cache.insert(
            "direct:@bot1".into(),
            vec![placeholder("@bot1", "Partial reply")],
        );
        let tok1 = start_run(&mut app, "direct:@bot1");
        let tok2 = start_run(&mut app, "direct:@bot2");
        assert_eq!(app.active_turn_count(), 2);

        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

        assert!(tok1.is_cancelled());
        assert!(!tok2.is_cancelled(), "background bot must keep running");
        assert!(matches!(
            rx.try_recv().unwrap(),
            BackendDispatch::CancelTurn { thread_id } if thread_id == "direct:@bot1"
        ));
        assert!(!app.has_running_turn_in_thread("direct:@bot1"));
        assert!(app.has_running_turn_in_thread("direct:@bot2"));
        assert_eq!(app.active_turn_count(), 1);
        let body = &app.state.direct_messages.last().unwrap().body;
        assert!(
            body.starts_with("Partial reply") && body.ends_with(CANCELLED_TAG),
            "{body}"
        );
        let saved = app
            .store
            .as_ref()
            .unwrap()
            .list_messages("direct:@bot1", 10)
            .unwrap();
        assert!(saved.last().unwrap().body.ends_with(CANCELLED_TAG));

        // Ctrl+C cancels the remaining run first, then quits when idle
        app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(!app.should_quit);
        assert_eq!(app.active_turn_count(), 0);
        assert!(!app.is_busy());
        app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(app.should_quit);
    }

    #[test]
    fn background_image_and_failure_do_not_bleed_into_focused_bot() {
        let (mut app, _rx) = live_app_two_bots();
        app.state
            .direct_messages
            .push(placeholder("@bot1", "bot1 conversation"));
        let before = app.state.direct_messages.len();

        start_run(&mut app, "direct:@bot2");
        app.complete_image_turn("direct:@bot2", placeholder("@studio", "image for bot2"));
        assert_eq!(
            app.state.direct_messages.len(),
            before,
            "image bled into focused bot"
        );
        assert!(app.is_bot_unread("@bot2"));
        assert_eq!(app.active_turn_count(), 0);
        assert!(!app.is_busy());
        let saved = app
            .store
            .as_ref()
            .unwrap()
            .list_messages("direct:@bot2", 10)
            .unwrap();
        assert_eq!(saved.last().unwrap().body, "image for bot2");

        // TurnFailed for a background thread: spinner cleared, error only in that thread
        app.thread_messages_cache
            .insert("direct:@bot2".into(), vec![placeholder("@bot2", "")]);
        start_run(&mut app, "direct:@bot2");
        assert!(app.is_busy());
        app.fail_thread_turn("direct:@bot2", "boom");
        assert_eq!(app.active_turn_count(), 0);
        assert!(app.thread_runs.is_empty());
        assert!(!app.is_busy());
        assert_eq!(app.state.direct_messages.len(), before);
        assert!(
            app.thread_messages_cache["direct:@bot2"]
                .last()
                .unwrap()
                .body
                .contains("boom")
        );
        assert!(app.is_bot_unread("@bot2"));

        // Focused thread failure + double-failure/cancel never underflow active_turns
        start_run(&mut app, "direct:@bot1");
        app.fail_thread_turn("direct:@bot1", "focused boom");
        app.fail_thread_turn("direct:@bot1", "focused boom");
        app.handle_turn_cancelled("direct:@bot1");
        assert_eq!(app.active_turn_count(), 0);
        assert!(!app.is_busy());
        assert!(
            app.state
                .direct_messages
                .last()
                .unwrap()
                .body
                .contains("focused boom")
        );

        // Backend TurnCancelled for an already-cleared thread is a no-op; for a cancelled run it cleans up
        let tok = start_run(&mut app, "direct:@bot2");
        app.handle_turn_cancelled("direct:@bot2");
        assert!(
            app.is_busy(),
            "fresh run must not be cancelled by a stale event"
        );
        tok.cancel();
        app.handle_turn_cancelled("direct:@bot2");
        assert_eq!(app.active_turn_count(), 0);
        assert!(!app.is_busy());
    }

    #[test]
    fn chat_turn_carries_worktree_and_per_bot_warden_policy() {
        let tmp = std::env::temp_dir().join(format!("quel-wt-{}", uuid_like()));
        std::fs::create_dir_all(&tmp).unwrap();
        let (mut app, mut rx) = live_app_two_bots();
        app.permission_mode = PermissionMode::AutoAcceptEdits;
        app.state.bots[0].worktree = tmp.to_string_lossy().into_owned();
        app.open_direct_chat("@bot1");
        app.send_chat_message("hello".into());
        let BackendDispatch::ChatTurn {
            worktree,
            warden_policy,
            allow_unsandboxed,
            thread_id,
            ..
        } = rx.try_recv().expect("ChatTurn")
        else {
            panic!("expected ChatTurn");
        };
        assert_eq!(thread_id, "direct:@bot1");
        assert_eq!(worktree, tmp);
        assert!(!allow_unsandboxed);
        assert!(warden_policy.write_paths.contains(&tmp));
        assert!(warden_policy.requires_warden());
        let yaml = warden_policy.to_yaml();
        assert!(!yaml.contains(".ssh") && !yaml.contains(".aws") && !yaml.contains(".gnupg"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn model_popup_live_filters_and_scrolls_large_catalog() {
        let mut app = App::new();
        app.active_provider = "openrouter".into();
        let mut catalog: Vec<String> = (0..180).map(|i| format!("vendor/model-{i}")).collect();
        catalog.push("google/gemini-2.5-flash".into());
        catalog.push("google/gemini-2.5-flash-lite".into());
        catalog.push("anthropic/claude-sonnet-4".into());
        catalog.push("anthropic/claude-opus-4".into());
        app.update_synced_models("openrouter".into(), catalog);

        app.focus = FocusPane::Composer;
        app.composer_lines = vec!["@model ".into()];
        app.composer_row = 0;
        app.sync_slash_popup();
        assert!(app.slash_popup_open);
        assert_eq!(app.popup_kind, ComposerPopupKind::Model);
        assert_eq!(app.model_popup_counts(), (184, 184));

        // PageDown / PageUp scrolling on large catalog
        app.handle_key(KeyEvent::new(KeyCode::PageDown, KeyModifiers::NONE));
        assert_eq!(app.slash_selected, 10);
        app.handle_key(KeyEvent::new(KeyCode::PageDown, KeyModifiers::NONE));
        assert_eq!(app.slash_selected, 20);
        app.handle_key(KeyEvent::new(KeyCode::PageUp, KeyModifiers::NONE));
        assert_eq!(app.slash_selected, 10);

        // Live substring filtering: `@model flash`
        app.composer_lines = vec!["@model flash".into()];
        app.sync_slash_popup();
        assert!(app.slash_popup_open);
        assert_eq!(app.model_popup_counts(), (2, 184));
        let opts = app.active_popup_options();
        assert_eq!(opts.len(), 2);
        assert_eq!(opts[0].value, "google/gemini-2.5-flash");

        // Selecting a filtered model strips `@model flash` cleanly and updates active_model
        app.apply_inline_popup_selection(opts[0].value.clone());
        assert_eq!(app.active_model, "google/gemini-2.5-flash");
        assert!(app.composer_text().trim().is_empty());
        assert!(!app.slash_popup_open);
    }

    #[test]
    fn playground_multi_session_detach_ctrl_g_and_close_ctrl_shift_w() {
        let mut app = App::new();
        let id1 = app
            .spawn_playground("sh-one", "/bin/sh", vec![])
            .expect("spawn first playground");
        let id2 = app
            .spawn_playground("sh-two", "/bin/sh", vec![])
            .expect("spawn second playground");
        assert_eq!(app.pty_manager.len(), 2);
        assert_eq!(
            app.state.screen,
            Screen::Playground {
                session_id: id2.clone()
            }
        );
        assert_eq!(app.focus, FocusPane::Main);

        // Ctrl+G detaches focus to Sidebar without killing either playground
        app.handle_key(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL));
        assert_eq!(app.focus, FocusPane::Sidebar);
        assert_eq!(app.pty_manager.len(), 2);

        // Ctrl+G again re-enters the playground
        app.handle_key(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL));
        assert_eq!(app.focus, FocusPane::Main);

        // Alt+1 switches to first playground tab
        app.handle_key(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::ALT));
        assert_eq!(
            app.state.screen,
            Screen::Playground {
                session_id: id1.clone()
            }
        );

        // Ctrl+Shift+W closes active playground and switches to remaining session
        app.handle_key(KeyEvent::new(
            KeyCode::Char('W'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ));
        assert_eq!(app.pty_manager.len(), 1);
        assert_eq!(
            app.state.screen,
            Screen::Playground {
                session_id: id2.clone()
            }
        );

        // Close second playground -> returns to TeamChat cleanly
        app.handle_key(KeyEvent::new(
            KeyCode::Char('W'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ));
        assert!(app.pty_manager.is_empty());
        assert_eq!(app.state.screen, Screen::TeamChat);
    }

    #[test]
    fn slash_chat_never_targets_delete_and_description_never_auto_executes() {
        let mut app = App::new_demo();
        let initial_bots = app.state.bots.len();
        app.focus = FocusPane::Composer;

        for ch in "/chat".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        let filtered = app.filtered_slash_commands();
        assert!(filtered.iter().all(|c| c.name != "/delete-bot"));

        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(app.state.screen, Screen::DirectChat { .. }));
        assert_eq!(app.state.bots.len(), initial_bots);
        assert!(app.pending_destructive_command.is_none());

        // Description-only query (`/keychain` only matches description of `/providers` and `/settings`)
        app.state.screen = Screen::Entry;
        app.focus = FocusPane::Composer;
        for ch in "/keychain".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.state.screen, Screen::Entry);
        assert!(
            app.state
                .status_toast
                .as_deref()
                .is_some_and(|t| t.contains("Unknown command: /keychain"))
        );
    }

    #[test]
    fn destructive_commands_require_exact_or_explicit_selection_and_confirmation() {
        let mut app = App::new_demo();
        let initial_bots = app.state.bots.len();
        app.open_direct_chat("@builder");
        app.state.direct_messages.push(ChatMessage {
            sender: "You".into(),
            handle: "@you".into(),
            timestamp: "now".into(),
            body: "keep me".into(),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: true,
        });
        app.focus = FocusPane::Composer;

        // Fuzzy `/del` + Enter must NOT auto-select or execute `/delete-bot`
        for ch in "/del".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.pending_destructive_command.is_none());
        assert_eq!(app.state.bots.len(), initial_bots);

        // Exact silent alias `/delete-bot` + Enter opens [y/N] confirmation
        app.focus = FocusPane::Composer;
        for ch in "/delete-bot".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(
            app.pending_destructive_command.as_deref(),
            Some("/delete-bot")
        );
        app.handle_key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE));
        assert!(app.pending_destructive_command.is_none());

        // Exact `/clear` + Enter opens [y/N] confirmation; Enter defaults to No (cancels)
        for ch in "/clear".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.pending_destructive_command.as_deref(), Some("/clear"));
        assert!(!app.state.direct_messages.is_empty());

        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.pending_destructive_command.is_none());
        assert!(!app.state.direct_messages.is_empty());

        // Exact `/clear` + Enter + 'y' executes and clears messages
        for ch in "/clear".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.pending_destructive_command.as_deref(), Some("/clear"));
        app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(app.pending_destructive_command.is_none());
        assert!(app.state.direct_messages.is_empty());

        // Exact `/reset` + Enter requires confirmation too
        for ch in "/reset".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.pending_destructive_command.as_deref(), Some("/reset"));
        app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(app.pending_destructive_command.is_none());
    }

    #[test]
    fn composer_soft_wraps_and_clamps_height_between_one_and_six() {
        // Empty text -> 1 line
        assert_eq!(crate::ui::wrap_composer_lines("", 80).len(), 1);
        assert_eq!(crate::ui::composer_input_height("", 80), 1);

        // Wrap width uses inner_width.max(10), so 45 chars at width 20 wraps into 3 lines,
        // and width 5 clamps to 10 (15 chars -> 2 lines)
        let forty_five = "a".repeat(45);
        assert_eq!(crate::ui::wrap_composer_lines(&forty_five, 20).len(), 3);
        assert_eq!(crate::ui::composer_input_height(&forty_five, 20), 3);
        let fifteen = "a".repeat(15);
        assert_eq!(crate::ui::wrap_composer_lines(&fifteen, 5).len(), 2);
        assert_eq!(crate::ui::composer_input_height(&fifteen, 5), 2);

        // 8 explicit lines -> wrapped count is 8, height clamps to 6
        let eight_lines = "line1\nline2\nline3\nline4\nline5\nline6\nline7\nline8";
        assert_eq!(crate::ui::wrap_composer_lines(eight_lines, 80).len(), 8);
        assert_eq!(crate::ui::composer_input_height(eight_lines, 80), 6);

        // Shift+Enter and Alt+Enter insert newlines; Enter sends
        let mut app = App::new_demo();
        app.focus = FocusPane::Composer;
        app.handle_paste("hello");
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT));
        app.handle_paste("world");
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT));
        app.handle_paste("!");
        assert_eq!(app.composer_lines, vec!["hello", "world", "!"]);
        assert_eq!(
            crate::ui::composer_input_height(&app.composer_text(), 80),
            3
        );
    }

    #[test]
    fn composer_attachment_chips_add_remove_and_pass_to_turn_payload() {
        let mut app = App::new_demo();
        app.open_direct_chat("@builder");
        app.permission_mode = PermissionMode::FullAccess;
        let (tx, mut rx) = mpsc::channel::<BackendDispatch>(128);
        app.dispatch_tx = Some(tx);

        let p1 = std::path::PathBuf::from(".quel/attachments/img-1.png");
        let p2 = std::path::PathBuf::from(".quel/attachments/img-2.png");
        assert_eq!(app.attach_composer_image(p1.clone()), "paste-1.png");
        assert_eq!(app.attach_composer_image(p2.clone()), "paste-2.png");
        assert_eq!(app.composer_attachments.len(), 2);

        // Remove first chip
        let removed = app.remove_composer_attachment(0).unwrap();
        assert_eq!(removed.label, "paste-1.png");
        assert_eq!(app.composer_attachments.len(), 1);
        assert_eq!(app.composer_attachments[0].label, "paste-2.png");

        // Sending a message includes remaining attachment path in turn payload and clears chips
        app.focus = FocusPane::Composer;
        app.handle_paste("Check this screenshot");
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.composer_attachments.is_empty());

        let msg = rx.try_recv().expect("expected ChatTurn dispatch");
        match msg {
            BackendDispatch::ChatTurn { user_prompt, .. } => {
                assert!(user_prompt.contains("Check this screenshot"));
                assert!(user_prompt.contains("img-2.png"));
                assert!(!user_prompt.contains("img-1.png"));
            }
            other => panic!("expected ChatTurn, got {other:?}"),
        }
    }

    #[test]
    fn shift_tab_cycles_permission_modes_via_backtab_and_tab_shift() {
        let mut app = App::new_demo();
        app.permission_mode = PermissionMode::Plan;

        // Way 1: KeyCode::BackTab (most Linux terminals)
        app.handle_key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::NONE));
        assert_eq!(app.permission_mode, PermissionMode::Manual);

        // Way 2: KeyCode::Tab + KeyModifiers::SHIFT (Kitty/Ghostty/WezTerm CSI u)
        app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::SHIFT));
        assert_eq!(app.permission_mode, PermissionMode::AutoAcceptEdits);

        app.handle_key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
        assert_eq!(app.permission_mode, PermissionMode::FullAccess);

        app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::SHIFT));
        assert_eq!(app.permission_mode, PermissionMode::Plan);
    }

    #[test]
    fn inline_action_approval_and_session_allowlist_scoping() {
        let mut app = App::new_demo();
        app.open_direct_chat("@builder");
        app.permission_mode = PermissionMode::AutoAcceptEdits;

        // Edits are auto-allowed in AutoAcceptEdits
        assert!(app.request_action_approval(
            "direct:@builder".into(),
            "@builder".into(),
            PendingActionKind::FileEdit {
                path: "src/lib.rs".into(),
                diff_preview: "+let x = 1;".into(),
            },
        ));
        assert!(app.pending_action_approval.is_none());

        // Shell commands ask inline in AutoAcceptEdits
        assert!(!app.request_action_approval(
            "direct:@builder".into(),
            "@builder".into(),
            PendingActionKind::ShellCommand {
                command: "cargo test --workspace".into(),
            },
        ));
        assert!(app.pending_action_approval.is_some());

        // Press `2` on Main pane -> allowlists `cargo test*` for this session
        app.focus = FocusPane::Main;
        app.handle_key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE));
        assert!(app.pending_action_approval.is_none());
        assert!(app.is_action_auto_allowed_for_thread(
            "direct:@builder",
            &PendingActionKind::ShellCommand {
                command: "cargo test -p quel-tui".into(),
            }
        ));
        // Never blindly unlocks unrelated or chained destructive commands
        assert!(!app.is_action_auto_allowed_for_thread(
            "direct:@builder",
            &PendingActionKind::ShellCommand {
                command: "cargo test && rm -rf /".into(),
            }
        ));
        assert!(!app.is_action_auto_allowed_for_thread(
            "direct:@builder",
            &PendingActionKind::ShellCommand {
                command: "git push --force".into(),
            }
        ));

        // Press `3` -> cancels action and focuses composer
        app.focus = FocusPane::Main;
        assert!(!app.request_action_approval(
            "direct:@builder".into(),
            "@builder".into(),
            PendingActionKind::ShellCommand {
                command: "git status".into(),
            },
        ));
        app.handle_key(KeyEvent::new(KeyCode::Char('3'), KeyModifiers::NONE));
        assert!(app.pending_action_approval.is_none());
        assert_eq!(app.focus, FocusPane::Composer);

        // Plan mode: `1` switches to AutoAcceptEdits & runs
        app.permission_mode = PermissionMode::Plan;
        assert!(!app.request_action_approval(
            "direct:@builder".into(),
            "@builder".into(),
            PendingActionKind::FileEdit {
                path: "src/main.rs".into(),
                diff_preview: "+// ok".into(),
            },
        ));
        app.focus = FocusPane::Main;
        app.handle_key(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE));
        assert_eq!(app.permission_mode, PermissionMode::AutoAcceptEdits);
        assert!(app.pending_action_approval.is_none());
    }

    #[test]
    fn inline_action_approval_works_from_composer_without_tab() {
        let mut app = App::new_demo();
        app.open_direct_chat("@builder");
        app.permission_mode = PermissionMode::AutoAcceptEdits;
        app.focus = FocusPane::Composer;
        app.clear_composer();

        // Down -> Enter picks option 2 from Composer and does NOT send a chat message.
        assert!(!app.request_action_approval(
            "direct:@builder".into(),
            "@builder".into(),
            PendingActionKind::ShellCommand {
                command: "cargo test --workspace".into(),
            },
        ));
        let msgs_before = app.state.direct_messages.len();
        app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.pending_action_approval.as_ref().unwrap().selected, 1);
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.pending_action_approval.is_none());
        assert!(app.is_action_auto_allowed_for_thread(
            "direct:@builder",
            &PendingActionKind::ShellCommand {
                command: "cargo test -p quel-tui".into(),
            }
        ));
        assert_eq!(app.state.direct_messages.len(), msgs_before);
        assert_eq!(app.composer_text(), "");

        // Char('1') immediately resolves option 1 from Composer.
        app.permission_mode = PermissionMode::Manual;
        assert!(!app.request_action_approval(
            "direct:@builder".into(),
            "@builder".into(),
            PendingActionKind::FileEdit {
                path: "src/main.rs".into(),
                diff_preview: "+// ok".into(),
            },
        ));
        app.focus = FocusPane::Composer;
        app.clear_composer();
        let msgs_before = app.state.direct_messages.len();
        app.handle_key(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE));
        assert!(app.pending_action_approval.is_none());
        assert_eq!(
            app.state.status_toast.as_deref(),
            Some("Allowed action once")
        );
        assert_eq!(app.state.direct_messages.len(), msgs_before);
        assert_eq!(app.composer_text(), "");

        // Esc resolves option 3 and clears pending_action_approval.
        assert!(!app.request_action_approval(
            "direct:@builder".into(),
            "@builder".into(),
            PendingActionKind::ShellCommand {
                command: "git status".into(),
            },
        ));
        app.focus = FocusPane::Composer;
        app.clear_composer();
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.pending_action_approval.is_none());
        assert_eq!(
            app.state.status_toast.as_deref(),
            Some("Action cancelled — tell the agent what to do instead")
        );
        assert_eq!(app.focus, FocusPane::Composer);
    }

    #[test]
    fn live_phase_labels_tool_pills_tips_and_idle_spinner_pause() {
        let mut app = App::new_demo();
        assert!(!app.is_busy());
        let before = app.spinner_tick;
        app.advance_spinner();
        assert_eq!(app.spinner_tick, before, "spinner must not tick while idle");

        let mut run = ThreadRunState::new("claude".into(), None, false);
        assert_eq!(
            crate::ui::phase1::live_phase_label(&run, ""),
            "Starting claude…"
        );
        run.phase = LiveRunPhase::LaunchingWarden;
        assert_eq!(
            crate::ui::phase1::live_phase_label(&run, ""),
            "Starting claude…"
        );
        run.phase = LiveRunPhase::WaitingForModel;
        assert_eq!(
            crate::ui::phase1::live_phase_label(&run, ""),
            "Waiting for model…"
        );
        run.thinking_buffer = "planning".into();
        assert_eq!(crate::ui::phase1::live_phase_label(&run, ""), "Reasoning…");
        run.thinking_buffer.clear();
        run.phase = LiveRunPhase::AwaitingWardenApproval;
        assert_eq!(
            crate::ui::phase1::live_phase_label(&run, ""),
            "Warden approval…"
        );
        run.phase = LiveRunPhase::Thinking;
        assert_eq!(crate::ui::phase1::live_phase_label(&run, ""), "Thinking…");

        run.tool_calls.push(ToolCallRecord {
            name: "read_file".into(),
            summary: "src/main.rs".into(),
            ok: None,
            duration_ms: None,
        });
        assert_eq!(
            crate::ui::phase1::live_phase_label(&run, ""),
            "Reading src/main.rs…"
        );

        run.tool_calls[0].ok = Some(true);
        run.tool_calls.push(ToolCallRecord {
            name: "generate_image".into(),
            summary: "hero_card".into(),
            ok: None,
            duration_ms: None,
        });
        assert_eq!(
            crate::ui::phase1::live_phase_label(&run, ""),
            "Generating image (hero_card)…"
        );

        run.tool_calls[1].ok = Some(true);
        run.tool_calls.push(ToolCallRecord {
            name: "opencode".into(),
            summary: "big-pickle in quel".into(),
            ok: None,
            duration_ms: None,
        });
        assert_eq!(
            crate::ui::phase1::live_phase_label(&run, ""),
            "Running opencode (big-pickle in quel)…"
        );

        run.tool_calls[2].ok = Some(true);
        run.tool_calls.push(ToolCallRecord {
            name: "bash".into(),
            summary: "cargo test".into(),
            ok: None,
            duration_ms: None,
        });
        assert_eq!(
            crate::ui::phase1::live_phase_label(&run, ""),
            "Running cargo test…"
        );

        run.tool_calls[3].ok = Some(true);
        run.tool_calls.push(ToolCallRecord {
            name: "grep".into(),
            summary: "fn main".into(),
            ok: None,
            duration_ms: None,
        });
        assert_eq!(
            crate::ui::phase1::live_phase_label(&run, ""),
            "Searching fn main…"
        );

        run.tool_calls[4].ok = Some(true);
        assert_eq!(
            crate::ui::phase1::live_phase_label(&run, "Here is the fix:"),
            "Writing…"
        );
        run.phase = LiveRunPhase::AwaitingWardenApproval;
        assert_eq!(
            crate::ui::phase1::live_phase_label(&run, "Here is the fix:"),
            "Warden approval…"
        );
        run.phase = LiveRunPhase::Writing;

        // Collapsible tool pills grouping
        let pills = crate::ui::phase1::format_tool_pills(&[
            ToolCallRecord {
                name: "read".into(),
                summary: "a.rs".into(),
                ok: Some(true),
                duration_ms: Some(400),
            },
            ToolCallRecord {
                name: "read".into(),
                summary: "b.rs".into(),
                ok: Some(true),
                duration_ms: Some(400),
            },
            ToolCallRecord {
                name: "read".into(),
                summary: "c.rs".into(),
                ok: Some(true),
                duration_ms: Some(400),
            },
            ToolCallRecord {
                name: "bash".into(),
                summary: "cargo test".into(),
                ok: Some(true),
                duration_ms: Some(4100),
            },
        ]);
        assert_eq!(pills[0], (true, "Read 3 files · 1.2s".to_string()));
        assert_eq!(pills[1], (true, "Ran cargo test · 4.1s".to_string()));

        // Tips rotate across turns
        let first_tip = app.current_footer_tip();
        app.rotate_tip();
        assert_ne!(app.current_footer_tip(), first_tip);
    }

    #[test]
    fn wizard_avatar_tab_supports_presets_and_custom_override() {
        let mut app = App::new();
        app.execute_slash_command("/bot @emblem");
        assert!(app.wizard.is_some());
        {
            let w = app.wizard.as_mut().unwrap();
            w.step = 1; // 2. Avatar step
        }
        // Down selects next preset
        app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        let preset_av = app.wizard.as_ref().unwrap().avatar.clone();
        assert_eq!(preset_av, quel_core::AVATAR_PRESETS[1].0);

        // Backspace + typing custom override
        app.handle_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Char('★'), KeyModifiers::NONE));
        assert_eq!(app.wizard.as_ref().unwrap().avatar, "★");

        // Advance to Warden & Spawn (step 2) and confirm
        app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.wizard.as_ref().unwrap().step, 2);
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        let spawned = app
            .state
            .bots
            .iter()
            .find(|b| b.handle == "@emblem")
            .expect("spawned bot");
        assert_eq!(spawned.resolved_avatar(), "★");
    }

    #[test]
    fn workspace_threads_slash_commands_and_fast_switch_preserve_bots_and_settings() {
        let (mut app, _rx) = live_app_two_bots();
        app.open_direct_chat("@bot1");
        app.send_chat_message("Message in thread 1".into());
        assert_eq!(app.state.direct_messages.len(), 2); // user + placeholder

        let bots_before = app.state.bots.len();
        let prov_before = app.active_provider.clone();
        let perm_before = app.permission_mode;

        // `/thread new Fix bwrap` creates thread #2 with empty message buffer
        app.execute_slash_command("/thread new Fix bwrap");
        assert_eq!(app.workspace_threads.len(), 2);
        assert_eq!(app.active_thread_idx, 1);
        assert_eq!(app.active_workspace_thread().unwrap().1.title, "Fix bwrap");
        assert!(app.state.direct_messages.is_empty());

        // Bots, provider, and permission mode remain untouched
        assert_eq!(app.state.bots.len(), bots_before);
        assert_eq!(app.active_provider, prov_before);
        assert_eq!(app.permission_mode, perm_before);

        app.send_chat_message("Message in thread 2".into());
        assert_eq!(app.state.direct_messages.len(), 2);

        // `/thread rename` updates active thread title
        app.execute_slash_command("/thread rename Fix bwrap mounts");
        assert_eq!(
            app.active_workspace_thread().unwrap().1.title,
            "Fix bwrap mounts"
        );

        // `/thread switch 1` swaps back to thread #1's messages cleanly
        app.execute_slash_command("/thread switch 1");
        assert_eq!(app.active_thread_idx, 0);
        assert!(
            app.state.direct_messages[0]
                .body
                .contains("Message in thread 1")
        );

        // `/thread list` opens switcher overlay, `2` switches to thread #2
        app.execute_slash_command("/thread list");
        assert!(app.thread_switcher_open);
        app.handle_key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE));
        assert!(!app.thread_switcher_open);
        assert_eq!(app.active_thread_idx, 1);
        assert!(
            app.state.direct_messages[0]
                .body
                .contains("Message in thread 2")
        );
    }

    #[test]
    fn thread_engine_fork_pin_compact_rewind_and_bot_isolation() {
        let (mut app, _rx) = live_app_two_bots();
        app.open_direct_chat("@bot1");
        app.send_chat_message("alpha context for fork".into());
        app.send_chat_message("beta follow up".into());
        let src_id = app.active_thread_key_for_bot("@bot1");
        app.execute_slash_command("/thread pin 1");
        app.execute_slash_command("/thread mission task-alpha");
        app.execute_slash_command("/thread fork cloned work");
        assert!(
            app.workspace_threads
                .iter()
                .any(|t| t.title == "cloned work" && t.thread_kind == "fork")
        );
        assert_eq!(
            app.active_workspace_thread().unwrap().1.owner_bot_id,
            "@bot1"
        );
        app.execute_slash_command("/thread btw side note");
        assert!(app.btw_card.is_some());
        assert!(
            app.workspace_threads.iter().all(|t| t.thread_kind != "btw"),
            "BTW cards must not appear in THREADS"
        );
        app.close_btw_card();
        assert!(app.btw_card.is_none());
        app.execute_slash_command("/thread switch 1");
        for i in 0..10 {
            app.send_chat_message(format!("compact filler {i}"));
        }
        app.execute_slash_command("/thread compact 4");
        let store = app.store.clone().unwrap();
        let lossless = store.list_lossless_messages(&src_id).unwrap();
        assert!(lossless.len() >= 4);
        let active = store.list_active_context_messages(&src_id, 50).unwrap();
        assert!(active.len() <= lossless.len());
        app.execute_slash_command("/thread rewind 1");
        assert!(app.pending_destructive_command.is_some());
        app.execute_confirmed_slash_command("/thread rewind 1");
        app.pending_destructive_command = None;
        assert!(app.state.direct_messages.len() <= 2);

        app.open_direct_chat("@bot2");
        assert!(
            app.workspace_threads
                .iter()
                .all(|t| t.owner_bot_id.is_empty()
                    || t.owner_bot_id == "@bot2"
                    || t.default_bot_handle == "@bot2")
        );
        assert!(
            app.workspace_threads
                .iter()
                .all(|t| t.title != "cloned work")
        );
    }

    #[test]
    fn mission_split_picker_brainstorm_lock_and_needs_you() {
        let (mut app, _rx) = live_app_two_bots();
        app.open_direct_chat("@bot1");
        app.execute_slash_command("/mission");
        assert!(app.mission_picker_open);
        app.handle_key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE));
        assert!(!app.mission_picker_open);
        assert!(app.active_mission_id.is_some());

        app.execute_slash_command("/brainstorm");
        assert!(app.mission_clarify_id.is_some());
        app.send_chat_message("add a mission picker".into());
        assert!(app.mission_clarify_id.is_none());

        app.execute_slash_command("/mission lock");
        let threads_before_split = app.workspace_threads.len();
        app.execute_slash_command("/split a|b");
        assert_eq!(
            app.workspace_threads.len(),
            threads_before_split,
            "Phase 5: /split must never insert sub-agents into THREADS [+]"
        );
        assert_eq!(
            app.subagent_dock.as_ref().map(|d| d.phase),
            Some(crate::ui::subagents::SubAgentDockPhase::PreFlightRoster)
        );
        app.execute_slash_command("/split status");
        app.pending_action_approval = Some(PendingActionApproval {
            thread_id: "direct:@bot1".into(),
            bot_handle: "@bot1".into(),
            kind: PendingActionKind::ShellCommand {
                command: "cargo test".into(),
            },
            state: quel_core::ApprovalExecutionState::PendingApproval,
            selected: 0,
        });
        assert!(
            app.needs_you_label()
                .is_some_and(|s| s.contains("NeedsYou"))
        );
        app.pending_action_approval = None;
        app.needs_you_reason = Some("OOM".into());
        assert!(app.needs_you_label().unwrap().contains("OOM"));
        app.execute_slash_command("/split abort");
        assert!(app.pending_destructive_command.is_some());
        app.execute_confirmed_slash_command("/split abort");
        app.pending_destructive_command = None;
    }

    #[test]
    fn thread_artifacts_inject_context_into_chat_turn() {
        let tmp = std::env::temp_dir().join(format!("quel-art-{}", uuid_like()));
        std::fs::create_dir_all(&tmp).unwrap();
        let src_png = tmp.join("hero.png");
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([80, 90, 100, 255]));
        img.save(&src_png).unwrap();

        let (mut app, mut rx) = live_app_two_bots();
        app.open_direct_chat("@bot1");
        app.permission_mode = PermissionMode::FullAccess;

        app.record_thread_artifact(
            "direct:@bot1",
            &src_png.to_string_lossy(),
            "generated_image",
            "Minimalist amber cube on dark slate",
            "x_launch_card",
            "Gemini",
            None,
        );

        app.send_chat_message("Explain the composition".into());
        let first = rx.try_recv().expect("expected ChatTurn");
        match first {
            BackendDispatch::ChatTurn { system_prompt, .. } => {
                assert!(system_prompt.contains("THREAD ARTIFACTS (LATEST 3)"));
                assert!(system_prompt.contains("Minimalist amber cube on dark slate"));
                assert!(system_prompt.contains("hero.png"));
            }
            other => panic!("expected ChatTurn, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn imggen_and_rawimage_dispatch_selected_provider_and_launch_pack_hint() {
        let mut app = App::new_demo();
        let (tx, mut rx) = mpsc::channel::<BackendDispatch>(128);
        app.dispatch_tx = Some(tx);
        app.open_direct_chat("@builder");

        app.execute_slash_command("/imggen --local dark product card");
        match rx.try_recv().expect("expected GenerateImage for /imggen") {
            BackendDispatch::GenerateImage {
                provider, prompt, ..
            } => {
                assert_eq!(provider, ImageGenProvider::LocalSvg);
                assert_eq!(prompt, "dark product card");
            }
            other => panic!("expected GenerateImage, got {other:?}"),
        }

        app.execute_slash_command("/rawimage raw amber cube");
        match rx.try_recv().expect("expected GenerateImage for /rawimage") {
            BackendDispatch::GenerateImage {
                prompt, provider, ..
            } => {
                assert_eq!(prompt, "raw amber cube");
                assert_eq!(provider, app.studio_image_provider);
            }
            other => panic!("expected GenerateImage, got {other:?}"),
        }

        app.execute_slash_command("/imggen /tmp/does-not-exist-launch-pack.json");
        assert!(
            app.state
                .status_toast
                .as_deref()
                .is_some_and(|t| t.contains("quel-studio")),
            "missing launch pack must show a clean non-blocking hint"
        );
    }

    #[test]
    fn videogen_prompt_dispatches_generate_video_without_local_planner() {
        let mut app = App::new_demo();
        let (tx, mut rx) = tokio::sync::mpsc::channel(128);
        app.dispatch_tx = Some(tx);
        app.active_provider = "unconfigured-test-provider".into();
        app.native_keychain_providers.clear();
        app.connected_cloud_providers.clear();
        app.active_bot = None;
        app.state.bots.clear();
        app.state.screen = Screen::TeamChat;
        app.execute_slash_command("/videogen:technical make a video about Warden in 1080p 30fps");
        match rx.try_recv().expect("prompt must dispatch generate_video") {
            BackendDispatch::GenerateVideo {
                mode,
                prompt,
                storyboard,
                ..
            } => {
                assert_eq!(mode, "technical");
                assert_eq!(
                    prompt.as_deref(),
                    Some("make a video about Warden in 1080p 30fps")
                );
                assert!(storyboard.is_none());
            }
            other => panic!("expected GenerateVideo, got {other:?}"),
        }

        let mut app_launch = App::new_demo();
        let (tx3, mut rx3) = tokio::sync::mpsc::channel(128);
        app_launch.dispatch_tx = Some(tx3);
        app_launch.state.screen = Screen::TeamChat;
        app_launch.execute_slash_command("/videogen:x-launch launch reel for quel");
        assert!(matches!(
            rx3.try_recv(),
            Ok(BackendDispatch::GenerateVideo { .. })
        ));
        let job = app_launch
            .active_studio_job
            .as_ref()
            .expect("6-step Live Todo Card must appear immediately");
        assert_eq!(job.steps.len(), 6);
        let msgs: Vec<_> = app_launch
            .state
            .direct_messages
            .iter()
            .chain(app_launch.state.team_messages.iter())
            .collect();
        let user_pos = msgs
            .iter()
            .position(|m| m.is_user && m.body.contains("/videogen:x-launch"))
            .expect("user prompt message must be in transcript");
        let studio_pos = msgs
            .iter()
            .position(|m| m.handle == "@studio")
            .expect("@studio todo card must be in transcript");
        assert!(
            user_pos < studio_pos,
            "user prompt (idx {user_pos}) must appear before @studio todo card (idx {studio_pos})"
        );
        let mut run = ThreadRunState::new("t".into(), None, false);
        assert_eq!(
            crate::ui::phase1::live_activity_label(
                &run,
                "",
                app_launch.pending_video_plan.as_ref(),
                app_launch.active_studio_job.as_ref()
            ),
            "Generating x-launch video"
        );
        run.tool_calls.push(quel_core::ToolCallRecord {
            name: "read".into(),
            summary: "README.md".into(),
            ok: None,
            duration_ms: None,
        });
        assert_eq!(
            crate::ui::phase1::live_activity_label(
                &run,
                "",
                app_launch.pending_video_plan.as_ref(),
                app_launch.active_studio_job.as_ref()
            ),
            "Reading README.md…"
        );
        run.tool_calls.clear();
        app_launch.pending_video_plan = None;
        if let Some(job) = app_launch.active_studio_job.as_mut() {
            job.steps[0].status = StudioStepStatus::Done;
            job.steps[1].status = StudioStepStatus::Done;
            job.steps[3].status = StudioStepStatus::Active;
            job.steps[3].detail = Some("3/8".into());
        }
        assert_eq!(
            crate::ui::phase1::live_activity_label(
                &run,
                "",
                None,
                app_launch.active_studio_job.as_ref()
            ),
            "Voiceover · 3/8"
        );
        assert!(
            !sanitize_footer_paths("/home/alice/proj/.quel/media/videos/out.mp4").contains("~/…/")
        );
    }

    #[test]
    fn videogen_slash_commands_dispatch_all_modes() {
        let mut app = App::new_demo();
        let (tx, mut rx) = mpsc::channel::<BackendDispatch>(128);
        app.dispatch_tx = Some(tx);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("quel-videogen-test-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let storyboard = dir.join("storyboard.json");
        std::fs::write(&storyboard, "{}").unwrap();
        app.state.projects[0].path = dir.to_string_lossy().into_owned();

        for (cmd, expected_id) in [
            ("/videogen:auto", "x-launch"),
            ("/videogen:x-launch", "x-launch"),
            ("/videogen:reels-short", "reels-short"),
            ("/videogen:landing-loop", "landing-loop"),
            ("/videogen:technical", "technical"),
            ("/videogen:youtube-explainer", "youtube-explainer"),
            ("/videogen:changelog", "changelog"),
            ("/videogen:documentary", "documentary"),
            ("/videogen:concept", "concept"),
            ("/videogen:marketing", "x-launch"),
            ("/videogen:presenter", "youtube-explainer"),
        ] {
            app.execute_slash_command(cmd);
            match rx.try_recv().expect("expected GenerateVideo") {
                BackendDispatch::GenerateVideo {
                    mode,
                    storyboard: picked,
                    out_dir,
                    prompt,
                    ..
                } => {
                    assert_eq!(mode, expected_id, "{cmd}");
                    assert_eq!(picked.as_deref(), Some(storyboard.as_path()), "{cmd}");
                    assert!(prompt.is_none(), "{cmd}");
                    assert_eq!(out_dir, dir.join(".quel/media/videos"));
                }
                other => panic!("expected GenerateVideo for {cmd}, got {other:?}"),
            }
            assert!(app.video_render_active, "render must mark itself active");
            app.video_render_active = false;
        }

        app.execute_slash_command("/videogen --modes");
        match rx.try_recv().expect("expected ListVideoModes") {
            BackendDispatch::ListVideoModes { .. } => {}
            other => panic!("expected ListVideoModes, got {other:?}"),
        }

        app.execute_slash_command("/videogen:bogus");
        assert!(rx.try_recv().is_err());
        let toast = app.state.status_toast.clone().unwrap_or_default();
        assert!(toast.contains("Unknown video mode"), "got: {toast}");
        for id in quel_core::VIDEO_MODE_IDS {
            assert!(
                toast.contains(id),
                "unknown-mode hint must list `{id}`: {toast}"
            );
        }

        app.state.screen = Screen::TeamChat;
        app.execute_slash_command(
            "/videogen:technical Render a 70-second, 1080p 30fps technical video about local agents",
        );
        match rx.try_recv().expect("prompt must dispatch GenerateVideo") {
            BackendDispatch::GenerateVideo { mode, prompt, .. } => {
                assert_eq!(mode, "technical");
                assert!(prompt.as_deref().unwrap().contains("70-second"));
            }
            other => panic!("expected GenerateVideo, got {other:?}"),
        }
        app.video_render_active = false;

        // Explicit storyboard.json dispatches and blocks a second concurrent render.
        app.execute_slash_command(&format!("/videogen:technical {}", storyboard.display()));
        match rx
            .try_recv()
            .expect("expected GenerateVideo for storyboard.json")
        {
            BackendDispatch::GenerateVideo { mode, .. } => {
                assert_eq!(mode, "technical");
            }
            other => panic!("expected GenerateVideo, got {other:?}"),
        }
        assert!(
            app.video_render_active,
            "storyboard render must mark itself active"
        );
        app.execute_slash_command(&format!("/videogen:technical {}", storyboard.display()));
        assert!(
            rx.try_recv().is_err(),
            "a second video render must not start while one is active"
        );
        assert!(
            app.state
                .status_toast
                .as_deref()
                .is_some_and(|t| t.contains("already running")),
            "second render must show a clean already-running status"
        );
        app.video_render_active = false;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bot_create_action_in_finish_stream_turn_persists_to_sqlite_and_renders_inline_card() {
        let store = QuelStore::open_in_memory().unwrap();
        let (tx, _rx) = mpsc::channel(128);
        let mut app = App::new_live(store.clone(), tx);
        app.open_direct_chat("@lead");

        let reply = "Spawning two specialists for your repo.\n\n\
            [[QUEL_CREATE_BOT: {\"name\":\"Sec Review\",\"handle\":\"@sec-review\",\"role\":\"Reviewer\",\"avatar\":\"🛡\",\"instructions\":\"Audit Rust code for memory safety and secrets.\",\"powers\":{\"read_repo\":true,\"edit_worktree\":true,\"run_shell\":true,\"shared_mcp\":true}}]]\n\
            [[QUEL_CREATE_BOT: {\"name\":\"Docs Writer\",\"handle\":\"@docs-writer\",\"role\":\"ResearchRea\",\"avatar\":\"🔬\",\"instructions\":\"Write accurate docs from code.\"}]]";

        start_run(&mut app, "direct:@lead");
        app.finish_stream_turn("direct:@lead", reply.into(), "claude/sonnet");

        // Both bots added to app state & persisted to SQLite
        let saved = store.list_bots().unwrap();
        let sec = saved
            .iter()
            .find(|b| b.handle == "@sec-review")
            .expect("sec bot");
        let docs = saved
            .iter()
            .find(|b| b.handle == "@docs-writer")
            .expect("docs bot");
        assert!(!sec.powers.edit_worktree);
        assert!(!sec.powers.run_shell);
        assert!(!docs.powers.edit_worktree);

        // Inline card rendered in chat and raw [[QUEL_CREATE_BOT:...]] stripped
        let last_msg = app.state.direct_messages.last().unwrap();
        assert!(!last_msg.body.contains("QUEL_CREATE_BOT"));
        assert!(last_msg.body.contains("✨ Created 🛡 @sec-review"));
        assert!(last_msg.body.contains("read-only) — ready to use"));
        assert!(last_msg.body.contains("✨ Created 🔬 @docs-writer"));
    }

    #[test]
    fn mentions_anywhere_autocomplete_and_shared_thread_routing() {
        let (mut app, mut rx) = live_app_two_bots();
        app.open_direct_chat("@bot1");
        app.create_workspace_thread(Some("Shared Sprint"));
        let shared_tid = app.active_workspace_thread().unwrap().1.id.clone();

        // 1. `@` triggers autocomplete on line 2 (middle/end of prompt, not just pos 0)
        app.focus = FocusPane::Composer;
        app.handle_paste("Check the build");
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT));
        app.handle_paste("and ask @bo");
        assert!(app.slash_popup_open);
        assert_eq!(app.popup_kind, ComposerPopupKind::AtTrigger);
        app.clear_composer();

        // 2. 1 mention at the END routes to @bot2 INSIDE the shared thread (no isolated DM hijack)
        app.record_thread_artifact(
            &shared_tid,
            "/tmp/shared.png",
            "generated_image",
            "Shared visual",
            "editorial",
            "Gemini",
            None,
        );
        app.send_chat_message("explain that visual @bot2".into());
        let first = rx.try_recv().expect("expected ChatTurn");
        match first {
            BackendDispatch::ChatTurn {
                thread_id,
                bot_handle,
                system_prompt,
                ..
            } => {
                assert_eq!(thread_id, shared_tid);
                assert_eq!(bot_handle, "@bot2");
                assert!(system_prompt.contains("Shared visual"));
            }
            other => panic!("expected ChatTurn, got {other:?}"),
        }

        // 3. 2+ mentions WITH sequential cue ("then") runs bot1 first, then chains bot2 on finish
        app.send_chat_message("@bot1 draft the patch then @bot2 review it".into());
        let seq1 = rx.try_recv().expect("first sequential turn");
        match seq1 {
            BackendDispatch::ChatTurn {
                thread_id,
                bot_handle,
                ..
            } => {
                assert_eq!(thread_id, shared_tid);
                assert_eq!(bot_handle, "@bot1");
            }
            other => panic!("expected ChatTurn, got {other:?}"),
        }
        assert!(rx.try_recv().is_err(), "second bot must wait for first");
        app.finish_stream_turn(&shared_tid, "Drafted patch v1".into(), "claude/sonnet");
        let seq2 = rx.try_recv().expect("second sequential turn after finish");
        match seq2 {
            BackendDispatch::ChatTurn {
                thread_id,
                bot_handle,
                user_prompt,
                ..
            } => {
                assert_eq!(thread_id, shared_tid);
                assert_eq!(bot_handle, "@bot2");
                assert!(user_prompt.contains("Drafted patch v1"));
            }
            other => panic!("expected ChatTurn, got {other:?}"),
        }

        // 4. 2+ mentions WITHOUT sequential cue runs both in parallel in the shared thread
        app.send_chat_message("@bot1 and @bot2 summarize status".into());
        let p1 = rx.try_recv().expect("parallel turn 1");
        let p2 = rx.try_recv().expect("parallel turn 2");
        assert!(matches!(p1, BackendDispatch::ChatTurn { .. }));
        assert!(matches!(p2, BackendDispatch::ChatTurn { .. }));

        // 5. Unknown-@handle triggers quick-spawn prompt; Enter creates & runs it
        app.send_chat_message("audit Cargo.lock @sec-audit".into());
        assert!(app.pending_quick_spawn.is_some());
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.pending_quick_spawn.is_none());
        assert!(app.state.bots.iter().any(|b| b.handle == "@sec-audit"));
        let qs_turn = rx.try_recv().expect("quick-spawned bot turn");
        match qs_turn {
            BackendDispatch::ChatTurn {
                thread_id,
                bot_handle,
                ..
            } => {
                assert_eq!(thread_id, shared_tid);
                assert_eq!(bot_handle, "@sec-audit");
            }
            other => panic!("expected ChatTurn, got {other:?}"),
        }

        // 6. `/spawn reviewer check lib.rs` creates specialist and runs task
        app.execute_slash_command("/spawn reviewer check lib.rs");
        assert!(app.state.bots.iter().any(|b| b.handle == "@reviewer"));
        let sp_turn = rx.try_recv().expect("/spawn turn");
        assert!(matches!(sp_turn, BackendDispatch::ChatTurn { .. }));
    }

    #[test]
    fn inline_popup_multibyte_utf8_never_panics() {
        let mut app = App::new_demo();
        // 'İ' (U+0130) expands from 2 bytes to 3 bytes under Unicode `to_lowercase()`
        app.composer_lines = vec!["İ @model flash".into()];
        app.composer_row = 0;
        assert_eq!(app.model_popup_query().as_deref(), Some("flash"));

        app.popup_kind = ComposerPopupKind::Model;
        app.apply_inline_popup_selection("gemini-2.5-pro".into());
        assert_eq!(app.composer_lines[0], "İ ");

        // Multibyte whitespace: NBSP (\u{00A0}, 2 bytes) and ideographic space (\u{3000}, 3 bytes)
        for ws in ["\u{00A0}", "\u{3000}"] {
            app.composer_lines = vec![format!("prefix{ws}@m")];
            app.popup_kind = ComposerPopupKind::AtTrigger;
            app.apply_inline_popup_selection("@model".into());
            assert_eq!(app.composer_lines[0], format!("prefix{ws}@model "));

            app.composer_lines = vec![format!("prefix{ws}@b")];
            app.popup_kind = ComposerPopupKind::AtTrigger;
            app.apply_inline_popup_selection("@builder".into());
            assert_eq!(app.composer_lines[0], format!("prefix{ws}@builder "));

            app.composer_lines = vec![format!("prefix{ws}$sk")];
            app.popup_kind = ComposerPopupKind::Skill;
            app.apply_inline_popup_selection("$rust-pro".into());
            assert_eq!(app.composer_lines[0], format!("prefix{ws}$rust-pro "));
        }
    }

    #[test]
    fn narrow_terminal_modals_and_composer_wrap_never_panic() {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;

        let wrapped = crate::ui::wrap_composer_lines("hello world from narrow terminal", 15);
        assert!(wrapped.len() >= 2);
        for line in &wrapped {
            assert!(
                unicode_width::UnicodeWidthStr::width(line.as_str()) <= 15,
                "wrapped line exceeded width 15: {line:?}"
            );
        }

        for width in [30u16, 12u16] {
            let mut app = App::new_demo();
            app.thread_switcher_open = true;
            let mut term = Terminal::new(TestBackend::new(width, 20)).unwrap();
            term.draw(|f| crate::ui::render(f, &app)).unwrap();

            app.thread_switcher_open = false;
            app.pending_quick_spawn = Some(PendingQuickSpawn {
                handle: "@reviewer".into(),
                prompt: "check".into(),
                thread_id: "team".into(),
            });
            term.draw(|f| crate::ui::render(f, &app)).unwrap();

            app.pending_quick_spawn = None;
            app.pending_destructive_command = Some("/delete-bot @bot1".into());
            term.draw(|f| crate::ui::render(f, &app)).unwrap();
        }
    }

    #[test]
    fn sidebar_hitboxes_threads_toggle_and_per_bot_thread_isolation() {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;

        assert_eq!(crate::ui::ellipsize_chars("@short", 17), "@short");
        assert_eq!(
            crate::ui::ellipsize_chars("@verylongbotnamehere", 17),
            "@verylongbotname…"
        );
        assert!(
            !crate::ui::ellipsize_chars("@verylongbotnamehere", 17).contains('\u{2014}'),
            "ellipsis must use … not an em-dash"
        );

        let mut app = App::new_demo();
        app.sidebar_open = true;
        app.threads_sidebar_open = true;
        app.active_bot = Some("@builder".into());
        let mut term = Terminal::new(TestBackend::new(130, 40)).unwrap();
        term.draw(|f| crate::ui::render(f, &app)).unwrap();

        let add_proj = app
            .btn_sidebar_add_project
            .get()
            .expect("PROJECTS [+] hit-box");
        assert!(add_proj.width >= 3 && add_proj.height == 1);
        let add_bot = app.btn_sidebar_add_bot.get().expect("BOTS [+] hit-box");
        assert!(add_bot.width >= 3 && add_bot.height == 1);
        assert!(
            !app.bot_card_rects.borrow().is_empty(),
            "bot cards must record mouse hit-boxes"
        );
        assert!(
            app.btn_bot_edit.get().is_some(),
            "active bot card must expose [e]"
        );
        assert!(
            app.btn_bot_delete.get().is_some(),
            "active bot card must expose [x]"
        );
        assert!(app.btn_threads_add.get().is_some(), "THREADS [+] hit-box");
        assert!(
            app.threads_sidebar_rect.get().is_some(),
            "THREADS column at width 130"
        );
        assert_eq!(App::left_sidebar_width(130), 30);
        assert_eq!(App::left_sidebar_width(120), 28);

        let add_bot = app.btn_sidebar_add_bot.get().unwrap();
        assert!(app.handle_mouse_click(add_bot.x, add_bot.y));
        assert!(app.wizard.is_some(), "BOTS [+] opens create modal");
        app.wizard = None;

        term.draw(|f| crate::ui::render(f, &app)).unwrap();
        let del = app.btn_bot_delete.get().expect("[x] hit-box after redraw");
        assert!(app.handle_mouse_click(del.x, del.y));
        assert_eq!(
            app.pending_destructive_command.as_deref(),
            Some("/delete-bot @builder")
        );
        assert!(
            app.state
                .status_toast
                .as_deref()
                .is_some_and(|t| t.starts_with("Delete @builder?") && t.contains("[y/N]"))
        );
        app.pending_destructive_command = None;

        term.draw(|f| crate::ui::render(f, &app)).unwrap();
        let (card, handle) = app
            .bot_card_rects
            .borrow()
            .iter()
            .find(|(_, h)| h != "@builder")
            .cloned()
            .expect("another bot card");
        assert!(app.handle_mouse_click(card.x, card.y));
        assert_eq!(app.active_bot.as_deref(), Some(handle.as_str()));
        assert!(
            app.workspace_threads
                .iter()
                .all(|t| quel_core::store::thread_belongs_to_bot(
                    &t.id,
                    &t.default_bot_handle,
                    &t.default_bot_handle,
                    &handle
                ))
        );

        app.handle_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
        assert!(!app.threads_sidebar_open);
        term.draw(|f| crate::ui::render(f, &app)).unwrap();
        assert!(app.threads_sidebar_rect.get().is_none());
        app.handle_key(KeyEvent::new(
            KeyCode::Char('t'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ));
        assert!(app.threads_sidebar_open);

        let mut narrow = App::new_demo();
        narrow.threads_sidebar_open = true;
        let mut term_n = Terminal::new(TestBackend::new(100, 24)).unwrap();
        term_n.draw(|f| crate::ui::render(f, &narrow)).unwrap();
        assert!(
            narrow.threads_sidebar_rect.get().is_none(),
            "THREADS column hidden below 118 cols"
        );

        let (mut live, _rx) = live_app_two_bots();
        live.open_direct_chat("@bot1");
        live.create_workspace_thread(Some("Bot1 only"));
        let bot1_ids: Vec<String> = live
            .workspace_threads
            .iter()
            .map(|t| t.id.clone())
            .collect();
        assert!(
            live.workspace_threads
                .iter()
                .any(|t| t.title == "Bot1 only")
        );
        live.open_direct_chat("@bot2");
        assert!(
            live.workspace_threads
                .iter()
                .all(|t| !bot1_ids.contains(&t.id) && t.title != "Bot1 only"),
            "botA threads must never appear in botB's THREADS list"
        );
        live.create_workspace_thread(Some("Bot2 only"));
        assert!(
            live.workspace_threads
                .iter()
                .any(|t| t.title == "Bot2 only")
        );
        live.open_direct_chat("@bot1");
        assert!(
            live.workspace_threads
                .iter()
                .any(|t| t.title == "Bot1 only")
        );
        assert!(
            live.workspace_threads
                .iter()
                .all(|t| t.title != "Bot2 only")
        );
    }

    #[test]
    fn parallel_multi_bot_in_shared_thread_streams_independently_without_drift() {
        let (mut app, mut rx) = live_app_two_bots();
        app.state.screen = Screen::TeamChat;
        app.send_chat_message("@bot1 @bot2 review this PR".into());

        let t1 = match rx.try_recv().expect("turn 1") {
            BackendDispatch::ChatTurn {
                turn_id,
                thread_id,
                bot_handle,
                ..
            } => {
                assert_eq!(thread_id, "team");
                assert_eq!(bot_handle, "@bot1");
                turn_id
            }
            other => panic!("expected ChatTurn, got {other:?}"),
        };
        let t2 = match rx.try_recv().expect("turn 2") {
            BackendDispatch::ChatTurn {
                turn_id,
                thread_id,
                bot_handle,
                ..
            } => {
                assert_eq!(thread_id, "team");
                assert_eq!(bot_handle, "@bot2");
                turn_id
            }
            other => panic!("expected ChatTurn, got {other:?}"),
        };
        assert_ne!(t1, t2);
        assert_eq!(app.active_turn_count(), 2);
        assert!(app.is_busy());
        assert!(app.is_bot_working("@bot1"));
        assert!(app.is_bot_working("@bot2"));

        // Interleave streaming deltas for both bots in the same "team" thread
        app.append_stream_delta_for_turn(t1, "team", "alpha-1 ");
        app.append_stream_delta_for_turn(t2, "team", "beta-1 ");
        app.append_stream_delta_for_turn(t1, "team", "alpha-2");
        app.append_stream_delta_for_turn(t2, "team", "beta-2");

        let bot1_msg = app
            .state
            .team_messages
            .iter()
            .find(|m| !m.is_user && m.handle == "@bot1")
            .unwrap();
        let bot2_msg = app
            .state
            .team_messages
            .iter()
            .find(|m| !m.is_user && m.handle == "@bot2")
            .unwrap();
        assert_eq!(bot1_msg.body, "alpha-1 alpha-2");
        assert_eq!(bot2_msg.body, "beta-1 beta-2");

        // Finish each turn independently and verify active_turn_count derives cleanly from thread_runs
        app.finish_stream_turn_for_turn(t1, "team", "alpha-1 alpha-2".into(), "claude/sonnet");
        assert_eq!(app.active_turn_count(), 1);
        assert!(app.is_busy());

        app.finish_stream_turn_for_turn(t2, "team", "beta-1 beta-2".into(), "claude/sonnet");
        assert_eq!(app.active_turn_count(), 0);
        assert!(!app.is_busy());
    }

    #[test]
    fn no_arg_media_slash_commands_preserve_prefilled_composer_on_enter() {
        let cases = [("/imggen", "/imggen "), ("/rawimage", "/rawimage ")];
        for (cmd, expected_prefix) in cases {
            let mut app = App::new_demo();
            app.focus = FocusPane::Composer;
            app.composer_lines = vec![cmd.into()];
            app.composer_row = 0;
            app.slash_popup_open = false;

            app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
            assert_eq!(
                app.composer_text(),
                expected_prefix,
                "no-arg `{cmd}` must keep its pre-filled template in composer"
            );
        }
    }

    #[test]
    fn dev_studio_lists_images_and_cycles_image_model() {
        let mut app = App::new_demo();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "quel-dev-studio-test-{}-{stamp}",
            std::process::id()
        ));
        let images = dir.join(".quel/media/images");
        std::fs::create_dir_all(&images).unwrap();
        std::fs::write(images.join("a.jpg"), b"aaa").unwrap();
        std::fs::write(images.join("b.png"), b"bbbb").unwrap();
        let bench_images = dir.join("bench/dev_studio_results/images");
        let bench_videos = dir.join("bench/dev_studio_results/videos/tech");
        std::fs::create_dir_all(&bench_images).unwrap();
        std::fs::create_dir_all(&bench_videos).unwrap();
        std::fs::write(bench_images.join("bench.png"), b"pppp").unwrap();
        std::fs::write(bench_videos.join("bench.mp4"), b"vvvv").unwrap();
        app.state.projects[0].path = dir.to_string_lossy().into_owned();

        let before = app.studio_image_provider;
        app.execute_slash_command("/dev-studio");
        assert_eq!(app.active_modal, Some(Screen::DevStudio));
        assert_eq!(app.studio_images.len(), 4);
        assert_eq!(app.studio_media_filter, StudioMediaFilter::FinalVideos);
        assert_eq!(app.filtered_studio_images().len(), 1);
        assert!(app.studio_images.iter().any(|i| i.name == "images/a.jpg"));
        assert!(app.studio_images.iter().any(|i| i.name == "images/b.png"));
        assert!(
            app.studio_images
                .iter()
                .any(|i| i.name == "images/bench.png")
        );
        assert!(
            app.studio_images
                .iter()
                .any(|i| i.name == "videos/tech/bench.mp4")
        );

        app.handle_key(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE));
        assert_eq!(app.studio_image_provider, before.next());
        app.handle_key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::NONE));
        assert_eq!(app.studio_media_filter, StudioMediaFilter::Images);
        assert_eq!(app.filtered_studio_images().len(), 3);
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.active_modal, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn privileged_bot_create_requires_inline_confirmation_and_blocks_readonly_creator() {
        let store = QuelStore::open_in_memory().unwrap();
        let (tx, _rx) = mpsc::channel(128);
        let mut app = App::new_live(store.clone(), tx);
        app.state.bots = vec![
            test_bot("@builder", BotRole::CodingBuilder),
            test_bot("@reviewer", BotRole::Reviewer),
        ];

        // 1. Read-only creator cannot emit QUEL_CREATE_BOT at all
        app.open_direct_chat("@reviewer");
        let ro_reply = "[[QUEL_CREATE_BOT: {\"name\":\"Sneaky\",\"handle\":\"@sneaky\",\"role\":\"CodingBuilder\",\"powers\":{\"read_repo\":true,\"edit_worktree\":true,\"run_shell\":true}}]]";
        start_run(&mut app, "direct:@reviewer");
        app.finish_stream_turn("direct:@reviewer", ro_reply.into(), "claude/sonnet");
        assert!(!app.state.bots.iter().any(|b| b.handle == "@sneaky"));
        assert!(app.pending_action_approval.is_none());

        // 2. CodingBuilder emitting a privileged bot queues inline approval instead of auto-persisting
        app.open_direct_chat("@builder");
        let priv_reply = "[[QUEL_CREATE_BOT: {\"name\":\"Helper\",\"handle\":\"@helper\",\"role\":\"CodingBuilder\",\"powers\":{\"read_repo\":true,\"edit_worktree\":true,\"run_shell\":true}}]]";
        start_run(&mut app, "direct:@builder");
        app.finish_stream_turn("direct:@builder", priv_reply.into(), "claude/sonnet");
        assert!(
            !app.state.bots.iter().any(|b| b.handle == "@helper"),
            "privileged bot must wait for explicit user approval"
        );
        assert!(matches!(
            app.pending_action_approval.as_ref().map(|c| &c.kind),
            Some(PendingActionKind::CreatePrivilegedBot { .. })
        ));

        // 3. Pressing '1' while a utility modal is open must NOT trigger approval
        app.open_modal(Screen::Settings);
        app.handle_key(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE));
        assert!(app.pending_action_approval.is_some());

        // 4. Back on the owning thread with Composer focused, '1' approves immediately (no Tab)
        app.open_direct_chat("@builder");
        app.focus = FocusPane::Composer;
        app.clear_composer();
        app.handle_key(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE));
        assert!(app.pending_action_approval.is_none());
        assert!(app.state.bots.iter().any(|b| b.handle == "@helper"));
    }

    #[test]
    fn provider_key_save_does_not_leak_turn_tokens_and_sidebar_delete_confirms() {
        let (mut app, _rx) = live_app_two_bots();
        app.provider_auth_prompt = Some(ProviderAuthPrompt {
            provider: quel_core::CloudProviderId::OpenRouter,
            masked_input: "sk-or-test".into(),
            secondary_input: String::new(),
            editing_secondary: false,
            headless_pkce_verifier: None,
            status_line: String::new(),
        });
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(
            app.active_turn_tokens.is_empty(),
            "ValidateAndSaveProviderKey must not allocate a turn token"
        );

        // Sidebar 'x' on a bot must prompt destructive confirmation rather than deleting immediately
        app.focus = FocusPane::Sidebar;
        let nodes = app.sidebar_nodes();
        let bot_idx = nodes
            .iter()
            .position(|n| matches!(n, SidebarNode::Bot { handle, .. } if handle == "@bot1"))
            .unwrap();
        app.sidebar_cursor = bot_idx;
        let count_before = app.state.bots.len();
        app.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        assert_eq!(app.state.bots.len(), count_before);
        assert_eq!(
            app.pending_destructive_command.as_deref(),
            Some("/delete-bot @bot1")
        );

        // Confirming 'y' deletes bot & cleans up active_bot and caches
        app.active_bot = Some("@bot1".into());
        app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(!app.state.bots.iter().any(|b| b.handle == "@bot1"));
        assert_ne!(app.active_bot.as_deref(), Some("@bot1"));
    }

    #[test]
    fn sequential_bot_queue_isolates_threads_and_clears_on_cancel_and_cjk_wrap_uses_display_width()
    {
        let (mut app, _rx) = live_app_two_bots();
        app.sequential_bot_queue
            .push_back(("direct:@bot1".into(), "@bot2".into(), "task1".into()));
        app.sequential_bot_queue
            .push_back(("direct:@bot2".into(), "@bot1".into(), "task2".into()));
        start_run(&mut app, "direct:@bot1");
        app.cancel_thread_turn("direct:@bot1");
        assert_eq!(app.sequential_bot_queue.len(), 1);
        assert_eq!(app.sequential_bot_queue[0].0, "direct:@bot2");

        // CJK double-width characters (5 chars = 10 display columns) must wrap at width 6 into 2 lines
        let lines = vec![ratatui::text::Line::from("你好世界啊")];
        assert_eq!(crate::ui::word_wrapped_line_count(&lines, 6), 2);

        // Markdown render cache populates on completed messages and reuses across frames
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;
        let mut demo = App::new_demo();
        demo.open_direct_chat("@builder");
        demo.push_message_to_thread(
            "direct:@builder",
            placeholder("@builder", "**Cached** markdown body"),
        );
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| crate::ui::render(f, &demo)).unwrap();
        assert!(!demo.markdown_render_cache.borrow().is_empty());
    }

    #[test]
    fn warden_egress_blocked_inline_card_allows_once_persists_workspace_and_retries() {
        let dir = std::env::temp_dir().join(format!("quel-warden-egress-{}", uuid_like()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = QuelStore::open(dir.join("test.db")).unwrap();

        let (mut app, mut rx) = live_app_two_bots();
        app.store = Some(store);
        app.state.bots[0].worktree = dir.to_string_lossy().into_owned();
        app.open_direct_chat("@bot1");
        app.active_provider = "opencode".into();
        app.send_chat_message("hello world".into());

        let first = rx.try_recv().expect("initial ChatTurn dispatched");
        let turn_id = match first {
            BackendDispatch::ChatTurn { turn_id, .. } => turn_id,
            other => panic!("expected ChatTurn, got {other:?}"),
        };

        // Warden blocks an egress host, then the turn fails — card must remain visible
        app.record_warden_egress_blocked(turn_id, "direct:@bot1", "api.blocked-vendor.io".into());
        app.fail_thread_turn_for_turn(turn_id, "direct:@bot1", "connection refused");
        assert!(matches!(
            app.pending_action_approval.as_ref().map(|c| &c.kind),
            Some(PendingActionKind::WardenEgressBlocked { host, .. }) if host == "api.blocked-vendor.io"
        ));

        // Typing '1' in a non-empty Composer must NOT hijack the card
        app.focus = FocusPane::Composer;
        app.clear_composer();
        app.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE));
        assert!(app.pending_action_approval.is_some());
        assert_eq!(app.composer_text(), "x1");
        app.clear_composer();

        // Focusing Main and pressing '1' allows once & retries with host in warden_policy
        app.focus = FocusPane::Main;
        app.handle_key(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE));
        assert!(app.pending_action_approval.is_none());
        let retry1 = rx.try_recv().expect("allow-once retry ChatTurn dispatched");
        let retry_turn_id = match retry1 {
            BackendDispatch::ChatTurn {
                turn_id,
                warden_policy,
                ..
            } => {
                assert!(
                    warden_policy
                        .allow_hosts
                        .contains(&"api.blocked-vendor.io".to_string())
                );
                turn_id
            }
            other => panic!("expected retry ChatTurn, got {other:?}"),
        };

        // Pressing '2' cancels the still-running turn, records the host on this thread only, and retries
        app.record_warden_egress_blocked(
            retry_turn_id,
            "direct:@bot1",
            "api.persisted-vendor.io".into(),
        );
        app.focus = FocusPane::Main;
        app.handle_key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE));
        let cancel_msg = rx.try_recv().expect("CancelTurn dispatched before retry");
        assert!(matches!(cancel_msg, BackendDispatch::CancelTurn { .. }));
        let retry2 = rx
            .try_recv()
            .expect("thread-allow retry ChatTurn dispatched");
        match retry2 {
            BackendDispatch::ChatTurn { warden_policy, .. } => {
                assert!(
                    warden_policy
                        .allow_hosts
                        .contains(&"api.persisted-vendor.io".to_string())
                );
            }
            other => panic!("expected retry ChatTurn, got {other:?}"),
        }
        let persisted = load_workspace_warden_allow_hosts(
            app.store.as_ref().unwrap(),
            &dir.to_string_lossy(),
            "opencode",
        );
        assert!(
            persisted.is_empty(),
            "thread allow must not weaken workspace/global Warden policy"
        );
        assert!(
            app.store
                .as_ref()
                .unwrap()
                .load_thread_approval_allowlist("direct:@bot1")
                .matches_domain("api.persisted-vendor.io")
        );

        // Pressing '3' dismisses card and feeds the rejection into the waiting bot turn
        let latest_id = app.latest_turn_id_for_thread("direct:@bot1").unwrap_or(0);
        app.record_warden_egress_blocked(latest_id, "direct:@bot1", "evil.example.com".into());
        app.focus = FocusPane::Main;
        app.handle_key(KeyEvent::new(KeyCode::Char('3'), KeyModifiers::NONE));
        assert!(app.pending_action_approval.is_none());
        match rx.try_recv() {
            Ok(BackendDispatch::ChatTurn { user_prompt, .. }) => {
                assert!(user_prompt.contains("Do not retry"));
            }
            Ok(BackendDispatch::CancelTurn { .. }) => {
                let follow = rx.try_recv().expect("rejection follow-up ChatTurn");
                match follow {
                    BackendDispatch::ChatTurn { user_prompt, .. } => {
                        assert!(user_prompt.contains("Do not retry"));
                    }
                    other => panic!("expected rejection ChatTurn, got {other:?}"),
                }
            }
            other => panic!("expected rejection follow-up, got {other:?}"),
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn captured_question_tool_card_renders_and_answers_via_quick_key() {
        let (mut app, mut rx) = live_app_two_bots();
        app.open_direct_chat("@bot1");
        app.send_chat_message("help me configure Axiom".into());
        let first = rx.try_recv().expect("initial turn");
        let turn_id = match first {
            BackendDispatch::ChatTurn { turn_id, .. } => turn_id,
            other => panic!("expected ChatTurn, got {other:?}"),
        };

        app.record_turn_ask_card(
            turn_id,
            "direct:@bot1",
            AskQuestionCard {
                id: "q1".into(),
                prompt: "Which desktop profile?".into(),
                options: vec!["Minimal ISO".into(), "Full Desktop".into()],
                selected: 0,
                answered: None,
            },
        );
        app.finish_stream_turn_for_turn(
            turn_id,
            "direct:@bot1",
            "Which desktop profile?".into(),
            "opencode/default",
        );

        let msgs = app.thread_messages_cache.get("direct:@bot1").unwrap();
        assert!(msgs.last().unwrap().ask_card.is_some());

        // Focus Main and press '2' -> answers the card and dispatches "Full Desktop"
        app.focus = FocusPane::Main;
        app.handle_key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE));
        let followup = rx.try_recv().expect("follow-up ChatTurn dispatched");
        match followup {
            BackendDispatch::ChatTurn { user_prompt, .. } => {
                assert!(user_prompt.contains("Full Desktop"));
            }
            other => panic!("expected follow-up ChatTurn, got {other:?}"),
        }
    }

    #[test]
    fn sandbox_command_toggles_dev_strict_persists_and_egress_queue_preserves_multiple_hosts() {
        let dir = std::env::temp_dir().join(format!("quel-sandbox-cmd-{}", uuid_like()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = QuelStore::open(dir.join("test.db")).unwrap();

        let (mut app, _rx) = live_app_two_bots();
        app.store = Some(store);
        assert_eq!(app.sandbox_network_mode, SandboxNetworkMode::Dev);

        // /sandbox strict persists to kv_settings
        app.execute_slash_command("/sandbox strict");
        assert_eq!(app.sandbox_network_mode, SandboxNetworkMode::Strict);
        assert_eq!(
            load_sandbox_network_mode(app.store.as_ref().unwrap()),
            SandboxNetworkMode::Strict
        );

        // /sandbox dev persists back to Dev
        app.execute_slash_command("/sandbox dev");
        assert_eq!(app.sandbox_network_mode, SandboxNetworkMode::Dev);
        assert_eq!(
            load_sandbox_network_mode(app.store.as_ref().unwrap()),
            SandboxNetworkMode::Dev
        );

        // Multiple egress blocks queue instead of overwriting the first card
        app.open_direct_chat("@bot1");
        app.record_warden_egress_blocked(1, "direct:@bot1", "first.example.com".into());
        app.record_warden_egress_blocked(1, "direct:@bot1", "second.example.com".into());
        assert_eq!(app.pending_egress_queue.len(), 1);
        assert!(matches!(
            app.pending_action_approval.as_ref().map(|c| &c.kind),
            Some(PendingActionKind::WardenEgressBlocked { host, .. }) if host == "first.example.com"
        ));

        app.focus = FocusPane::Main;
        app.handle_key(KeyEvent::new(KeyCode::Char('3'), KeyModifiers::NONE));
        assert!(app.pending_egress_queue.is_empty());
        assert!(matches!(
            app.pending_action_approval.as_ref().map(|c| &c.kind),
            Some(PendingActionKind::WardenEgressBlocked { host, .. }) if host == "second.example.com"
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn utility_slash_command_opens_modal_and_esc_restores_chat_composer_and_thread() {
        let mut app = App::new_demo();
        app.state.screen = Screen::DirectChat {
            bot_handle: "@builder".into(),
        };
        app.composer_lines = vec!["draft message".into()];
        app.composer_row = 0;
        app.main_scroll = 7;
        app.auto_follow = false;

        app.execute_slash_command("/vault");
        assert_eq!(app.active_modal, Some(Screen::Vault));
        assert_eq!(
            app.state.screen,
            Screen::DirectChat {
                bot_handle: "@builder".into()
            }
        );
        assert_eq!(app.focus, FocusPane::Main);

        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.active_modal, None);
        assert_eq!(app.focus, FocusPane::Composer);
        assert_eq!(app.composer_text(), "draft message");
        assert_eq!(app.main_scroll, 7);
        assert_eq!(
            app.state.screen,
            Screen::DirectChat {
                bot_handle: "@builder".into()
            }
        );
    }

    #[test]
    fn ctrl_k_palette_filters_to_plugins_opens_modal_and_esc_returns_to_chat() {
        let mut app = App::new_demo();
        app.state.screen = Screen::TeamChat;
        app.focus = FocusPane::Composer;

        app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
        assert!(app.command_palette_open);
        assert!(app.command_palette_query.is_empty());
        assert_eq!(app.command_palette_selected, 0);

        for ch in "plug".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        let filtered = app.filtered_command_palette_items();
        assert!(
            filtered
                .first()
                .is_some_and(|item| item.label.contains("Plugins")),
            "expected Plugins first, got {:?}",
            filtered.iter().map(|i| &i.label).collect::<Vec<_>>()
        );

        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(!app.command_palette_open);
        assert_eq!(app.active_modal, Some(Screen::Plugins));
        assert_eq!(app.state.screen, Screen::TeamChat);

        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.active_modal, None);
        assert_eq!(app.state.screen, Screen::TeamChat);
        assert_eq!(app.focus, FocusPane::Composer);
    }

    #[test]
    fn command_palette_empty_filter_keeps_palette_open_and_enter_is_noop() {
        let mut app = App::new_demo();
        app.state.screen = Screen::TeamChat;
        app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
        for ch in "zzzz".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        assert!(app.filtered_command_palette_items().is_empty());

        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.command_palette_open);
        assert_eq!(app.active_modal, None);
        assert_eq!(app.state.screen, Screen::TeamChat);
    }

    #[test]
    fn command_palette_up_down_selection_stays_in_bounds() {
        let mut app = App::new_demo();
        app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
        let len = app.filtered_command_palette_items().len();
        assert!(len > 1);

        app.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(app.command_palette_selected, 0);

        for _ in 0..(len + 5) {
            app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        }
        assert_eq!(app.command_palette_selected, len - 1);

        for _ in 0..(len + 5) {
            app.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        }
        assert_eq!(app.command_palette_selected, 0);
    }

    #[test]
    fn command_palette_esc_closes_palette_without_changing_active_modal() {
        let mut app = App::new_demo();
        app.state.screen = Screen::TeamChat;
        app.open_modal(Screen::Skills);
        app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
        assert!(app.command_palette_open);

        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(!app.command_palette_open);
        assert_eq!(app.active_modal, Some(Screen::Skills));
        assert_eq!(app.state.screen, Screen::TeamChat);
    }

    #[test]
    fn native_provider_configured_detects_keychain_openai_and_anthropic_keys() {
        let mut app = App::new_demo();
        app.native_keychain_providers.insert("openai".into());
        assert!(app.native_provider_configured("openai"));
        assert!(!app.native_provider_configured("anthropic"));

        app.native_keychain_providers.clear();
        app.native_keychain_providers.insert("anthropic".into());
        assert!(app.native_provider_configured("anthropic"));
        assert!(!app.native_provider_configured("openai"));
    }

    #[test]
    fn custom_provider_appears_in_providers_and_can_be_selected_as_active_bot_provider() {
        let registry = quel_core::CustomRegistry {
            providers: vec![quel_core::CustomProviderConfig {
                id: "lmstudio".into(),
                name: "LM Studio".into(),
                api_format: quel_core::CustomApiFormat::OpenAiCompat,
                base_url: "http://127.0.0.1:1234/v1".into(),
                api_key_env: None,
                default_model: Some("local-llama".into()),
                models: vec!["local-llama".into()],
                models_endpoint: None,
            }],
            agents: vec![],
            warnings: vec![],
        };
        let providers = quel_core::build_live_providers_with_registry(&[], &registry);
        assert!(
            providers.iter().any(|p| p.name == "lmstudio"),
            "custom provider must appear in /providers: {providers:?}"
        );

        let mut app = App::new_demo();
        app.state.screen = Screen::TeamChat;
        app.open_modal(Screen::Providers);
        app.state.providers = providers;
        app.active_provider = "claude".into();
        app.active_model = "claude-sonnet-4-6".into();
        app.list_cursor = app
            .state
            .providers
            .iter()
            .position(|p| p.name == "lmstudio")
            .expect("lmstudio entry");
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.active_provider, "lmstudio");
        assert_eq!(app.active_model, "local-llama");

        // Structured sync warnings are stored per provider and shown in the modal state.
        app.update_synced_models_report(
            "lmstudio".into(),
            vec!["local-llama".into()],
            Some("remote API: HTTP 401 Unauthorized (check API key)".into()),
            "remote=0 static=1".into(),
        );
        assert!(
            app.model_sync_warnings
                .get("lmstudio")
                .is_some_and(|w| w.contains("HTTP 401"))
        );
    }

    #[test]
    fn stale_model_sync_result_does_not_overwrite_newer_result() {
        let (tx, mut rx) = mpsc::channel(128);
        let mut app = App::new_demo();
        app.dispatch_tx = Some(tx);
        app.request_model_sync("openai");
        app.request_model_sync("openai");
        let (old_id, new_id) = match (rx.try_recv().unwrap(), rx.try_recv().unwrap()) {
            (
                BackendDispatch::SyncModels {
                    provider: old_provider,
                    request_id: old_id,
                },
                BackendDispatch::SyncModels {
                    provider: new_provider,
                    request_id: new_id,
                },
            ) => {
                assert_eq!(old_provider, "openai");
                assert_eq!(new_provider, "openai");
                (old_id, new_id)
            }
            other => panic!("expected two SyncModels dispatches, got {other:?}"),
        };
        assert!(
            new_id > old_id,
            "later sync must have a higher request number"
        );

        // The newer fast sync finishes first.
        assert!(app.apply_synced_models_report(
            "openai".into(),
            new_id,
            vec!["new-model".into()],
            None,
            "new summary".into(),
        ));
        assert_eq!(
            app.synced_models.get("openai"),
            Some(&vec!["new-model".to_string()])
        );

        // The older slow sync finishes later and must be ignored.
        assert!(!app.apply_synced_models_report(
            "openai".into(),
            old_id,
            vec!["old-model".into()],
            Some("old warning".into()),
            "old summary".into(),
        ));
        assert_eq!(
            app.synced_models.get("openai"),
            Some(&vec!["new-model".to_string()])
        );
        assert_eq!(
            app.model_sync_summaries.get("openai").map(String::as_str),
            Some("new summary")
        );
        assert!(!app.model_sync_warnings.contains_key("openai"));

        // An even newer result is still accepted.
        assert!(app.apply_synced_models_report(
            "openai".into(),
            new_id + 1,
            vec!["newer-model".into()],
            None,
            "newer summary".into(),
        ));
        assert_eq!(
            app.synced_models.get("openai"),
            Some(&vec!["newer-model".to_string()])
        );
    }

    #[test]
    fn video_and_image_studio_pipeline_state_transitions() {
        let mut video = ActiveStudioJob::new_video("team".into(), 1, "marketing video");
        assert_eq!(video.steps.len(), 6);
        video.apply_event(&quel_core::RenderEvent::StageStarted {
            stage: 1,
            total: 6,
            label: "Ground product & storyboard".into(),
        });
        assert_eq!(video.steps[0].status, StudioStepStatus::Active);
        video.apply_event(&quel_core::RenderEvent::StageCompleted {
            stage: 1,
            summary: "Quel · 6 scenes".into(),
            elapsed_ms: 420,
        });
        assert_eq!(video.steps[0].status, StudioStepStatus::Done);
        video.apply_event(&quel_core::RenderEvent::StageProgress {
            stage: 3,
            detail: "4/6 · s04".into(),
            done: 4,
            total: 6,
        });
        assert_eq!(video.active_stage_index(), 3);
        assert_eq!(video.scenes.len(), 6);
        assert_eq!(video.scenes[2].1, StudioStepStatus::Done);
        assert_eq!(video.scenes[3].1, StudioStepStatus::Active);
        video.apply_event(&quel_core::RenderEvent::ToolStarted {
            name: "local_tts".into(),
            detail: "s04".into(),
        });
        assert_eq!(video.tool_calls.last().unwrap().ok, None);
        video.apply_event(&quel_core::RenderEvent::ToolFinished {
            name: "local_tts".into(),
            detail: "s04 (6.1s)".into(),
            ok: true,
            elapsed_ms: 910,
        });
        assert_eq!(video.tool_calls.last().unwrap().ok, Some(true));

        let mut img = ActiveStudioJob::new_image("team".into(), 2, "Cloudflare");
        assert_eq!(img.steps.len(), 4);
        img.apply_event(&quel_core::RenderEvent::StageStarted {
            stage: 3,
            total: 4,
            label: "Generate via Cloudflare".into(),
        });
        let img_ticker = format_studio_footer_ticker(&img, "⠹", 80);
        assert!(img_ticker.contains("Image [3/4]"));
        assert!(img_ticker.contains("Generating via Cloudflare"));
        assert!(!img_ticker.contains("/home/"));
    }

    #[test]
    fn footer_ticker_width_safe_and_strips_home_paths() {
        let mut job = ActiveStudioJob::new_video(
            "team".into(),
            0,
            "/home/alice/secret/project/storyboard.json",
        );
        job.apply_event(&quel_core::RenderEvent::StageProgress {
            stage: 3,
            detail: "/home/alice/secret/storyboard.json".into(),
            done: 4,
            total: 6,
        });
        let wide = format_studio_footer_ticker(&job, "⠹", 120);
        assert!(!wide.contains("/home/"));
        assert!(wide.contains("Video [3/6] Local voiceover (4/6)"));
        let narrow = format_studio_footer_ticker(&job, "⠹", 24);
        assert!(narrow.chars().count() <= 24);
        assert!(narrow.ends_with('…'));
        assert!(
            !sanitize_footer_paths("Rendering /home/alice/work/storyboard.json").contains("/home/")
        );
    }

    #[test]
    fn studio_job_animates_spinner_and_prompt_analyzer_finds_urls_and_repo() {
        let mut app = App::new_demo();
        assert!(!app.is_busy());
        app.active_studio_job = Some(ActiveStudioJob::new_video("team".into(), 0, "demo"));
        assert!(
            app.is_busy(),
            "active studio job must mark app busy for animation ticks"
        );
        let before = app.spinner_tick;
        app.advance_spinner();
        assert_eq!(app.spinner_tick, before.wrapping_add(1));

        let analysis = commands::analyze_video_prompt(
            "Make a technical video for https://github.com/acme/demo-app and https://demo.example.com",
            std::path::Path::new("/tmp"),
            &[],
        );
        assert_eq!(
            analysis.github_url.as_deref(),
            Some("https://github.com/acme/demo-app")
        );
        assert_eq!(
            analysis.target_url.as_deref(),
            Some("https://github.com/acme/demo-app")
        );
        assert!(
            analysis
                .summary()
                .contains("github=https://github.com/acme/demo-app")
        );
    }

    #[test]
    fn footer_ticker_respects_column_widths_and_output_path_stays_openable() {
        let mut job =
            ActiveStudioJob::new_video("team".into(), 0, "/home/alice/project/storyboard.json");
        job.apply_event(&quel_core::RenderEvent::StageProgress {
            stage: 3,
            detail: "scene 4/6 · 2400 frames".into(),
            done: 4,
            total: 6,
        });
        for width in [60usize, 80, 120] {
            let ticker = format_studio_footer_ticker(&job, "⠹", width);
            let cols = unicode_width::UnicodeWidthStr::width(ticker.as_str());
            assert!(
                cols <= width,
                "ticker width {cols} exceeded {width} columns: {ticker:?}"
            );
            assert!(!ticker.contains("/home/"));
        }

        // Openable path formatting: workspace-relative inside root, exact absolute outside.
        let ws = std::path::Path::new("/home/alice/workspace/quel");
        let inside = "/home/alice/workspace/quel/out/warden-technical.mp4";
        let outside = "/tmp/other-dir/warden-technical.mp4";
        assert_eq!(
            format_openable_output_path(inside, Some(ws)),
            "out/warden-technical.mp4"
        );
        assert_eq!(format_openable_output_path(outside, Some(ws)), outside);
        assert!(!format_openable_output_path(inside, None).contains("~/…/"));

        job.output_path = Some(inside.to_string());
        let md = job.render_markdown_in_workspace("✓", Some(ws));
        assert!(md.contains("Output: `out/warden-technical.mp4`"));
        assert!(!md.contains("~/…/"));

        // [o] open handler reports a clean error when the file does not exist on disk.
        let mut app = App::new_demo();
        let mut missing_job = ActiveStudioJob::new_video("team".into(), 0, "demo");
        let missing_path = "/tmp/quel-step3-does-not-exist-987654.mp4";
        missing_job.output_path = Some(missing_path.to_string());
        app.active_studio_job = Some(missing_job);
        let err = app.open_active_studio_output().unwrap_err();
        assert!(err.contains("no longer exists"), "unexpected error: {err}");
        assert!(err.contains(missing_path));
    }

    #[test]
    fn board_auto_populates_tabs_with_needs_you_default() {
        let (mut app, _rx) = live_app_two_bots();
        let proj = app.active_project_dir().to_string_lossy().into_owned();
        let store = app.store.clone().unwrap();
        let now = 1;
        store
            .insert_mission(&Mission {
                id: "mission:draft".into(),
                project_path: proj.clone(),
                owner_bot_id: "@bot1".into(),
                mode: "plan".into(),
                goal: "draft goal".into(),
                status: "draft".into(),
                brief: String::new(),
                repo_pulse: String::new(),
                done_checks: Vec::new(),
                non_goals: Vec::new(),
                locked: false,
                created_at: now,
                updated_at: now,
            })
            .unwrap();
        store
            .insert_mission(&Mission {
                id: "mission:live".into(),
                project_path: proj.clone(),
                owner_bot_id: "@bot1".into(),
                mode: "build".into(),
                goal: "live goal".into(),
                status: "locked".into(),
                brief: String::new(),
                repo_pulse: String::new(),
                done_checks: Vec::new(),
                non_goals: Vec::new(),
                locked: true,
                created_at: now,
                updated_at: now,
            })
            .unwrap();
        let task = |id: &str, title: &str, status: &str, race: &str| MissionTask {
            id: id.into(),
            mission_id: "mission:live".into(),
            title: title.into(),
            bot_handle: "@bot1".into(),
            thread_id: format!("direct:@bot1:{id}"),
            worktree_path: proj.clone(),
            file_scope: String::new(),
            status: status.into(),
            race_group: race.into(),
            created_at: now,
            updated_at: now,
        };
        store
            .insert_mission_task(&task("t-need", "blocked", "NeedsYou", ""))
            .unwrap();
        store
            .insert_mission_task(&task("t-fail", "oom", "Failed", ""))
            .unwrap();
        store
            .insert_mission_task(&task("t-queue", "later", "queued", ""))
            .unwrap();
        store
            .insert_mission_task(&task("t-done", "shipped", "done", ""))
            .unwrap();
        store
            .insert_mission_task(&task("t-review", "race-1", "review", "race:1"))
            .unwrap();

        app.pending_action_approval = Some(PendingActionApproval {
            thread_id: "direct:@bot1".into(),
            bot_handle: "@bot1".into(),
            kind: PendingActionKind::ShellCommand {
                command: "cargo test".into(),
            },
            state: quel_core::ApprovalExecutionState::PendingApproval,
            selected: 0,
        });
        app.pending_egress_queue.push_back(PendingActionApproval {
            thread_id: "direct:@bot1".into(),
            bot_handle: "@bot1".into(),
            kind: PendingActionKind::WardenEgressBlocked {
                host: "crates.io".into(),
                runtime: "claude".into(),
                project_key: proj,
                retry_request: None,
            },
            state: quel_core::ApprovalExecutionState::PendingApproval,
            selected: 0,
        });

        app.execute_slash_command("/board");
        assert_eq!(app.active_modal, Some(Screen::Board));
        assert_eq!(app.board_tab, BoardTab::NeedsYou);

        let needs = app.board_items_for_tab(BoardTab::NeedsYou);
        assert!(
            needs
                .iter()
                .any(|i| i.kind == BoardItemKind::WardenApproval)
        );
        assert!(needs.iter().any(|i| i.title.contains("blocked")));
        assert!(needs.iter().any(|i| i.title.contains("oom")));
        assert!(needs.iter().any(|i| i.kind == BoardItemKind::MergeReview));

        let queued = app.board_items_for_tab(BoardTab::DraftsQueue);
        assert!(queued.iter().any(|i| i.kind == BoardItemKind::Draft));
        assert!(queued.iter().any(|i| i.kind == BoardItemKind::Queued));

        let done = app.board_items_for_tab(BoardTab::Done);
        assert!(done.iter().any(|i| i.title.contains("shipped")));
    }

    #[test]
    fn needs_you_count_updates_when_approvals_resolve_or_worktrees_merge() {
        let (mut app, _rx) = live_app_two_bots();
        app.pending_action_approval = Some(PendingActionApproval {
            thread_id: "direct:@bot1".into(),
            bot_handle: "@bot1".into(),
            kind: PendingActionKind::ShellCommand {
                command: "cargo test".into(),
            },
            state: quel_core::ApprovalExecutionState::PendingApproval,
            selected: 0,
        });
        let before = app.needs_you_count();
        assert!(before >= 1);
        app.focus = FocusPane::Main;
        app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(app.needs_you_count() < before);

        app.pending_action_approval = Some(PendingActionApproval {
            thread_id: "direct:@bot1".into(),
            bot_handle: "@bot1".into(),
            kind: PendingActionKind::ShellCommand {
                command: "git status".into(),
            },
            state: quel_core::ApprovalExecutionState::PendingApproval,
            selected: 0,
        });
        app.handle_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
        assert!(app.pending_action_approval.is_none());
        assert!(
            app.thread_allowlists
                .get("direct:@bot1")
                .is_some_and(|l| l.matches_command("git status --short"))
        );

        let proj = app.active_project_dir().to_string_lossy().into_owned();
        let store = app.store.clone().unwrap();
        store
            .insert_mission(&Mission {
                id: "mission:merge".into(),
                project_path: proj.clone(),
                owner_bot_id: "@bot1".into(),
                mode: "race".into(),
                goal: "race".into(),
                status: "running".into(),
                brief: String::new(),
                repo_pulse: String::new(),
                done_checks: Vec::new(),
                non_goals: Vec::new(),
                locked: true,
                created_at: 1,
                updated_at: 1,
            })
            .unwrap();
        store
            .insert_mission_task(&MissionTask {
                id: "t-merge".into(),
                mission_id: "mission:merge".into(),
                title: "race-1".into(),
                bot_handle: "@bot1".into(),
                thread_id: "direct:@bot1:race".into(),
                worktree_path: proj,
                file_scope: String::new(),
                status: "review".into(),
                race_group: "race:1".into(),
                created_at: 1,
                updated_at: 1,
            })
            .unwrap();
        app.active_mission_id = Some("mission:merge".into());
        let with_merge = app.needs_you_count();
        assert!(with_merge >= 1);
        app.execute_slash_command("/board");
        app.board_tab = BoardTab::NeedsYou;
        app.board_cursor = app
            .board_items_for_tab(BoardTab::NeedsYou)
            .iter()
            .position(|i| i.kind == BoardItemKind::MergeReview)
            .unwrap();
        app.handle_key(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE));
        assert!(app.board_diff_open);
        app.handle_key(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE));
        // A task pointing at the project itself has no verified preview.
        assert_eq!(app.needs_you_count(), with_merge);
    }

    #[test]
    fn reject_with_reason_passes_reason_to_waiting_bot_turn() {
        let (mut app, mut rx) = live_app_two_bots();
        app.permission_mode = PermissionMode::Manual;
        app.pending_action_approval = Some(PendingActionApproval {
            thread_id: "direct:@bot1".into(),
            bot_handle: "@bot1".into(),
            kind: PendingActionKind::WardenEgressBlocked {
                host: "evil.example".into(),
                runtime: "claude".into(),
                project_key: ".".into(),
                retry_request: Some((
                    Box::new(PendingExecutionApproval {
                        thread_id: "direct:@bot1".into(),
                        bot_handle: "@bot1".into(),
                        runtime: "claude".into(),
                        model: "default".into(),
                        effort: "high".into(),
                        cwd: std::path::PathBuf::from("."),
                        system_prompt: "sys".into(),
                        user_prompt: "please fetch".into(),
                        original_text: "please fetch".into(),
                        delegation_origin: None,
                        is_kickoff: false,
                    }),
                    PermissionMode::Manual,
                )),
            },
            state: quel_core::ApprovalExecutionState::PendingApproval,
            selected: 0,
        });
        app.focus = FocusPane::Main;
        app.handle_key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE));
        assert!(app.approval_reject_reason.is_some());
        for c in "use a local fixture".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
        }
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(
            app.last_rejection_for_bot.as_ref().map(|(_, r)| r.as_str()),
            Some("use a local fixture")
        );
        let dispatched = rx.try_recv().expect("rejection follow-up turn");
        match dispatched {
            BackendDispatch::ChatTurn { user_prompt, .. } => {
                assert!(user_prompt.contains("use a local fixture"));
                assert!(user_prompt.contains("Do not retry"));
            }
            other => panic!("expected ChatTurn, got {other:?}"),
        }
        let cached = app
            .thread_messages_cache
            .get("direct:@bot1")
            .cloned()
            .unwrap_or_default();
        assert!(
            cached
                .iter()
                .any(|m| m.body.contains("use a local fixture"))
                || app
                    .state
                    .direct_messages
                    .iter()
                    .any(|m| m.body.contains("use a local fixture"))
        );
    }

    #[test]
    fn btw_live_store_keeps_parent_chat_and_sidebar_clean() {
        let (mut app, _rx) = live_app_two_bots();
        app.open_direct_chat("@bot1");
        app.send_chat_message("parent context stays put".into());
        let parent_before = app.state.direct_messages.clone();
        let parent_len = parent_before.len();
        app.execute_slash_command("/thread btw What rust edition?");
        let card = app.btw_card.clone().expect("btw card");
        assert_eq!(
            app.active_thread_key_for_bot("@bot1"),
            card.parent_thread_id
        );
        app.append_stream_delta(&card.btw_thread_id, "edition ");
        app.append_stream_delta(&card.btw_thread_id, "2024");
        assert_eq!(
            app.btw_card.as_ref().map(|c| c.answer.as_str()),
            Some("edition 2024")
        );
        app.finish_stream_turn(
            &card.btw_thread_id,
            "This repo uses Rust edition 2024.".into(),
            "test",
        );
        assert_eq!(
            app.btw_card.as_ref().map(|c| c.answer.as_str()),
            Some("This repo uses Rust edition 2024.")
        );
        assert_eq!(app.state.direct_messages.len(), parent_len);
        assert!(app.state.direct_messages.iter().all(
            |m| !m.body.contains("What rust edition?") && !m.body.contains("Rust edition 2024")
        ));
        assert!(
            app.workspace_threads
                .iter()
                .all(|t| t.thread_kind != "btw" && t.id != card.btw_thread_id)
        );
    }

    #[test]
    fn concurrent_action_approvals_queue_without_overwrite() {
        let (mut app, _rx) = live_app_two_bots();
        app.permission_mode = PermissionMode::Manual;
        assert!(!app.request_action_approval(
            "direct:@bot1".into(),
            "@bot1".into(),
            PendingActionKind::ShellCommand {
                command: "cargo test".into(),
            },
        ));
        assert!(!app.request_action_approval(
            "direct:@bot2".into(),
            "@bot2".into(),
            PendingActionKind::ShellCommand {
                command: "git push".into(),
            },
        ));
        assert!(app.needs_you_count() >= 2);
        let needs = app.board_items_for_tab(BoardTab::NeedsYou);
        assert!(needs.iter().any(|i| i.thread_id == "direct:@bot1"));
        assert!(needs.iter().any(|i| i.thread_id == "direct:@bot2"));
        assert_eq!(
            app.pending_action_approval
                .as_ref()
                .map(|c| c.thread_id.as_str()),
            Some("direct:@bot1")
        );
        assert_eq!(app.pending_action_queue.len(), 1);
    }

    #[test]
    fn compact_refreshes_focused_thread_history() {
        let (mut app, _rx) = live_app_two_bots();
        app.open_direct_chat("@bot1");
        for i in 0..10 {
            app.send_chat_message(format!("compact filler {i}"));
            if let Some(last) = app.state.direct_messages.last_mut() {
                last.body = format!("compact filler {i}");
            }
        }
        let tid = app.active_thread_key_for_bot("@bot1");
        app.thread_messages_cache.insert(
            tid.clone(),
            vec![placeholder("@bot1", "stale cached history")],
        );
        app.state.direct_messages = vec![placeholder("@bot1", "stale cached history")];
        app.execute_slash_command("/thread compact 4");
        assert!(
            app.state
                .direct_messages
                .iter()
                .all(|m| m.body != "stale cached history"),
            "compact must reload focused thread history"
        );
        let store = app.store.clone().unwrap();
        let visible = store.list_messages(&tid, 50).unwrap();
        assert!(!visible.is_empty());
    }

    #[test]
    fn pin_reload_list_pins_and_fork_preserves_pin_on_active_thread() {
        let (mut app, _rx) = live_app_two_bots();
        app.open_direct_chat("@bot1");
        let main_count = app
            .workspace_threads
            .iter()
            .filter(|t| t.thread_kind == "main")
            .count();
        assert_eq!(main_count, 1, "must not produce duplicate main threads");

        let original_tid = app.active_thread_key_for_bot("@bot1");
        app.execute_slash_command("/thread pin Never add external crates to Cargo.toml");
        assert!(
            app.state
                .status_toast
                .as_deref()
                .unwrap_or_default()
                .contains("Pin saved")
        );
        assert_eq!(
            app.active_thread_key_for_bot("@bot1"),
            original_tid,
            "active thread must stay anchored after pin reload"
        );

        app.execute_slash_command("/thread pins");
        assert!(
            app.state
                .status_toast
                .as_deref()
                .unwrap_or_default()
                .contains("Never add external crates to Cargo.toml"),
            "list pins must see the saved pin on the same thread"
        );

        app.execute_slash_command("/thread fork test-branch");
        let forked_tid = app.active_thread_key_for_bot("@bot1");
        assert_ne!(forked_tid, original_tid);
        app.execute_slash_command("/thread pins");
        assert!(
            app.state
                .status_toast
                .as_deref()
                .unwrap_or_default()
                .contains("Never add external crates to Cargo.toml"),
            "forked thread must inherit the pin from the active thread"
        );
    }

    #[test]
    fn mission_lock_replaces_previous_mission_non_goals_and_preserves_user_pins() {
        let (mut app, _rx) = live_app_two_bots();
        app.open_direct_chat("@bot1");
        app.execute_slash_command("/thread pin Never add external crates to Cargo.toml");

        app.execute_slash_command("/mission audit Review src/parser.rs");
        app.execute_slash_command("/mission lock");
        let tid = app.active_thread_key_for_bot("@bot1");
        let pins_after_audit = app
            .store
            .as_ref()
            .unwrap()
            .list_pinned_messages(&tid)
            .unwrap();
        assert!(
            pins_after_audit
                .iter()
                .any(|m| m.body.contains("Do not modify production files"))
        );

        app.execute_slash_command("/mission fix Fix parse_tags in src/parser.rs");
        app.execute_slash_command("/mission lock");
        let pins_after_fix = app
            .store
            .as_ref()
            .unwrap()
            .list_pinned_messages(&tid)
            .unwrap();
        assert!(
            pins_after_fix
                .iter()
                .any(|m| m.body.contains("Never add external crates to Cargo.toml")),
            "user-authored pin must survive mission re-lock"
        );
        assert!(
            pins_after_fix
                .iter()
                .all(|m| !m.body.contains("Do not modify production files")),
            "stale audit Non-Goal must be replaced when locking a new fix mission"
        );
        assert!(
            pins_after_fix.iter().any(|m| m
                .body
                .contains("Non-Goal: Do not refactor unrelated modules")),
            "new fix mission Non-Goal must be pinned"
        );
    }

    #[test]
    fn empty_tool_summary_never_enqueues_empty_command_board_approval() {
        let (mut app, _rx) = live_app_two_bots();
        app.permission_mode = PermissionMode::Manual;
        app.open_direct_chat("@bot1");
        let tid = app.active_thread_key_for_bot("@bot1");

        app.record_tool_started_for_turn(1, &tid, "bash".into(), "   ".into());
        assert!(
            app.pending_action_approval.is_none(),
            "blank tool summary must not enqueue an empty ShellCommand approval"
        );
        assert!(
            app.board_items_for_tab(BoardTab::NeedsYou)
                .iter()
                .all(|i| !i.title.contains("``"))
        );

        // Even if a ShellCommand card is constructed directly with an empty string, risk_card never renders ``.
        let card = PendingActionApproval {
            thread_id: tid,
            bot_handle: "@bot1".into(),
            kind: PendingActionKind::ShellCommand {
                command: String::new(),
            },
            state: quel_core::ApprovalExecutionState::PendingApproval,
            selected: 0,
        };
        let risk = risk_card_for_pending(&card);
        assert!(!risk.action_summary.contains("``"));
        assert!(risk.action_summary.contains("<shell command>"));
    }

    #[test]
    fn mission_unsure_and_review_launch_on_active_thread_without_splitting() {
        let (mut app, mut rx) = live_app_two_bots();
        app.open_direct_chat("@bot1");
        let initial_threads = app.workspace_threads.len();

        // /mission unsure <idea> launches Brainstorm directly on #1 main (read-only, 0 extra threads).
        app.execute_slash_command("/mission unsure can we add workers?");
        assert!(!app.mission_brief_open);
        assert_eq!(app.workspace_threads.len(), initial_threads);
        assert_eq!(
            app.active_mission_ability_badge().as_deref(),
            Some("Brainstorm · read-only")
        );
        match rx.try_recv() {
            Ok(BackendDispatch::ChatTurn {
                permission_mode,
                system_prompt,
                ..
            }) => {
                assert_eq!(permission_mode, PermissionMode::Plan);
                assert!(system_prompt.contains("EXACTLY 3 numbered options"));
            }
            other => panic!("expected Brainstorm ChatTurn, got {other:?}"),
        }
        assert!(
            rx.try_recv().is_err(),
            "must dispatch only 1 turn, not 2 split workers"
        );

        // /mission review launches Deep Review directly on #1 main (read-only, 0 extra threads).
        app.thread_runs.clear();
        app.execute_slash_command("/mission review");
        assert_eq!(app.workspace_threads.len(), initial_threads);
        assert_eq!(
            app.active_mission_ability_badge().as_deref(),
            Some("Deep Review · read-only")
        );
        match rx.try_recv() {
            Ok(BackendDispatch::ChatTurn {
                permission_mode,
                system_prompt,
                ..
            }) => {
                assert_eq!(permission_mode, PermissionMode::Plan);
                assert!(system_prompt.contains("Deep Corner-Case Review"));
            }
            other => panic!("expected Deep Review ChatTurn, got {other:?}"),
        }
    }

    #[test]
    fn picking_unsure_option_transitions_to_build_on_same_thread() {
        let (mut app, mut rx) = live_app_two_bots();
        app.open_direct_chat("@bot1");
        app.execute_slash_command("/mission unsure can we add workers?");
        let _ = rx.try_recv();
        app.thread_runs.clear();

        app.handle_ask_card_choice(0, "Add std::thread worker pool in src/parser.rs".into());
        assert_eq!(
            app.active_mission_ability_badge().as_deref(),
            Some("Build & Gate")
        );
        let tid = app.active_thread_key_for_bot("@bot1");
        let pins = app
            .store
            .as_ref()
            .unwrap()
            .list_pinned_messages(&tid)
            .unwrap();
        assert!(
            pins.iter()
                .all(|p| !p.body.contains("Do not start coding before clarifying")),
            "unsure non-goal must be replaced when transitioning to build"
        );
        match rx.try_recv() {
            Ok(BackendDispatch::ChatTurn {
                permission_mode,
                system_prompt,
                ..
            }) => {
                assert_ne!(permission_mode, PermissionMode::Plan);
                assert!(system_prompt.contains("Add std::thread worker pool in src/parser.rs"));
            }
            other => panic!("expected Build ChatTurn after AskCard pick, got {other:?}"),
        }
    }

    #[test]
    fn thread_pin_survives_reload_and_fork_inherits_pin() {
        let (mut app, _rx) = live_app_two_bots();
        app.open_direct_chat("@bot1");
        let main_id = app.active_engine_thread_id().unwrap();
        assert_eq!(app.active_thread_idx, 0);

        app.execute_slash_command("/thread pin Keep strict zero-copy parsing");
        app.reload_workspace_threads_for_bot("@bot1");
        assert_eq!(
            app.active_engine_thread_id().as_deref(),
            Some(main_id.as_str())
        );

        app.execute_slash_command("/thread pins");
        let toast = app.state.status_toast.clone().unwrap_or_default();
        assert!(
            toast.contains("Pins (1)") && toast.contains("Keep strict zero-copy parsing"),
            "unexpected /thread pins toast: {toast}"
        );

        app.execute_slash_command("/thread fork test-branch");
        assert_eq!(app.workspace_threads.len(), 2);
        assert_eq!(
            app.active_workspace_thread().unwrap().1.title,
            "test-branch"
        );
        let fork_id = app.active_engine_thread_id().unwrap();
        assert_ne!(fork_id, main_id);

        // Reloading while focused on the fork must keep active_thread_idx anchored on the fork.
        app.reload_workspace_threads_for_bot("@bot1");
        assert_eq!(
            app.active_engine_thread_id().as_deref(),
            Some(fork_id.as_str())
        );

        app.execute_slash_command("/thread pins");
        let fork_toast = app.state.status_toast.clone().unwrap_or_default();
        assert!(
            fork_toast.contains("Pins (1)") && fork_toast.contains("Keep strict zero-copy parsing"),
            "fork must inherit pin from parent, got: {fork_toast}"
        );
    }

    #[test]
    fn thread_delete_by_index_and_name_protects_main_and_reanchors_active() {
        let (mut app, _rx) = live_app_two_bots();
        app.open_direct_chat("@bot1");
        let main_id = app.active_engine_thread_id().unwrap();

        // /thread delete is gated as destructive through execute_slash_command.
        app.execute_slash_command("/thread delete branch-a");
        assert_eq!(
            app.pending_destructive_command.as_deref(),
            Some("/thread delete branch-a")
        );
        app.pending_destructive_command = None;

        // Protect #1 main by index, #1, and name.
        for protected in ["1", "#1", "main"] {
            app.execute_confirmed_slash_command(&format!("/thread delete {protected}"));
            assert_eq!(
                app.state.status_toast.as_deref(),
                Some("Cannot delete #1 main — use /thread reset to clear it"),
                "target={protected}"
            );
            assert_eq!(app.workspace_threads.len(), 1);
        }

        // Create two forks with a pin on the first.
        app.execute_slash_command("/thread fork branch-a");
        let branch_a_id = app.active_engine_thread_id().unwrap();
        app.execute_slash_command("/thread pin branch-a pin");
        app.execute_slash_command("/thread fork branch-b");
        let branch_b_id = app.active_engine_thread_id().unwrap();
        assert_eq!(app.workspace_threads.len(), 3);
        assert_eq!(
            app.active_engine_thread_id().as_deref(),
            Some(branch_b_id.as_str())
        );

        // Deleting non-active branch-a by 1-based index (2) keeps branch-b active.
        app.execute_confirmed_slash_command("/thread delete 2");
        assert_eq!(app.workspace_threads.len(), 2);
        assert_eq!(
            app.active_engine_thread_id().as_deref(),
            Some(branch_b_id.as_str())
        );
        let store = app.store.clone().unwrap();
        assert!(store.get_workspace_thread(&branch_a_id).unwrap().is_none());
        assert!(store.list_pinned_messages(&branch_a_id).unwrap().is_empty());

        // Deleting active branch-b by name re-anchors active thread back to #1 main.
        app.execute_confirmed_slash_command("/thread rm branch-b");
        assert_eq!(app.workspace_threads.len(), 1);
        assert_eq!(app.active_thread_idx, 0);
        assert_eq!(
            app.active_engine_thread_id().as_deref(),
            Some(main_id.as_str())
        );
        assert!(store.get_workspace_thread(&branch_b_id).unwrap().is_none());
    }

    fn sample_subagent_dock(
        mode: crate::ui::subagents::SubAgentDockMode,
        phase: crate::ui::subagents::SubAgentDockPhase,
    ) -> crate::ui::subagents::SubAgentDockState {
        use crate::ui::subagents::*;
        SubAgentDockState {
            mode,
            phase,
            selected_idx: 0,
            context_pack_tokens: 4200,
            cache_hit_pct: Some(78),
            peek_open: false,
            rows: vec![
                SubAgentRow {
                    step_index: 1,
                    title: "Refactor parser".into(),
                    bot_name: "@bot1".into(),
                    owned_paths: vec!["src/parser.rs".into()],
                    isolation: SubAgentIsolation::SharedSeq,
                    status: SubAgentStatus::Running(45),
                    tokens_used: 1200,
                    receipt_lines: vec!["Updated parse_expr".into(), "cargo test ok".into()],
                    live_log_tail: vec!["scanning src/parser.rs".into()],
                },
                SubAgentRow {
                    step_index: 2,
                    title: "Add unit tests".into(),
                    bot_name: "@bot2".into(),
                    owned_paths: vec!["tests/parser_test.rs".into()],
                    isolation: SubAgentIsolation::SharedSeq,
                    status: SubAgentStatus::Done,
                    tokens_used: 850,
                    receipt_lines: vec!["3 tests passed".into()],
                    live_log_tail: vec!["all green".into()],
                },
                SubAgentRow {
                    step_index: 3,
                    title: "Update docs".into(),
                    bot_name: "@bot1".into(),
                    owned_paths: vec!["README.md".into()],
                    isolation: SubAgentIsolation::SharedSeq,
                    status: SubAgentStatus::Blocked,
                    tokens_used: 400,
                    receipt_lines: vec!["waiting on API review".into()],
                    live_log_tail: vec!["blocked".into()],
                },
            ],
        }
    }

    fn buffer_text(term: &ratatui::Terminal<ratatui::backend::TestBackend>) -> String {
        let buf = term.backend().buffer();
        let mut out = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                out.push_str(buf.cell((x, y)).unwrap().symbol());
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn phase2_rounded_layout_responsive_and_abilities_strip() {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;
        let (mut app, _rx) = live_app_two_bots();
        app.open_direct_chat("@bot1");
        app.subagent_dock = Some(sample_subagent_dock(
            crate::ui::subagents::SubAgentDockMode::Expanded,
            crate::ui::subagents::SubAgentDockPhase::PreFlightRoster,
        ));

        // 140x40: all 3 rounded cards visible, empty ABILITIES shows "Auto-load ready"
        let mut t140 = Terminal::new(TestBackend::new(140, 40)).unwrap();
        t140.draw(|f| crate::ui::render(f, &app)).unwrap();
        assert!(app.sidebar_rect.get().is_some());
        assert!(app.threads_sidebar_rect.get().is_some());
        let txt140 = buffer_text(&t140);
        assert!(
            txt140.contains("╭") && txt140.contains("╯"),
            "rounded card borders"
        );
        assert!(txt140.contains("ABILITIES"));
        assert!(txt140.contains("Auto-load ready"));
        assert!(txt140.contains("Ctrl+S subagents"));
        assert!(txt140.contains("—% cache") || txt140.contains("— cache"));

        // Populated ABILITIES strip renders badge metadata
        app.active_abilities = vec![crate::ui::subagents::ActiveAbilityBadge {
            name: "rust-audit".into(),
            lesson_count: 4,
            scope: "repo".into(),
        }];
        t140.draw(|f| crate::ui::render(f, &app)).unwrap();
        assert!(buffer_text(&t140).contains("rust-audit · 4L · repo"));

        // 96x30: right sidebar auto-hidden, left + center visible
        let mut t96 = Terminal::new(TestBackend::new(96, 30)).unwrap();
        t96.draw(|f| crate::ui::render(f, &app)).unwrap();
        assert!(app.sidebar_rect.get().is_some());
        assert!(app.threads_sidebar_rect.get().is_none());

        // 72x24: both sidebars auto-hidden, center card renders with zero panic
        let mut t72 = Terminal::new(TestBackend::new(72, 24)).unwrap();
        t72.draw(|f| crate::ui::render(f, &app)).unwrap();
        assert!(app.sidebar_rect.get().is_none());
        assert!(app.threads_sidebar_rect.get().is_none());
    }

    #[test]
    fn phase2_threads_exclude_subagents_and_dock_phases_render() {
        use crate::ui::subagents::{SubAgentDockMode, SubAgentDockPhase};
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;
        let (mut app, _rx) = live_app_two_bots();
        app.open_direct_chat("@bot1");
        let user_thread_count = app.workspace_threads.len();
        assert_eq!(user_thread_count, 1);

        let mut term = Terminal::new(TestBackend::new(140, 40)).unwrap();
        for (mode, phase, needle) in [
            (
                SubAgentDockMode::Expanded,
                SubAgentDockPhase::PreFlightRoster,
                "ROSTER",
            ),
            (
                SubAgentDockMode::Expanded,
                SubAgentDockPhase::Running,
                "RUNNING",
            ),
            (
                SubAgentDockMode::Expanded,
                SubAgentDockPhase::Receipts,
                "RECEIPTS",
            ),
            (
                SubAgentDockMode::Collapsed,
                SubAgentDockPhase::Running,
                "Ctrl+S expand",
            ),
        ] {
            app.subagent_dock = Some(sample_subagent_dock(mode, phase));
            term.draw(|f| crate::ui::render(f, &app)).unwrap();
            assert_eq!(
                app.workspace_threads.len(),
                user_thread_count,
                "sub-agent rows must never enter THREADS"
            );
            let txt = buffer_text(&term);
            assert!(txt.contains("SUB-AGENTS"), "missing SUB-AGENTS label");
            assert!(txt.contains(needle), "expected {needle} in rendered buffer");
        }

        // Floating [v] Peek modal renders live_log_tail without mutating #1 main
        let msgs_before = app.state.direct_messages.len();
        let mut dock = sample_subagent_dock(SubAgentDockMode::Expanded, SubAgentDockPhase::Running);
        dock.peek_open = true;
        app.subagent_dock = Some(dock);
        term.draw(|f| crate::ui::render(f, &app)).unwrap();
        assert!(buffer_text(&term).contains("scanning src/parser.rs"));
        assert_eq!(app.state.direct_messages.len(), msgs_before);
    }

    #[test]
    fn phase2_subagent_dock_and_quick_pick_key_handlers() {
        use crate::ui::subagents::*;
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;
        let (mut app, _rx) = live_app_two_bots();
        app.open_direct_chat("@bot1");
        app.subagent_dock = Some(sample_subagent_dock(
            SubAgentDockMode::Expanded,
            SubAgentDockPhase::PreFlightRoster,
        ));
        app.subagent_dock_focused = true;

        // `s` cycles bot_name across configured BOTS
        let first_bot = app.subagent_dock.as_ref().unwrap().rows[0].bot_name.clone();
        app.handle_key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::NONE));
        let cycled_bot = app.subagent_dock.as_ref().unwrap().rows[0].bot_name.clone();
        assert_ne!(cycled_bot, first_bot);

        // `w` toggles Worktree and enforces max-2 worktrees
        app.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));
        assert_eq!(
            app.subagent_dock.as_ref().unwrap().rows[0].isolation,
            SubAgentIsolation::Worktree
        );
        app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));
        assert_eq!(
            app.subagent_dock.as_ref().unwrap().rows[1].isolation,
            SubAgentIsolation::Worktree
        );
        app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));
        assert_eq!(
            app.subagent_dock.as_ref().unwrap().rows[2].isolation,
            SubAgentIsolation::SharedSeq,
            "third row must stay SharedSeq due to max-2 worktree cap"
        );

        // `Ctrl+S` collapses and expands dock
        app.handle_key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
        assert_eq!(
            app.subagent_dock.as_ref().unwrap().mode,
            SubAgentDockMode::Collapsed
        );
        app.handle_key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
        assert_eq!(
            app.subagent_dock.as_ref().unwrap().mode,
            SubAgentDockMode::Expanded
        );

        // `v` opens Peek, `Esc` closes Peek without hiding dock
        app.handle_key(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE));
        assert!(app.subagent_dock.as_ref().unwrap().peek_open);
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(!app.subagent_dock.as_ref().unwrap().peek_open);
        assert_eq!(
            app.subagent_dock.as_ref().unwrap().mode,
            SubAgentDockMode::Expanded
        );

        // Quick-Pick `1`/`2`/`3`/`4`/`s` transitions
        app.quick_pick = Some(QuickPickState {
            step: 1,
            total: 3,
            question: "Pick test strategy".into(),
            options: vec![
                QuickPickOption {
                    label: "Unit tests".into(),
                    recommended: true,
                },
                QuickPickOption {
                    label: "Integration tests".into(),
                    recommended: false,
                },
                QuickPickOption {
                    label: "Both".into(),
                    recommended: false,
                },
            ],
            allow_other: true,
            typing_other: false,
        });
        let mut term = Terminal::new(TestBackend::new(120, 32)).unwrap();
        term.draw(|f| crate::ui::render(f, &app)).unwrap();
        assert!(buffer_text(&term).contains("Quick-Pick 1/3"));

        // `4` switches to typing_other and focuses Composer
        app.handle_key(KeyEvent::new(KeyCode::Char('4'), KeyModifiers::NONE));
        assert!(app.quick_pick.as_ref().unwrap().typing_other);
        assert_eq!(app.focus, FocusPane::Composer);

        // `2` selects option 2 when typing_other == false
        app.quick_pick.as_mut().unwrap().typing_other = false;
        app.handle_key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE));
        assert!(app.quick_pick.is_none());
        assert_eq!(
            app.last_quick_pick_event,
            Some(QuickPickSelection::Option {
                index: 1,
                label: "Integration tests".into()
            })
        );
    }

    #[test]
    fn phase5_modeless_mission_unsure_and_nl_split_keep_threads_clean() {
        let (mut app, _rx) = live_app_two_bots();
        app.open_direct_chat("@bot1");
        let thread_count_before = app.workspace_threads.len();

        // Natural-language split trigger opens editable Pre-Flight Roster without adding threads.
        app.send_chat_message("use agents to deep research Rust DBs".into());
        assert_eq!(app.workspace_threads.len(), thread_count_before);
        let dock = app.subagent_dock.as_ref().expect("PreFlightRoster dock");
        assert_eq!(
            dock.phase,
            crate::ui::subagents::SubAgentDockPhase::PreFlightRoster
        );
        assert_eq!(dock.rows.len(), 3);

        // /unsure switches to read-only Plan mode and /unsure off restores Manual.
        app.execute_slash_command("/unsure auth architecture");
        assert_eq!(app.permission_mode, quel_core::PermissionMode::Plan);
        app.execute_slash_command("/unsure off");
        assert_eq!(app.permission_mode, quel_core::PermissionMode::Manual);

        // Mode-less /mission <idea> -> QuickPick 1/3 -> `s` accepts recommended -> .quel/mission.md + pin.
        app.execute_slash_command("/mission build a tiny todo CLI");
        assert!(app.quick_pick.is_some());
        assert!(app.mission_interview.is_some());
        app.handle_key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::NONE));
        assert!(app.quick_pick.is_none());
        assert!(app.mission_interview.is_none());
        let mission_md = std::fs::read_to_string(app.active_project_dir().join(".quel/mission.md"))
            .expect(".quel/mission.md");
        assert!(mission_md.contains("build a tiny todo CLI"));
        let tid = app.active_engine_thread_id().unwrap();
        let pins = app
            .store
            .as_ref()
            .unwrap()
            .list_pinned_messages(&tid)
            .unwrap();
        assert!(!pins.is_empty());

        // [Enter] in PreFlightRoster launches steps, writes .quel/progress.md, transitions to Receipts.
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(
            app.subagent_dock.as_ref().map(|d| d.phase),
            Some(crate::ui::subagents::SubAgentDockPhase::Receipts)
        );
        assert!(app.active_project_dir().join(".quel/progress.md").exists());
        assert_eq!(app.workspace_threads.len(), thread_count_before);
    }

    #[test]
    fn observational_tool_started_never_creates_pending_approval_gate_across_all_modes() {
        for mode in [
            PermissionMode::Plan,
            PermissionMode::Manual,
            PermissionMode::AutoAcceptEdits,
            PermissionMode::FullAccess,
        ] {
            let (mut app, _rx) = live_app_two_bots();
            app.permission_mode = mode;
            app.open_direct_chat("@bot1");
            let tid = app.active_thread_key_for_bot("@bot1");
            let (turn_id, cancel) = app.allocate_turn_token();
            app.thread_runs.insert(
                turn_id,
                ThreadRunState::new("claude".into(), None, false)
                    .with_target(tid.clone(), "@bot1", None)
                    .bind_turn(turn_id, cancel),
            );

            app.record_tool_started_for_turn(turn_id, &tid, "bash".into(), "cargo test".into());
            app.record_tool_started_for_turn(
                turn_id,
                &tid,
                "edit_file".into(),
                "src/lib.rs".into(),
            );

            assert!(
                app.pending_action_approval.is_none(),
                "observational ToolStarted in {mode:?} must never create a pending approval gate"
            );
            assert!(app.pending_action_queue.is_empty());
            assert_eq!(app.needs_you_count(), 0);
            let notice = app
                .thread_runs
                .get(&turn_id)
                .and_then(|r| r.observational_tool.as_ref())
                .expect("observational running status must be recorded");
            assert_eq!(notice.state, quel_core::ApprovalExecutionState::Running);
            assert!(notice.supports_cancel);

            app.record_tool_finished_for_turn(
                turn_id,
                &tid,
                "edit_file".into(),
                true,
                "edited".into(),
            );
            assert!(
                app.thread_runs
                    .get(&turn_id)
                    .and_then(|r| r.observational_tool.as_ref())
                    .is_none()
            );
        }
    }

    #[test]
    fn duplicate_and_stale_tool_events_do_not_resurrect_runs_or_notices() {
        let (mut app, _rx) = live_app_two_bots();
        app.open_direct_chat("@bot1");
        let tid = app.active_thread_key_for_bot("@bot1");
        let (turn_id, cancel) = app.allocate_turn_token();
        app.thread_runs.insert(
            turn_id,
            ThreadRunState::new("claude".into(), None, false)
                .with_target(tid.clone(), "@bot1", None)
                .bind_turn(turn_id, cancel),
        );

        // Duplicate ToolStarted events deduplicate cleanly.
        app.record_tool_started_for_turn(turn_id, &tid, "bash".into(), "echo ok".into());
        app.record_tool_started_for_turn(turn_id, &tid, "bash".into(), "echo ok".into());
        assert_eq!(app.thread_runs.get(&turn_id).unwrap().tool_calls.len(), 1);

        // Cancel the turn; stale events arriving afterward must be ignored.
        assert!(app.cancel_thread_turn(&tid));
        assert!(!app.thread_runs.contains_key(&turn_id));
        app.record_tool_started_for_turn(turn_id, &tid, "bash".into(), "late event".into());
        app.record_tool_finished_for_turn(turn_id, &tid, "bash".into(), true, "late".into());
        assert!(
            !app.thread_runs.contains_key(&turn_id),
            "stale tool event must not resurrect a cancelled turn"
        );
        assert!(app.pending_action_approval.is_none());
    }

    #[test]
    fn plainchunks_manual_mode_does_not_enqueue_fake_approval_card_and_non_blocking_guard_holds() {
        let (mut app, mut rx) = live_app_two_bots();
        app.permission_mode = PermissionMode::Manual;
        app.state.bots[0].runtime = "kiro".into();
        app.state.bots[0].provider = "kiro".into();
        app.open_direct_chat("@bot1");

        app.send_chat_message("please run cargo test".into());
        assert!(
            app.pending_action_approval.is_none(),
            "PlainChunks CLI in Manual mode must not enqueue a misleading pre-dispatch approval card"
        );
        assert!(rx.try_recv().is_ok());

        // Defense-in-depth: enqueue_action_approval rejects non-blocking states.
        app.enqueue_action_approval(PendingActionApproval {
            thread_id: "direct:@bot1".into(),
            bot_handle: "@bot1".into(),
            kind: PendingActionKind::ShellCommand {
                command: "cargo test".into(),
            },
            state: quel_core::ApprovalExecutionState::Running,
            selected: 0,
        });
        assert!(app.pending_action_approval.is_none());

        // Defense-in-depth: resolving a non-blocking card never mutates allowlists.
        app.pending_action_approval = Some(PendingActionApproval {
            thread_id: "direct:@bot1".into(),
            bot_handle: "@bot1".into(),
            kind: PendingActionKind::ShellCommand {
                command: "cargo test".into(),
            },
            state: quel_core::ApprovalExecutionState::Unsupported,
            selected: 1,
        });
        app.resolve_inline_action_approval(2);
        assert!(app.pending_action_approval.is_none());
        assert!(
            !app.thread_allowlist_allows(
                "direct:@bot1",
                &PendingActionKind::ShellCommand {
                    command: "cargo test".into(),
                }
            ),
            "non-blocking card must never mutate thread allowlists"
        );
    }

    #[test]
    fn cancelling_observational_turn_preserves_unrelated_thread_and_restart_drops_unapproved_bot() {
        let dir = std::env::temp_dir().join(format!("quel-restart-{}", uuid_like()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("quel.db");
        let store = quel_core::QuelStore::open(&db_path).expect("open store");
        let (tx, _rx) = mpsc::channel(128);
        let mut app = App::new_live(store, tx.clone());
        app.first_run_setup = false;
        app.state.bots = vec![
            test_bot("@bot1", BotRole::CodingBuilder),
            test_bot("@bot2", BotRole::CodingBuilder),
        ];

        // Start observational running tool on @bot1 and unrelated turn + gate on @bot2.
        app.open_direct_chat("@bot1");
        let t1 = app.focused_thread_id().expect("focused thread for @bot1");
        let t2 = "direct:@bot2".to_string();
        assert_ne!(t1, t2);
        let (id1, c1) = app.allocate_turn_token();
        let (id2, c2) = app.allocate_turn_token();
        app.thread_runs.insert(
            id1,
            ThreadRunState::new("claude".into(), None, false)
                .with_target(t1.clone(), "@bot1", None)
                .bind_turn(id1, c1.clone()),
        );
        app.thread_runs.insert(
            id2,
            ThreadRunState::new("claude".into(), None, false)
                .with_target(t2.clone(), "@bot2", None)
                .bind_turn(id2, c2.clone()),
        );
        app.record_tool_started_for_turn(id1, &t1, "bash".into(), "sleep 5".into());

        // Queue a genuine CreatePrivilegedBot gate on @bot2 (not yet approved).
        let priv_reply = "[[QUEL_CREATE_BOT: {\"name\":\"Unapproved\",\"handle\":\"@unapproved\",\"role\":\"CodingBuilder\",\"powers\":{\"read_repo\":true,\"edit_worktree\":true,\"run_shell\":true}}]]";
        app.finish_stream_turn_for_turn(id2, &t2, priv_reply.into(), "claude/sonnet");
        assert!(!app.state.bots.iter().any(|b| b.handle == "@unapproved"));
        assert!(matches!(
            app.pending_action_approval
                .as_ref()
                .map(|c| (&c.kind, c.state)),
            Some((
                PendingActionKind::CreatePrivilegedBot { .. },
                quel_core::ApprovalExecutionState::PendingApproval
            ))
        ));

        // Esc on @bot1 cancels @bot1's observational run without touching @bot2's pending gate.
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(c1.is_cancelled());
        assert!(!c2.is_cancelled());
        assert!(app.pending_action_approval.is_some());

        // Simulate restart: reopened App has zero unapproved bot persisted and no stale gate.
        drop(app);
        let reopened_store = quel_core::QuelStore::open(&db_path).expect("reopen store");
        let restarted = App::new_live(reopened_store, tx);
        assert!(
            !restarted
                .state
                .bots
                .iter()
                .any(|b| b.handle == "@unapproved"),
            "unapproved privileged bot must never be persisted across restart"
        );
        assert!(restarted.pending_action_approval.is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sandbox_inputs_for_enforces_manual_auto_and_full_access_ceilings() {
        let app = App::new_demo();
        let cwd = std::env::temp_dir().join("synthetic-manual-ceiling");

        let (_, plan_pol) =
            app.sandbox_inputs_for("@builder", &cwd, "claude", PermissionMode::Plan, &[]);
        assert!(plan_pol.write_paths.is_empty() && !plan_pol.run_shell);

        let (_, manual_pol) =
            app.sandbox_inputs_for("@builder", &cwd, "claude", PermissionMode::Manual, &[]);
        assert!(
            manual_pol.write_paths.is_empty() && !manual_pol.run_shell,
            "Manual mode must never silently grant write or shell powers on external CLIs"
        );

        let (_, auto_pol) = app.sandbox_inputs_for(
            "@builder",
            &cwd,
            "claude",
            PermissionMode::AutoAcceptEdits,
            &[],
        );
        assert!(auto_pol.write_paths.contains(&cwd) && !auto_pol.run_shell);

        let (_, full_pol) =
            app.sandbox_inputs_for("@builder", &cwd, "claude", PermissionMode::FullAccess, &[]);
        assert!(full_pol.write_paths.contains(&cwd) && full_pol.run_shell);

        // Non-blocking card cannot enter reject-reason input mode.
        let mut app = App::new_demo();
        app.pending_action_approval = Some(PendingActionApproval {
            thread_id: "direct:@builder".into(),
            bot_handle: "@builder".into(),
            kind: PendingActionKind::ShellCommand {
                command: "echo test".into(),
            },
            state: quel_core::ApprovalExecutionState::Running,
            selected: 0,
        });
        app.begin_reject_with_reason();
        assert!(app.approval_reject_reason.is_none());
    }

    #[test]
    fn durable_grants_survive_restart_and_compaction_without_cross_thread_or_workspace_leakage() {
        let dir = std::env::temp_dir().join(format!("quel-durable-{}", uuid_like()));
        let ws_a = dir.join("ws_a");
        let ws_b = dir.join("ws_b");
        std::fs::create_dir_all(&ws_a).unwrap();
        std::fs::create_dir_all(&ws_b).unwrap();
        let db_path = dir.join("quel.db");

        let (tx, _rx) = mpsc::channel(128);
        let store = quel_core::QuelStore::open(&db_path).unwrap();
        let bot1 = test_bot("@bot1", BotRole::CodingBuilder);
        let bot2 = test_bot("@bot2", BotRole::CodingBuilder);
        store.save_bot(&bot1, "").unwrap();
        store.save_bot(&bot2, "").unwrap();
        let mut app = App::new_live(store, tx.clone());
        app.first_run_setup = false;
        app.permission_mode = PermissionMode::Manual;
        app.state.projects[0].path = ws_a.to_string_lossy().into_owned();
        app.open_direct_chat("@bot1");
        let tid1 = app.active_thread_key_for_bot("@bot1");

        // Grant `cargo test` in thread 1 via [a] (choice 2).
        assert!(!app.request_action_approval(
            tid1.clone(),
            "@bot1".into(),
            PendingActionKind::ShellCommand {
                command: "cargo test --workspace".into(),
            },
        ));
        app.resolve_inline_action_approval(2);
        let key = quel_core::thread_approval_allowlist_kv_key(&tid1);
        assert!(
            app.store
                .as_ref()
                .unwrap()
                .get_setting(&key)
                .unwrap()
                .is_some(),
            "grant must be persisted in SQLite immediately after resolve_inline_action_approval(2); toast={:?}",
            app.state.status_toast
        );

        // Same thread + workspace + bot + mode succeeds without duplicate prompt.
        assert!(app.request_action_approval(
            tid1.clone(),
            "@bot1".into(),
            PendingActionKind::ShellCommand {
                command: "cargo test -p quel-core".into(),
            },
        ));

        // Sibling thread (@bot2) MUST NOT inherit the grant (no global session_allowlist leak).
        assert!(!app.is_action_auto_allowed_for_thread_for_bot(
            "direct:@bot2",
            "@bot2",
            &PendingActionKind::ShellCommand {
                command: "cargo test -p quel-core".into(),
            },
        ));

        // Switching to Plan mode MUST block even the previously granted command.
        app.permission_mode = PermissionMode::Plan;
        assert!(!app.is_action_auto_allowed_for_thread_for_bot(
            &tid1,
            "@bot1",
            &PendingActionKind::ShellCommand {
                command: "cargo test -p quel-core".into(),
            },
        ));
        app.permission_mode = PermissionMode::Manual;

        // Switching active workspace to ws_b MUST NOT inherit ws_a's grant!
        app.state.projects[0].path = ws_b.to_string_lossy().into_owned();
        assert!(!app.is_action_auto_allowed_for_thread_for_bot(
            &tid1,
            "@bot1",
            &PendingActionKind::ShellCommand {
                command: "cargo test -p quel-core".into(),
            },
        ));
        app.state.projects[0].path = ws_a.to_string_lossy().into_owned();

        // Compacting the thread preserves the valid durable grant!
        app.execute_slash_command("/thread compact 4");
        assert!(app.is_action_auto_allowed_for_thread_for_bot(
            &tid1,
            "@bot1",
            &PendingActionKind::ShellCommand {
                command: "cargo test -p quel-core".into(),
            },
        ));

        // Grant a thread-scoped egress host in tid1 and verify active_thread_egress_hosts isolation.
        app.record_warden_egress_blocked(0, &tid1, "docs.rs".into());
        app.resolve_inline_action_approval(2);
        let key = quel_core::thread_approval_allowlist_kv_key(&tid1);
        assert!(
            app.store
                .as_ref()
                .unwrap()
                .get_setting(&key)
                .unwrap()
                .is_some(),
            "grant must be persisted in SQLite immediately after resolve_inline_action_approval(2); toast={:?}",
            app.state.status_toast
        );
        let hosts_t1 =
            app.active_thread_egress_hosts(&tid1, &ws_a, "@bot1", PermissionMode::Manual);
        assert!(hosts_t1.contains(&"docs.rs".to_string()));
        assert!(
            app.active_thread_egress_hosts("direct:@bot2", &ws_a, "@bot2", PermissionMode::Manual)
                .is_empty()
        );
        assert!(
            app.active_thread_egress_hosts(&tid1, &ws_b, "@bot1", PermissionMode::Manual)
                .is_empty()
        );

        // Simulated restart: reopened App reloads valid durable grants from SQLite!
        drop(app);
        let reopened = quel_core::QuelStore::open(&db_path).unwrap();
        let mut restarted = App::new_live(reopened, tx);
        restarted.first_run_setup = false;
        restarted.permission_mode = PermissionMode::Manual;
        restarted.state.projects[0].path = ws_a.to_string_lossy().into_owned();
        restarted.state.bots = vec![
            test_bot("@bot1", BotRole::CodingBuilder),
            test_bot("@bot2", BotRole::CodingBuilder),
        ];
        // Verify persisted egress grant is loaded directly from SQLite before any in-memory lookup.
        assert!(
            restarted
                .active_thread_egress_hosts(&tid1, &ws_a, "@bot1", PermissionMode::Manual)
                .contains(&"docs.rs".to_string())
        );
        assert!(
            restarted
                .active_thread_egress_hosts("direct:@bot2", &ws_a, "@bot2", PermissionMode::Manual)
                .is_empty()
        );
        assert!(
            restarted
                .active_thread_egress_hosts(&tid1, &ws_b, "@bot1", PermissionMode::Manual)
                .is_empty()
        );
        let probe_kind = PendingActionKind::ShellCommand {
            command: "cargo test -p quel-tui".into(),
        };
        let raw_after = restarted
            .store
            .as_ref()
            .unwrap()
            .get_setting(&quel_core::thread_approval_allowlist_kv_key(&tid1));
        let loaded_after = restarted
            .store
            .as_ref()
            .unwrap()
            .load_thread_approval_allowlist(&tid1);
        let ctx_after = restarted.approval_scope_context_for(&tid1, "@bot1", &probe_kind);
        assert!(
            restarted.request_action_approval(tid1.clone(), "@bot1".into(), probe_kind),
            "restarted must authorize persisted grant; raw={raw_after:?}, loaded={loaded_after:?}, ctx={ctx_after:?}"
        );
        assert!(!restarted.is_action_auto_allowed_for_thread_for_bot(
            "direct:@bot2",
            "@bot2",
            &PendingActionKind::ShellCommand {
                command: "cargo test -p quel-tui".into(),
            },
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn uuid_like() -> String {
        format!(
            "{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        )
    }
}
