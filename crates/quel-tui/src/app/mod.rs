use crate::clipboard;
use crate::pool_tracker::PoolTracker;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use quel_core::*;
use quel_mux::Osc7501State;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

mod chat;
mod commands;
mod delegation;
mod input;
mod wizard;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseTextSelection {
    pub start_col: u16,
    pub start_row: u16,
    pub end_col: u16,
    pub end_row: u16,
    pub dragging: bool,
}

impl MouseTextSelection {
    /// Return normalized `(start, end)` in reading order `(row, col)`.
    pub fn normalized(&self) -> ((u16, u16), (u16, u16)) {
        let a = (self.start_row, self.start_col);
        let b = (self.end_row, self.end_col);
        if a <= b { (a, b) } else { (b, a) }
    }

    pub fn is_non_empty(&self) -> bool {
        self.start_row != self.end_row || self.start_col != self.end_col
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevStudioTab {
    Brief,
    Bible,
    Storyboard,
    Render,
    Publish,
}

/// Lazy single-frame `ratatui-image` preview cache (max 960x540, dropped on screen leave).
pub struct StudioPreviewCache {
    pub source_path: std::path::PathBuf,
    pub protocol: ratatui_image::protocol::StatefulProtocol,
}

impl StudioPreviewCache {
    pub fn load_capped(path: &std::path::Path) -> Option<Self> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())?;
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg") {
            return None;
        }
        let img = image::open(path).ok()?;
        let capped = if img.width() > 960 || img.height() > 540 {
            img.thumbnail(960, 540)
        } else {
            img
        };
        let picker = ratatui_image::picker::Picker::halfblocks();
        let protocol = picker.new_resize_protocol(capped);
        Some(Self {
            source_path: path.to_path_buf(),
            protocol,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevStudioAssetFilter {
    All,
    Video,
    Image,
}

impl DevStudioAssetFilter {
    pub fn next(self) -> Self {
        match self {
            Self::All => Self::Video,
            Self::Video => Self::Image,
            Self::Image => Self::All,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Video => "Video",
            Self::Image => "Image",
        }
    }

    pub fn matches_kind(self, kind: &str) -> bool {
        let lower = kind.to_lowercase();
        match self {
            Self::All => true,
            Self::Video => {
                lower.contains("mp4") || lower.contains("video") || lower.contains("webm")
            }
            Self::Image => {
                !lower.contains("mp4") && !lower.contains("video") && !lower.contains("webm")
            }
        }
    }
}

pub fn cloud_provider_for_image_provider(provider: ImageGenProvider) -> Option<CloudProviderId> {
    match provider {
        ImageGenProvider::CloudflareFluxFree => Some(CloudProviderId::CloudflareWorkersAi),
        ImageGenProvider::HuggingFaceFluxFree => Some(CloudProviderId::HuggingFace),
        ImageGenProvider::NanoBananaFlash
        | ImageGenProvider::NanoBananaLite
        | ImageGenProvider::NanoBananaPro => Some(CloudProviderId::GoogleAiStudio),
        ImageGenProvider::AgnesImage21Flash | ImageGenProvider::AgnesImage20Flash => {
            Some(CloudProviderId::AgnesAi)
        }
        ImageGenProvider::FluxKontext => Some(CloudProviderId::FalAi),
        _ => None,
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
pub struct DelegationOrigin {
    pub from_thread_id: String,
    pub delegation_id: String,
    pub from_handle: String,
    pub to_handle: String,
}

#[derive(Debug, Clone)]
pub struct ThreadRunState {
    pub spinner_tick: usize,
    pub started_at: std::time::Instant,
    pub runtime_label: String,
    pub thinking_buffer: String,
    pub stream_buffer: String,
    pub tool_calls: Vec<ToolCallRecord>,
    pub tool_started_at: Vec<std::time::Instant>,
    pub delegation_origin: Option<DelegationOrigin>,
    pub is_kickoff: bool,
    /// Backend turn id + token of the run (set by `bind_turn`) so cancel/failure can be targeted per thread.
    pub turn_id: u64,
    pub cancel: Option<CancellationToken>,
}

impl ThreadRunState {
    pub fn bind_turn(mut self, turn_id: u64, cancel: CancellationToken) -> Self {
        self.turn_id = turn_id;
        self.cancel = Some(cancel);
        self
    }

    pub fn new(
        runtime_label: String,
        delegation_origin: Option<DelegationOrigin>,
        is_kickoff: bool,
    ) -> Self {
        Self {
            spinner_tick: 0,
            started_at: std::time::Instant::now(),
            runtime_label,
            thinking_buffer: String::new(),
            stream_buffer: String::new(),
            tool_calls: Vec::new(),
            tool_started_at: Vec::new(),
            delegation_origin,
            is_kickoff,
            turn_id: 0,
            cancel: None,
        }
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
        permission_mode: PermissionMode,
        system_prompt: String,
        user_prompt: String,
    },
    /// Abort the running job of `thread_id` (drops the child process; `kill_on_drop` + group kill).
    CancelTurn {
        thread_id: String,
    },
    SyncModels {
        provider: String,
    },
    ProbeColab,
    DiscoverTailscale,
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
    DetectWranglerAccountId,
    BootstrapColabCli {
        cancel: CancellationToken,
    },
    ProbeCloudKeyStatuses,
    DeleteProviderKey {
        provider: CloudProviderId,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposerPopupKind {
    Slash,
    AtTrigger, // triggered by `@`, `@pro`, `@mod`, `@eff`
    Skill,     // triggered by `$`
    Provider,  // triggered by `@provider`
    Model,     // triggered by `@model`
    Effort,    // triggered by `@effort`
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
    pub slash_popup_open: bool,
    pub popup_kind: ComposerPopupKind,
    pub slash_selected: usize,

    // Active chat bot / project / provider / model / effort controls
    pub active_project_idx: usize,
    pub active_bot: Option<String>,
    pub active_provider: String,
    pub active_model: String,
    pub active_effort: String,
    pub permission_mode: PermissionMode,
    pub pending_exec_approval: Option<PendingExecutionApproval>,
    pub synced_models: std::collections::HashMap<String, Vec<String>>,
    pub sidebar_open: bool,

    // Multi-session concurrent background PTY playground manager (replaces blocking TTY handoff)
    pub pty_manager: crate::pty_manager::PtyManager,

    // Modals & split pane
    pub help_open: bool,
    pub wizard: Option<CreateBotWizard>,
    pub skill_wizard: Option<CreateSkillWizard>,
    pub schedule_wizard: Option<ScheduleWizard>,
    pub mcp_connect_modal: Option<McpConnectModal>,
    pub provider_auth_prompt: Option<ProviderAuthPrompt>,
    pub folder_picker: Option<FolderPickerState>,
    pub connect: ConnectState,
    pub lessons: Vec<Qlesson>,
    pub lesson_domain_idx: usize,
    pub studio_image_provider: ImageGenProvider,
    pub studio_video_provider: VideoGenProvider,
    pub studio_tab: DevStudioTab,
    pub studio_asset_filter: DevStudioAssetFilter,
    pub studio_key_cursor: usize,
    pub studio_project: quel_core::StudioProject,
    pub studio_aspect_9x16: bool,
    pub studio_selected_shot: usize,
    pub studio_preview_cache: std::cell::RefCell<Option<StudioPreviewCache>>,
    pub connected_cloud_providers: std::collections::HashSet<CloudProviderId>,
    pub split_pty_open: bool,
    pub active_pty_idx: usize,

    // List cursors for screens
    pub main_scroll: u16,
    pub last_max_scroll: std::cell::Cell<u16>,
    pub auto_follow: bool,
    pub list_cursor: usize,

    // Clickable mouse hit-boxes (populated during ui::render)
    pub btn_wizard_browse: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub btn_sidebar_add_project: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub btn_folder_choose: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub folder_list_rect: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub composer_rect: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub main_rect: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub sidebar_rect: std::cell::Cell<Option<ratatui::layout::Rect>>,

    // Phase 1 real backend wiring (None in --demo mode)
    pub store: Option<QuelStore>,
    pub dispatch_tx: Option<mpsc::UnboundedSender<BackendDispatch>>,
    pub first_run_setup: bool,

    // Running / Thinking animation state (ONLY ticks while active_turns > 0 or thread_runs non-empty -> 0.0% idle CPU)
    pub active_turns: usize,
    pub spinner_tick: usize,
    pub turn_seq: u64,
    pub active_turn_ids: std::collections::HashSet<u64>,
    pub active_turn_tokens: Vec<CancellationToken>,
    pub pending_osc_7501: Option<Osc7501State>,
    pub toast_expires_at: Option<std::time::Instant>,

    // Per-thread parallel run state, per-thread message cache, unread badges & delegation jump target
    pub thread_runs: std::collections::HashMap<String, ThreadRunState>,
    pub thread_messages_cache: std::collections::HashMap<String, Vec<ChatMessage>>,
    pub unread_threads: std::collections::HashSet<String>,
    pub last_delegation_target: Option<String>,
    pub pending_image_gen_queue: std::collections::VecDeque<(String, QuelImageGenRequest)>,

    // Mouse drag selection, Alt+M / F2 toggle & 3-layer clipboard copy
    pub mouse_capture_enabled: bool,
    pub pending_mouse_capture_toggle: Option<bool>,
    pub pending_clipboard_copy: Option<String>,
    pub mouse_selection: Option<MouseTextSelection>,
    pub main_pane_rendered_lines: std::cell::RefCell<Vec<String>>,

    // Security / reliability state
    pub allow_unsandboxed: bool,
    /// `Some(true)` = `warden doctor` READY, `Some(false)` = unavailable (UNSANDBOXED banner), `None` = probing / demo.
    pub warden_ready: Option<bool>,
    /// Live `quel-mux` Hot/Warm/Cold tracker (None in --demo mode).
    pub pool: Option<PoolTracker>,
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
            slash_popup_open: false,
            popup_kind: ComposerPopupKind::Slash,
            slash_selected: 0,
            active_project_idx: 0,
            active_bot: Some("@builder".into()),
            active_provider: "claude".into(),
            active_model: "claude-sonnet-4-6".into(),
            active_effort: "high".into(),
            permission_mode: PermissionMode::ApproveEdits,
            pending_exec_approval: None,
            synced_models: std::collections::HashMap::new(),
            sidebar_open: true,
            pty_manager: crate::pty_manager::PtyManager::default(),
            help_open: false,
            wizard: None,
            skill_wizard: None,
            schedule_wizard: None,
            mcp_connect_modal: None,
            provider_auth_prompt: None,
            folder_picker: None,
            connect: ConnectState::default(),
            lessons: starter_lessons(),
            lesson_domain_idx: 0,
            studio_image_provider: ImageGenProvider::PollinationsFluxFree,
            studio_video_provider: VideoGenProvider::HyperFrames,
            studio_tab: DevStudioTab::Render,
            studio_asset_filter: DevStudioAssetFilter::All,
            studio_key_cursor: 0,
            studio_project: quel_core::StudioProject::new("@marketing", "launch-reel"),
            studio_aspect_9x16: false,
            studio_selected_shot: 0,
            studio_preview_cache: std::cell::RefCell::new(None),
            connected_cloud_providers: std::collections::HashSet::new(),
            split_pty_open: false,
            active_pty_idx: 0,
            main_scroll: 0,
            last_max_scroll: std::cell::Cell::new(0),
            auto_follow: true,
            list_cursor: 0,
            btn_wizard_browse: std::cell::Cell::new(None),
            btn_sidebar_add_project: std::cell::Cell::new(None),
            btn_folder_choose: std::cell::Cell::new(None),
            folder_list_rect: std::cell::Cell::new(None),
            composer_rect: std::cell::Cell::new(None),
            main_rect: std::cell::Cell::new(None),
            sidebar_rect: std::cell::Cell::new(None),
            store: None,
            dispatch_tx: None,
            first_run_setup: false,
            active_turns: 0,
            spinner_tick: 0,
            turn_seq: 0,
            active_turn_ids: std::collections::HashSet::new(),
            active_turn_tokens: Vec::new(),
            pending_osc_7501: None,
            toast_expires_at: None,
            thread_runs: std::collections::HashMap::new(),
            thread_messages_cache: std::collections::HashMap::new(),
            unread_threads: std::collections::HashSet::new(),
            last_delegation_target: None,
            pending_image_gen_queue: std::collections::VecDeque::new(),
            mouse_capture_enabled: true,
            pending_mouse_capture_toggle: None,
            pending_clipboard_copy: None,
            mouse_selection: None,
            main_pane_rendered_lines: std::cell::RefCell::new(Vec::new()),
            allow_unsandboxed: false,
            warden_ready: None,
            pool: None,
        }
    }

    pub fn new_live(store: QuelStore, dispatch_tx: mpsc::UnboundedSender<BackendDispatch>) -> Self {
        let mut state = QuelState::empty_live();
        state.runtimes = probe_local_runtimes();
        state.providers = build_live_providers(&state.runtimes);
        state.skills = scan_local_skills();
        let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
        state.studio_assets = scan_local_media_assets(&cwd);
        let saved_mcp_ids = store.list_enabled_mcp_ids().unwrap_or_default();
        let default_connect = ConnectState {
            connected_mcps: saved_mcp_ids.clone(),
            ..Default::default()
        };
        state.plugins = CURATED_MCP_CATALOG
            .iter()
            .map(|entry| {
                let enabled = saved_mcp_ids.iter().any(|id| id == entry.id);
                catalog_entry_to_plugin(entry, enabled)
            })
            .collect();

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
            slash_popup_open: false,
            popup_kind: ComposerPopupKind::Slash,
            slash_selected: 0,
            active_project_idx: 0,
            active_bot: initial_bot,
            active_provider: initial_provider,
            active_model: initial_model,
            active_effort: initial_effort,
            permission_mode: PermissionMode::ApproveEdits,
            pending_exec_approval: None,
            synced_models: std::collections::HashMap::new(),
            sidebar_open: true,
            pty_manager: crate::pty_manager::PtyManager::default(),
            help_open: false,
            wizard: None,
            skill_wizard: None,
            schedule_wizard: None,
            mcp_connect_modal: None,
            provider_auth_prompt: None,
            folder_picker: None,
            connect: default_connect,
            lessons: starter_lessons(),
            lesson_domain_idx: 0,
            studio_image_provider: ImageGenProvider::PollinationsFluxFree,
            studio_video_provider: VideoGenProvider::HyperFrames,
            studio_tab: DevStudioTab::Render,
            studio_asset_filter: DevStudioAssetFilter::All,
            studio_key_cursor: 0,
            studio_project: quel_core::StudioProject::new("@marketing", "launch-reel"),
            studio_aspect_9x16: false,
            studio_selected_shot: 0,
            studio_preview_cache: std::cell::RefCell::new(None),
            connected_cloud_providers: std::collections::HashSet::new(),
            split_pty_open: false,
            active_pty_idx: 0,
            main_scroll: 0,
            last_max_scroll: std::cell::Cell::new(0),
            auto_follow: true,
            list_cursor: 0,
            btn_wizard_browse: std::cell::Cell::new(None),
            btn_sidebar_add_project: std::cell::Cell::new(None),
            btn_folder_choose: std::cell::Cell::new(None),
            folder_list_rect: std::cell::Cell::new(None),
            composer_rect: std::cell::Cell::new(None),
            main_rect: std::cell::Cell::new(None),
            sidebar_rect: std::cell::Cell::new(None),
            store: Some(store),
            dispatch_tx: Some(dispatch_tx),
            first_run_setup,
            active_turns: 0,
            spinner_tick: 0,
            turn_seq: 0,
            active_turn_ids: std::collections::HashSet::new(),
            active_turn_tokens: Vec::new(),
            pending_osc_7501: None,
            toast_expires_at: None,
            thread_runs: std::collections::HashMap::new(),
            thread_messages_cache: std::collections::HashMap::new(),
            unread_threads: std::collections::HashSet::new(),
            last_delegation_target: None,
            pending_image_gen_queue: std::collections::VecDeque::new(),
            mouse_capture_enabled: true,
            pending_mouse_capture_toggle: None,
            pending_clipboard_copy: None,
            mouse_selection: None,
            main_pane_rendered_lines: std::cell::RefCell::new(Vec::new()),
            allow_unsandboxed: false,
            warden_ready: None,
            pool: Some(PoolTracker::new()),
        }
    }

    pub fn start_cloud_provider_auth(&mut self, provider: CloudProviderId) {
        let spec = provider_auth_spec(provider);
        match spec.auth_kind {
            ProviderAuthKind::OAuthPkce => {
                if let Some(tx) = self.dispatch_tx.clone() {
                    let (_tid, cancel) = self.allocate_turn_token();
                    let _ = tx.send(BackendDispatch::StartOpenRouterPkce { cancel });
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
                    let _ = tx.send(BackendDispatch::DetectWranglerAccountId);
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
                let plan = ColabBootstrapPlan::detect();
                if plan.has_colab {
                    let (bin, args) = colab_auth_command();
                    let args_vec: Vec<String> = args.into_iter().map(String::from).collect();
                    self.spawn_playground("colab", bin, args_vec);
                } else if let Some(tx) = self.dispatch_tx.clone() {
                    let (_tid, cancel) = self.allocate_turn_token();
                    let _ = tx.send(BackendDispatch::BootstrapColabCli { cancel });
                    self.state.status_toast = Some(format!(
                        "Installing google-colab-cli via `{}`...",
                        plan.install_cmd.0
                    ));
                } else {
                    self.state.status_toast = Some(format!(
                        "Install Colab CLI: `{} {}` then `colab login`",
                        plan.install_cmd.0,
                        plan.install_cmd.1.join(" ")
                    ));
                }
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
        self.refresh_studio_assets();
    }

    pub fn filtered_studio_assets(&self) -> Vec<&StudioAsset> {
        self.state
            .studio_assets
            .iter()
            .filter(|a| self.studio_asset_filter.matches_kind(&a.kind))
            .collect()
    }

    /// Bot handles whose own `direct:<handle>` thread is currently running a turn.
    pub fn running_bot_handles(&self) -> std::collections::HashSet<String> {
        self.thread_runs
            .keys()
            .filter_map(|t| t.strip_prefix("direct:").map(str::to_string))
            .collect()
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

    /// Sample real RSS/PSS of running CLI process trees (called from the existing busy tick only).
    pub fn sample_pool_rss(&mut self) -> bool {
        let Some(pool) = self.pool.as_mut() else {
            return false;
        };
        let changed = pool.sample_rss();
        pool.apply_to_bots(&mut self.state.bots);
        changed
    }

    pub fn record_turn_pid(&mut self, thread_id: &str, pid: u32) {
        if let (Some(pool), Some(handle)) = (self.pool.as_mut(), thread_id.strip_prefix("direct:"))
        {
            pool.set_pid(handle, pid);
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

    pub fn is_busy(&self) -> bool {
        self.active_turns > 0 || !self.thread_runs.is_empty()
    }

    pub fn is_bot_working(&self, handle: &str) -> bool {
        self.thread_runs.contains_key(&format!("direct:{handle}"))
    }

    pub fn is_bot_unread(&self, handle: &str) -> bool {
        self.unread_threads.contains(&format!("direct:{handle}"))
    }

    pub fn active_run_summary(&self) -> (String, f32) {
        let current_tid = match &self.state.screen {
            Screen::DirectChat { bot_handle } => Some(format!("direct:{bot_handle}")),
            Screen::TeamChat => Some("team".to_string()),
            _ => None,
        };
        if let Some(tid) = current_tid
            && let Some(run) = self.thread_runs.get(&tid)
        {
            return (
                run.runtime_label.clone(),
                run.started_at.elapsed().as_secs_f32(),
            );
        }
        if let Some(run) = self.thread_runs.values().next() {
            let count = self.thread_runs.len();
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
        self.load_direct_history(handle);
        self.state.screen = Screen::DirectChat {
            bot_handle: handle.to_string(),
        };
        self.focus = FocusPane::Composer;
        self.auto_follow = true;
        self.main_scroll = 0;
    }

    /// Thread id of the chat currently focused in the main pane.
    pub fn focused_thread_id(&self) -> Option<String> {
        match &self.state.screen {
            Screen::DirectChat { bot_handle } => Some(format!("direct:{bot_handle}")),
            Screen::TeamChat => Some("team".to_string()),
            _ => None,
        }
    }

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
        self.spinner_tick = self.spinner_tick.wrapping_add(1);
        for run in self.thread_runs.values_mut() {
            run.spinner_tick = run.spinner_tick.wrapping_add(1);
        }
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
        if let Some(proj) = self.state.projects.first_mut() {
            proj.active_bots = self.state.bots.len();
        }
        if self.state.bots.len() < before {
            if matches!(&self.state.screen, Screen::DirectChat { bot_handle } if bot_handle == &handle)
            {
                self.state.direct_messages.clear();
                self.state.screen = Screen::Entry;
            }
            if self.store.is_some() && self.state.bots.is_empty() {
                self.first_run_setup = true;
            }
            self.state.status_toast = Some(format!("Deleted bot {handle} from quel.db"));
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
        self.slash_popup_open = false;
        self.slash_selected = 0;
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
        match self
            .pty_manager
            .spawn_session(title_str.clone(), bin, &args, Some(&cwd), rows, cols)
        {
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

    /// Drop the decoded keyframe preview whenever leaving `/dev-studio` so idle RAM stays `<50 MiB`.
    pub fn evict_studio_preview_if_needed(&self) {
        if self.state.screen != Screen::DevStudio {
            *self.studio_preview_cache.borrow_mut() = None;
        }
    }

    /// Lazily load or reuse the single cached 960x540 keyframe for the selected studio asset.
    pub fn ensure_studio_preview_loaded(&self, path: &std::path::Path) {
        let needs_load = self
            .studio_preview_cache
            .borrow()
            .as_ref()
            .is_none_or(|c| c.source_path != path);
        if needs_load {
            *self.studio_preview_cache.borrow_mut() = StudioPreviewCache::load_capped(path);
        }
    }

    pub fn refresh_studio_assets(&mut self) {
        let project_dir = self.active_project_dir();
        let disk_assets = scan_local_media_assets(&project_dir);
        if self.store.is_some() || !disk_assets.is_empty() {
            self.state.studio_assets = disk_assets;
            if self.state.selected_studio_asset >= self.state.studio_assets.len() {
                self.state.selected_studio_asset = 0;
            }
        }
    }

    /// Guarantee a newly generated image/video is immediately visible and selected in `/dev-studio`
    /// even if the user switched active projects while generation ran in the background.
    pub fn register_generated_studio_asset(&mut self, path: &str, model: &str, bytes: usize) {
        self.refresh_studio_assets();
        let target = std::path::PathBuf::from(path);
        let target_canon = std::fs::canonicalize(&target).unwrap_or_else(|_| target.clone());
        let existing_idx = self.state.studio_assets.iter().position(|a| {
            a.resolved_path().is_some_and(|p| {
                let pb = std::path::PathBuf::from(p);
                pb == target || std::fs::canonicalize(&pb).ok().as_ref() == Some(&target_canon)
            })
        });
        if let Some(idx) = existing_idx {
            self.state.selected_studio_asset = idx;
            return;
        }
        let kb = (bytes as f64) / 1024.0;
        let fname = target
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "generated.png".into());
        let ext = target
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("PNG")
            .to_uppercase();
        self.state.studio_assets.insert(
            0,
            StudioAsset {
                id: format!("M-{:02}", self.state.studio_assets.len() + 1),
                title: fname,
                kind: format!("{ext} · {model} ({kb:.1} KiB)"),
                resolution: if matches!(ext.as_str(), "MP4" | "WEBM" | "MOV") {
                    "Video".into()
                } else {
                    "Image".into()
                },
                protocol: format!("Press [o] -> open {path}"),
                preview_art: vec![
                    "┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓".into(),
                    format!("┃  [{}] {:<31}┃", ext, model.chars().take(31).collect::<String>()),
                    format!("┃  Size: {:<8.1} KiB                  ┃", kb),
                    "┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛".into(),
                ],
                metadata: format!("Saved to {path}"),
                path: Some(target),
            },
        );
        self.state.selected_studio_asset = 0;
        *self.studio_preview_cache.borrow_mut() = None;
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
    fn slash_command_navigation_and_wizard_spawn() {
        let mut app = App::new();
        app.execute_slash_command("/create-bot @growth");
        assert!(app.wizard.is_some());
        let w = app.wizard.as_ref().unwrap();
        assert_eq!(w.handle, "@growth");
        assert_eq!(w.role(), BotRole::GrowthBot);

        // Advance through wizard steps and confirm spawn
        let before = app.state.bots.len();
        app.wizard.as_mut().unwrap().step = 6;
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
        let (_turn_id, token) = app.allocate_turn_token();
        app.active_turns = 1;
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
        app.execute_slash_command("/connect");
        assert_eq!(app.focus, FocusPane::Main);
        assert_eq!(app.state.screen, Screen::Connect);

        // Press 2 -> VPS tab, then a/b/c switch Path A / B / C cleanly
        app.handle_key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE));
        assert_eq!(app.connect.tab, ConnectTab::VpsQuelBox);
        app.handle_key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE));
        assert_eq!(app.connect.vps_mode, 1);
        app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE));
        assert_eq!(app.connect.vps_mode, 2);
        app.handle_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
        assert_eq!(app.connect.vps_mode, 0);

        // Press 3 -> MCP Marketplace, Down/Up move cursor
        app.handle_key(KeyEvent::new(KeyCode::Char('3'), KeyModifiers::NONE));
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
    }

    #[test]
    fn dev_studio_five_stage_pipeline_aspect_toggle_and_asset_path_separation() {
        let mut app = App::new();
        app.execute_slash_command("/dev-studio");
        assert_eq!(app.studio_tab, DevStudioTab::Render);

        // Switch through all 5 stages: [1]Brief [2]Bible [3]Storyboard [4]Render [5]Publish
        app.handle_key(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE));
        assert_eq!(app.studio_tab, DevStudioTab::Brief);
        app.handle_key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE));
        assert_eq!(app.studio_tab, DevStudioTab::Bible);
        app.handle_key(KeyEvent::new(KeyCode::Char('3'), KeyModifiers::NONE));
        assert_eq!(app.studio_tab, DevStudioTab::Storyboard);
        app.handle_key(KeyEvent::new(KeyCode::Char('4'), KeyModifiers::NONE));
        assert_eq!(app.studio_tab, DevStudioTab::Render);
        app.handle_key(KeyEvent::new(KeyCode::Char('5'), KeyModifiers::NONE));
        assert_eq!(app.studio_tab, DevStudioTab::Publish);

        // Navigate provider list in Tab 5 (Publish / Keys)
        app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(
            CLOUD_PROVIDER_SPECS[app.studio_key_cursor].id,
            CloudProviderId::AgnesAi
        );

        // Agnes AI image models map cleanly to CloudProviderId::AgnesAi
        assert_eq!(
            cloud_provider_for_image_provider(ImageGenProvider::AgnesImage21Flash),
            Some(CloudProviderId::AgnesAi)
        );
        assert_eq!(
            cloud_provider_for_image_provider(ImageGenProvider::AgnesImage20Flash),
            Some(CloudProviderId::AgnesAi)
        );

        // Toggle 16:9 <-> 9:16 aspect ratio with `a`
        assert!(!app.studio_aspect_9x16);
        app.handle_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
        assert!(app.studio_aspect_9x16);

        // Queue drip with `d`
        let drafts_before = app.state.publish_slots.len();
        app.handle_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
        assert_eq!(app.state.publish_slots.len(), drafts_before + 1);

        // Asset `path` is stored separately from `"Saved to ..."` metadata so `[o]` resolves cleanly
        let asset = StudioAsset {
            id: "IMG-99".into(),
            title: "Hero".into(),
            kind: "imagegen (Local SVG $0)".into(),
            resolution: "1280x720".into(),
            protocol: "SVG".into(),
            preview_art: vec![],
            metadata: "Saved to .quel/media/images/hero.svg".into(),
            path: Some(std::path::PathBuf::from(".quel/media/images/hero.svg")),
        };
        assert_eq!(
            asset.resolved_path().as_deref(),
            Some(".quel/media/images/hero.svg")
        );

        // Pressing `k` with keyless provider switches to Publish/Keys tab
        app.studio_tab = DevStudioTab::Render;
        app.studio_image_provider = ImageGenProvider::PollinationsFluxFree;
        app.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::NONE));
        assert_eq!(app.studio_tab, DevStudioTab::Publish);

        // Registering a newly generated image always adds & selects it in /dev-studio (no duplicates)
        app.register_generated_studio_asset(
            "/tmp/quel-generated-hero.png",
            "gemini-nano-banana-3",
            42_000,
        );
        assert_eq!(app.state.selected_studio_asset, 0);
        assert_eq!(
            app.state.studio_assets[0].resolved_path().as_deref(),
            Some("/tmp/quel-generated-hero.png")
        );
        let count_after_first = app.state.studio_assets.len();
        app.register_generated_studio_asset(
            "/tmp/quel-generated-hero.png",
            "gemini-nano-banana-3",
            42_000,
        );
        assert_eq!(app.state.studio_assets.len(), count_after_first);
    }

    #[test]
    fn selecting_project_routes_chat_turn_cwd_and_context_to_chosen_project() {
        let tmp = std::env::temp_dir().join("quel-test-axiom-project");
        let _ = std::fs::create_dir_all(&tmp);
        let _ = std::fs::write(tmp.join("README.md"), "# Axiom\nAutonomous browser engine");

        let (tx, mut rx) = mpsc::unbounded_channel();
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

        // Default mode is `approve-edits` -> pops interactive Approval Modal first
        app.send_chat_message("scan this project and create a video".into());
        assert!(app.pending_exec_approval.is_some());
        assert!(rx.try_recv().is_err());

        // Press `y` (Allow Once) -> dispatches ChatTurn with cwd = axiom & Auto permission
        app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(app.pending_exec_approval.is_none());

        let dispatched = rx
            .try_recv()
            .expect("should dispatch ChatTurn after approval");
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
                assert_eq!(permission_mode, PermissionMode::Auto);
                assert!(system_prompt.contains("Project Name: axiom"));
                assert!(system_prompt.contains("Autonomous browser engine"));
            }
            other => panic!("expected ChatTurn, got {other:?}"),
        }

        // Alt+P cycles permission modes cleanly
        app.permission_mode = PermissionMode::Plan;
        app.handle_key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::ALT));
        assert_eq!(app.permission_mode, PermissionMode::ApproveEdits);
        app.execute_slash_command("/mode full");
        assert_eq!(app.permission_mode, PermissionMode::Full);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn create_bot_modal_accepts_paste_in_identity_and_rules_steps() {
        let mut app = App::new();
        app.open_wizard(Some("@imagegen"));

        // Step 2 (Identity): paste into name, handle, worktree
        app.wizard.as_mut().unwrap().step = 1;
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

        // Step 3 (Rules): Ctrl+U clears starter text, then multi-line paste preserves newlines
        app.wizard.as_mut().unwrap().step = 2;
        app.handle_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert!(app.wizard.as_ref().unwrap().instructions.is_empty());
        app.handle_paste("Line 1 rule\nLine 2 rule");
        assert_eq!(
            app.wizard.as_ref().unwrap().instructions,
            "Line 1 rule\nLine 2 rule"
        );
    }

    #[test]
    fn bot_brain_persists_across_switch_and_update_synced_models_never_overwrites() {
        let store = QuelStore::open_in_memory().unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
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
        let (tx2, _rx2) = mpsc::unbounded_channel();
        let restarted = App::new_live(store, tx2);
        assert_eq!(restarted.active_bot.as_deref(), Some("@marketing"));
        assert_eq!(restarted.active_provider, "gemini");
        assert_eq!(restarted.active_model, "gemini-2.5-flash");
        assert_eq!(restarted.active_effort, "medium");
    }

    #[test]
    fn thinking_and_tool_calls_persist_after_finish_stream_turn() {
        let store = QuelStore::open_in_memory().unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut app = App::new_live(store.clone(), tx);
        app.state.screen = Screen::DirectChat {
            bot_handle: "@builder".into(),
        };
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
            tid.into(),
            ThreadRunState::new("claude/sonnet".into(), None, false),
        );
        app.active_turns = 1;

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
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = App::new_live(store, tx);
        app.permission_mode = PermissionMode::Auto;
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
        app.thread_runs.insert(
            "direct:@bot1".into(),
            ThreadRunState::new("claude/sonnet".into(), None, false),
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
        assert_eq!(app.thread_runs["direct:@bot1"].tool_calls.len(), 1);
        assert_eq!(
            app.thread_runs["direct:@bot1"].tool_calls[0].name,
            "repospine"
        );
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
    fn live_app_two_bots() -> (App, mpsc::UnboundedReceiver<BackendDispatch>) {
        let (tx, rx) = mpsc::unbounded_channel();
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
        app.thread_runs.insert(
            thread.into(),
            ThreadRunState::new("claude/default".into(), None, false)
                .bind_turn(turn_id, tok.clone()),
        );
        app.active_turns += 1;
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
        assert_eq!(app.active_turns, 2);

        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

        assert!(tok1.is_cancelled());
        assert!(!tok2.is_cancelled(), "background bot must keep running");
        assert!(matches!(
            rx.try_recv().unwrap(),
            BackendDispatch::CancelTurn { thread_id } if thread_id == "direct:@bot1"
        ));
        assert!(!app.thread_runs.contains_key("direct:@bot1"));
        assert!(app.thread_runs.contains_key("direct:@bot2"));
        assert_eq!(app.active_turns, 1);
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
        assert_eq!(app.active_turns, 0);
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
        assert_eq!(app.active_turns, 0);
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
        assert_eq!(app.active_turns, 0);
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
        assert_eq!(app.active_turns, 0);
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
        assert_eq!(app.active_turns, 0);
        assert!(!app.is_busy());
    }

    #[test]
    fn chat_turn_carries_worktree_and_per_bot_warden_policy() {
        let tmp = std::env::temp_dir().join(format!("quel-wt-{}", uuid_like()));
        std::fs::create_dir_all(&tmp).unwrap();
        let (mut app, mut rx) = live_app_two_bots();
        app.permission_mode = PermissionMode::Auto;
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
    fn finish_stream_turn_extracts_quel_image_gen_and_dispatches_engineered_prompt() {
        let mut app = App::new_demo();
        let (tx, mut rx) = mpsc::unbounded_channel::<BackendDispatch>();
        app.dispatch_tx = Some(tx);
        app.open_direct_chat("@builder");
        let tid = "direct:@builder";

        // Seed assistant placeholder and active run
        app.push_message_to_thread(
            tid,
            ChatMessage {
                sender: "Builder".into(),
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
        app.active_turns = 1;
        app.thread_runs
            .insert(tid.into(), ThreadRunState::new("claude/sonnet".into(), None, false));

        let reply = "Checked studio-bible.json and locked the palette.\n\n\
<quel_image_gen>\n\
{\n\
  \"image_type\": \"x_launch_card\",\n\
  \"aspect_ratio\": \"16:9\",\n\
  \"rationale\": \"Editorial dark slate hero with amber accent\",\n\
  \"prompt\": \"Studio-lit dark slate launch card with crisp amber accents and Swiss grid\"\n\
}\n\
</quel_image_gen>";

        app.finish_stream_turn(tid, reply.into(), "claude/sonnet");

        // Displayed prose must strip XML tags and show image_type + rationale
        let last_msg = app.state.direct_messages.last().expect("bot message");
        assert!(!last_msg.body.contains("<quel_image_gen>"));
        assert!(!last_msg.body.contains("</quel_image_gen>"));
        assert!(last_msg.body.contains("x_launch_card"));
        assert!(last_msg.body.contains("Editorial dark slate hero with amber accent"));
        assert!(
            last_msg
                .tool_calls
                .iter()
                .any(|tc| tc.name == "generate_image" && tc.summary.contains("x_launch_card"))
        );

        // Live tool showcase for the dispatched imagegen run must record ToolStarted("generate_image", ...)
        let run = app.thread_runs.get(tid).expect("imagegen run active");
        assert!(
            run.tool_calls
                .iter()
                .any(|tc| tc.name == "generate_image" && tc.ok.is_none())
        );

        // Dispatched BackendDispatch::GenerateImage must use the bot's engineered prompt
        let dispatched = rx.try_recv().expect("dispatched GenerateImage");
        match dispatched {
            BackendDispatch::GenerateImage {
                thread_id, prompt, ..
            } => {
                assert_eq!(thread_id, tid);
                assert_eq!(
                    prompt,
                    "Studio-lit dark slate launch card with crisp amber accents and Swiss grid"
                );
            }
            other => panic!("expected GenerateImage, got {other:?}"),
        }
    }

    #[test]
    fn imagegen_routes_through_llm_while_raw_img_bypasses_directly() {
        let mut app = App::new_demo();
        let (tx, mut rx) = mpsc::unbounded_channel::<BackendDispatch>();
        app.dispatch_tx = Some(tx);
        app.open_direct_chat("@builder");
        app.permission_mode = PermissionMode::Full;

        // `/imagegen <idea>` must NOT short-circuit to GenerateImage; it routes to ChatTurn (LLM)
        app.execute_slash_command("/imagegen launch hero for quel");
        let first = rx.try_recv().expect("expected ChatTurn dispatch");
        assert!(
            matches!(first, BackendDispatch::ChatTurn { .. }),
            "expected /imagegen to route through ChatTurn, got {first:?}"
        );

        // `/raw-img <prompt>` explicitly dispatches GenerateImage with the raw prompt
        app.execute_slash_command("/raw-img minimalist amber cube on black");
        let second = rx.try_recv().expect("expected GenerateImage dispatch");
        match second {
            BackendDispatch::GenerateImage { prompt, .. } => {
                assert_eq!(prompt, "minimalist amber cube on black");
            }
            other => panic!("expected GenerateImage for /raw-img, got {other:?}"),
        }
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
