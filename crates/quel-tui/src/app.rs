use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use quel_core::*;
use quel_mux::Osc7501State;
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub enum BackendDispatch {
    ChatTurn {
        thread_id: String,
        bot_handle: String,
        runtime: String,
        model: String,
        effort: String,
        system_prompt: String,
        user_prompt: String,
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
        thread_id: String,
        prompt: String,
        provider: ImageGenProvider,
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

    // Active chat bot / provider / model / effort controls (shown in right-bottom of Chat Bar)
    pub active_bot: Option<String>,
    pub active_provider: String,
    pub active_model: String,
    pub active_effort: String,
    pub synced_models: std::collections::HashMap<String, Vec<String>>,
    pub sidebar_open: bool,

    // Interactive TTY handoff (e.g. `freebuff` running in its own native terminal)
    pub pending_tty_handoff: Option<(String, Vec<String>)>,

    // Modals & split pane
    pub help_open: bool,
    pub wizard: Option<CreateBotWizard>,
    pub skill_wizard: Option<CreateSkillWizard>,
    pub schedule_wizard: Option<ScheduleWizard>,
    pub mcp_connect_modal: Option<McpConnectModal>,
    pub folder_picker: Option<FolderPickerState>,
    pub connect: ConnectState,
    pub lessons: Vec<Qlesson>,
    pub lesson_domain_idx: usize,
    pub studio_image_provider: ImageGenProvider,
    pub studio_video_provider: VideoGenProvider,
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

    // Running / Thinking animation state (ONLY ticks while active_turns > 0 -> 0.0% idle CPU)
    pub active_turns: usize,
    pub spinner_tick: usize,
    pub active_runtime_label: Option<String>,
    pub turn_started_at: Option<std::time::Instant>,

    // Phase 9: Live tool-call stream, native text-select toggle (Ctrl+M) & OSC 52 clipboard copy
    pub live_tool_events: Vec<(String, String, Option<bool>)>,
    pub mouse_capture_enabled: bool,
    pub pending_mouse_capture_toggle: Option<bool>,
    pub pending_clipboard_copy: Option<String>,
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
            active_bot: Some("@builder".into()),
            active_provider: "claude".into(),
            active_model: "claude-sonnet-4-6".into(),
            active_effort: "high".into(),
            synced_models: std::collections::HashMap::new(),
            sidebar_open: true,
            pending_tty_handoff: None,
            help_open: false,
            wizard: None,
            skill_wizard: None,
            schedule_wizard: None,
            mcp_connect_modal: None,
            folder_picker: None,
            connect: ConnectState::default(),
            lessons: starter_lessons(),
            lesson_domain_idx: 0,
            studio_image_provider: ImageGenProvider::PollinationsFluxFree,
            studio_video_provider: VideoGenProvider::HyperFrames,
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
            active_runtime_label: None,
            turn_started_at: None,
            live_tool_events: Vec::new(),
            mouse_capture_enabled: true,
            pending_mouse_capture_toggle: None,
            pending_clipboard_copy: None,
        }
    }

    pub fn new_live(
        store: QuelStore,
        dispatch_tx: mpsc::UnboundedSender<BackendDispatch>,
    ) -> Self {
        let mut state = QuelState::empty_live();
        state.runtimes = probe_local_runtimes();
        state.providers = build_live_providers(&state.runtimes);
        state.skills = scan_local_skills();
        let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
        state.studio_assets = scan_local_media_assets(&cwd);
        let saved_mcp_ids = store.list_enabled_mcp_ids().unwrap_or_default();
        let mut default_connect = ConnectState::default();
        default_connect.connected_mcps = saved_mcp_ids.clone();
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
            "First run: Press [1] Quick-Create @builder, [2] /create-bot Wizard, or [r] Rescan".into()
        } else {
            format!(
                "Live mode · {} · {} bots · /create-bot to add",
                store.db_path().display(),
                state.bots.len()
            )
        });

        let initial_bot = state.bots.first().map(|b| b.handle.clone());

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
            active_bot: initial_bot,
            active_provider: default_provider.clone(),
            active_model: default_model,
            active_effort: "high".into(),
            synced_models: std::collections::HashMap::new(),
            sidebar_open: true,
            pending_tty_handoff: None,
            help_open: false,
            wizard: None,
            skill_wizard: None,
            schedule_wizard: None,
            mcp_connect_modal: None,
            folder_picker: None,
            connect: default_connect,
            lessons: starter_lessons(),
            lesson_domain_idx: 0,
            studio_image_provider: ImageGenProvider::PollinationsFluxFree,
            studio_video_provider: VideoGenProvider::HyperFrames,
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
            active_runtime_label: None,
            turn_started_at: None,
            live_tool_events: Vec::new(),
            mouse_capture_enabled: true,
            pending_mouse_capture_toggle: None,
            pending_clipboard_copy: None,
        }
    }

    pub fn is_busy(&self) -> bool {
        self.active_turns > 0
    }

    pub fn advance_spinner(&mut self) {
        self.spinner_tick = self.spinner_tick.wrapping_add(1);
    }

    pub fn spinner_glyph(&self) -> &'static str {
        const FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
        FRAMES[self.spinner_tick % FRAMES.len()]
    }

    pub fn elapsed_secs(&self) -> f32 {
        self.turn_started_at
            .map(|t| t.elapsed().as_secs_f32())
            .unwrap_or(0.0)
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
            if matches!(&self.state.screen, Screen::DirectChat { bot_handle } if bot_handle == &handle) {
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

    fn quick_create_first_bot(&mut self) {
        let runtime = self.preferred_detected_runtime();
        let pool = if runtime.contains("ollama") {
            PoolState::Tier1
        } else {
            PoolState::Hot
        };
        let worktree = self
            .state
            .projects
            .first()
            .map(|p| p.path.clone())
            .unwrap_or_else(|| ".".into());
        let bot = Bot {
            name: "Builder".into(),
            handle: "@builder".into(),
            role: BotRole::CodingBuilder,
            pool,
            runtime: runtime.clone(),
            worktree: worktree.clone(),
            rss_mib: 0.0,
            status_text: format!("Ready ({runtime})"),
            instructions: BotRole::CodingBuilder.default_rules().into(),
            powers: BotPowers::default(),
        };
        let yaml = CreateBotWizard::new(Some("@builder")).generate_warden_yaml();
        if let Some(store) = &self.store {
            let _ = store.save_bot(&bot, &yaml);
        }
        self.state.bots.push(bot);
        if let Some(proj) = self.state.projects.first_mut() {
            proj.active_bots = self.state.bots.len();
        }
        self.first_run_setup = false;
        self.load_direct_history("@builder");
        self.state.screen = Screen::DirectChat {
            bot_handle: "@builder".into(),
        };
        self.focus = FocusPane::Composer;
        self.state.status_toast = Some(format!(
            "Created @builder ({runtime}) in quel.db · Type your first prompt below!"
        ));
    }

    fn load_direct_history(&mut self, handle: &str) {
        if let Some(store) = &self.store {
            let tid = format!("dm:{handle}");
            self.state.direct_messages = store.list_messages(&tid, 100).unwrap_or_default();
        }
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

        nodes
    }

    pub fn open_wizard(&mut self, prefill: Option<&str>) {
        let runtimes: Vec<String> = self
            .state
            .runtimes
            .iter()
            .filter(|r| r.detected)
            .map(|r| r.name.clone())
            .collect();
        let skills: Vec<String> = self.state.skills.iter().map(|s| s.name.clone()).collect();
        self.wizard = Some(CreateBotWizard::new_with_catalog(prefill, runtimes, skills));
    }

    pub fn active_popup_options(&self) -> Vec<PopupOption> {
        let text = self.composer_text();
        let last_tok = text.split_whitespace().last().unwrap_or("");
        match self.popup_kind {
            ComposerPopupKind::Slash => self
                .filtered_slash_commands()
                .into_iter()
                .map(|c| PopupOption {
                    value: c.name.to_string(),
                    hint: format!("{} {}", c.args_hint, c.description),
                })
                .collect(),
            ComposerPopupKind::AtTrigger => {
                let needle = last_tok.trim_start_matches('@').to_lowercase();
                let mut items = vec![
                    PopupOption {
                        value: "@provider".into(),
                        hint: format!("Switch AI provider (current: {})", self.active_provider),
                    },
                    PopupOption {
                        value: "@model".into(),
                        hint: format!("Switch model (current: {})", self.active_model),
                    },
                    PopupOption {
                        value: "@effort".into(),
                        hint: format!("Switch reasoning effort (current: {})", self.active_effort),
                    },
                ];
                for bot in &self.state.bots {
                    items.push(PopupOption {
                        value: bot.handle.clone(),
                        hint: format!("Mention bot ({})", bot.runtime),
                    });
                }
                items
                    .into_iter()
                    .filter(|i| {
                        needle.is_empty()
                            || i.value.trim_start_matches('@').to_lowercase().contains(&needle)
                    })
                    .collect()
            }
            ComposerPopupKind::Skill => {
                let needle = last_tok.trim_start_matches('$').to_lowercase();
                self.state
                    .skills
                    .iter()
                    .filter(|s| {
                        needle.is_empty()
                            || s.name.to_lowercase().contains(&needle)
                            || s.description.to_lowercase().contains(&needle)
                    })
                    .take(12)
                    .map(|s| PopupOption {
                        value: format!("${}", s.name),
                        hint: s.description.clone(),
                    })
                    .collect()
            }
            ComposerPopupKind::Provider => {
                let mut items: Vec<PopupOption> = self
                    .state
                    .providers
                    .iter()
                    .map(|p| PopupOption {
                        value: p.name.clone(),
                        hint: format!("{} · {}", p.storage, p.default_model),
                    })
                    .collect();
                if items.is_empty() {
                    for p in ["claude", "codex", "gemini", "devin", "kiro", "agy", "opencode", "ollama"] {
                        items.push(PopupOption {
                            value: p.into(),
                            hint: "Provider".into(),
                        });
                    }
                }
                items
            }
            ComposerPopupKind::Model => {
                let key = canonical_provider_key(&self.active_provider);
                let (list, is_live): (Vec<String>, bool) = match self.synced_models.get(&key) {
                    Some(v) if !v.is_empty() => (v.clone(), true),
                    _ => (
                        models_for_provider(&self.active_provider)
                            .into_iter()
                            .map(|s| s.to_string())
                            .collect(),
                        false,
                    ),
                };
                list.into_iter()
                    .map(|m| PopupOption {
                        value: m,
                        hint: if is_live {
                            format!("{} (live synced)", self.active_provider)
                        } else {
                            format!("{} (syncing...)", self.active_provider)
                        },
                    })
                    .collect()
            }
            ComposerPopupKind::Effort => ["low", "medium", "high", "max"]
                .into_iter()
                .map(|e| PopupOption {
                    value: e.to_string(),
                    hint: match e {
                        "low" => "Fastest, minimal reasoning".into(),
                        "medium" => "Balanced speed & depth".into(),
                        "high" => "Deep reasoning & verification".into(),
                        _ => "Maximum thoroughness".into(),
                    },
                })
                .collect(),
        }
    }

    pub fn filtered_slash_commands(&self) -> Vec<&'static SlashCommand> {
        let text = self.composer_text();
        let first_token = text.split_whitespace().next().unwrap_or("");
        filter_commands(first_token)
    }

    pub fn scroll_chat_up(&mut self, lines: u16) {
        if !matches!(self.state.screen, Screen::TeamChat | Screen::DirectChat { .. }) {
            return;
        }
        if self.auto_follow {
            let max_s = self.last_max_scroll.get();
            self.main_scroll = max_s.saturating_sub(lines);
            self.auto_follow = false;
        } else {
            self.main_scroll = self.main_scroll.saturating_sub(lines);
        }
    }

    pub fn scroll_chat_down(&mut self, lines: u16) {
        if !matches!(self.state.screen, Screen::TeamChat | Screen::DirectChat { .. }) {
            return;
        }
        let max_s = self.last_max_scroll.get();
        if self.auto_follow {
            self.main_scroll = max_s;
            return;
        }
        let next = self.main_scroll.saturating_add(lines);
        if next >= max_s {
            self.main_scroll = max_s;
            self.auto_follow = true;
        } else {
            self.main_scroll = next;
        }
    }

    pub fn handle_paste(&mut self, pasted: &str) {
        if self.help_open
            || self.folder_picker.is_some()
            || self.mcp_connect_modal.is_some()
            || self.skill_wizard.is_some()
            || self.schedule_wizard.is_some()
            || self.wizard.is_some()
        {
            return;
        }
        let normalized = pasted.replace("\r\n", "\n").replace('\r', "\n");
        if normalized.is_empty() {
            return;
        }
        self.focus = FocusPane::Composer;
        let parts: Vec<&str> = normalized.split('\n').collect();
        for (idx, part) in parts.iter().enumerate() {
            if idx > 0 {
                self.composer_lines.push(String::new());
                self.composer_row += 1;
            }
            if let Some(line) = self.composer_lines.get_mut(self.composer_row) {
                line.push_str(part);
            }
        }
        self.sync_slash_popup();
    }

    pub fn handle_mouse_click(&mut self, col: u16, row: u16) -> bool {
        let hit = |rect_opt: Option<ratatui::layout::Rect>| -> bool {
            rect_opt.is_some_and(|r| {
                col >= r.x && col < r.x.saturating_add(r.width) && row >= r.y && row < r.y.saturating_add(r.height)
            })
        };

        // 1. Folder Picker clicks (highest modal precedence)
        if self.folder_picker.is_some() {
            if hit(self.btn_folder_choose.get()) {
                self.confirm_folder_picker_selection();
                return true;
            }
            if let Some(list_r) = self.folder_list_rect.get() {
                if hit(Some(list_r)) {
                    let clicked_row = (row - list_r.y) as usize;
                    if let Some(fp) = &mut self.folder_picker {
                        let visible_h = list_r.height.saturating_sub(1) as usize;
                        let start = fp.cursor.saturating_sub(visible_h.saturating_sub(3));
                        let target_idx = start + clicked_row;
                        if target_idx < fp.entries.len() {
                            if fp.cursor == target_idx {
                                fp.enter_selected();
                            } else {
                                fp.cursor = target_idx;
                            }
                            return true;
                        }
                    }
                }
            }
            return false;
        }

        // 2. /create-bot Step 2 clickable `[ + Browse ]` button
        if let Some(w) = &mut self.wizard {
            if w.step == 1 && hit(self.btn_wizard_browse.get()) {
                w.field_focus = 2;
                let start = std::path::PathBuf::from(&w.worktree);
                self.folder_picker = Some(FolderPickerState::open(
                    FolderPickerTarget::CreateBotWorktree,
                    start,
                ));
                return true;
            }
        }

        // 3. Sidebar clickable `[+]` Add Project button
        if self.sidebar_open && hit(self.btn_sidebar_add_project.get()) {
            let start = std::env::var_os("HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| std::path::PathBuf::from("."));
            self.folder_picker = Some(FolderPickerState::open(
                FolderPickerTarget::AddProject,
                start,
            ));
            return true;
        }

        // 4. Click-to-focus Composer, Sidebar, or Main stage
        if hit(self.composer_rect.get()) {
            self.focus = FocusPane::Composer;
            return true;
        }
        if self.sidebar_open && hit(self.sidebar_rect.get()) {
            self.focus = FocusPane::Sidebar;
            return true;
        }
        if hit(self.main_rect.get()) {
            self.focus = FocusPane::Main;
            return true;
        }

        false
    }

    fn confirm_folder_picker_selection(&mut self) {
        let Some(fp) = self.folder_picker.take() else {
            return;
        };
        let chosen = fp.current_dir.to_string_lossy().to_string();
        match fp.target {
            FolderPickerTarget::CreateBotWorktree => {
                if let Some(w) = &mut self.wizard {
                    w.worktree = chosen.clone();
                }
                self.state.status_toast = Some(format!("Selected worktree: {chosen}"));
            }
            FolderPickerTarget::AddProject => {
                let name = fp
                    .current_dir
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "project".into());
                if !self.state.projects.iter().any(|p| p.path == chosen) {
                    self.state.projects.push(Project {
                        name: name.clone(),
                        path: chosen.clone(),
                        branch: "main".into(),
                        active_bots: 0,
                    });
                }
                self.state.status_toast = Some(format!("Added project folder: {name} ({chosen})"));
            }
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        // Ignore key-release events emitted by Kitty/Ghostty/Alacritty/Windows terminals (fixes double-firing!)
        if key.kind == crossterm::event::KeyEventKind::Release {
            return;
        }
        // Prevent held Enter from double-submitting or skipping wizard steps
        if key.kind == crossterm::event::KeyEventKind::Repeat && key.code == KeyCode::Enter {
            return;
        }

        // Global quit
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.should_quit = true;
            return;
        }

        // Help modal takes precedence
        if self.help_open {
            match key.code {
                KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter => {
                    self.help_open = false;
                }
                _ => {}
            }
            return;
        }

        // /create-bot, /create-skill, /schedule, and [+] folder picker modals take precedence
        if self.folder_picker.is_some() {
            self.handle_folder_picker_key(key);
            return;
        }
        if self.mcp_connect_modal.is_some() {
            self.handle_mcp_connect_modal_key(key);
            return;
        }
        if self.skill_wizard.is_some() {
            self.handle_skill_wizard_key(key);
            return;
        }
        if self.schedule_wizard.is_some() {
            self.handle_schedule_wizard_key(key);
            return;
        }
        if self.wizard.is_some() {
            self.handle_wizard_key(key);
            return;
        }

        if key.code == KeyCode::F(2)
            || (key.modifiers.contains(KeyModifiers::ALT) && key.code == KeyCode::Char('m'))
        {
            self.mouse_capture_enabled = !self.mouse_capture_enabled;
            self.pending_mouse_capture_toggle = Some(self.mouse_capture_enabled);
            self.state.status_toast = Some(if self.mouse_capture_enabled {
                "Mouse Click Mode ON (F2 for Native Text Select & Copy)".into()
            } else {
                "Native Text Select Mode ON — drag to highlight & Ctrl+Shift+C to copy (F2 to restore clicks)".into()
            });
            return;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('b') {
            self.sidebar_open = !self.sidebar_open;
            if !self.sidebar_open && self.focus == FocusPane::Sidebar {
                self.focus = FocusPane::Composer;
            }
            return;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('p') {
            self.split_pty_open = !self.split_pty_open;
            self.state.status_toast = Some(if self.split_pty_open {
                "Split Live PTY pane opened (Ctrl+P to hide)".into()
            } else {
                "Split Live PTY pane hidden".into()
            });
            return;
        }

        // Global PageUp/PageDown scroll chat from ANY pane (even while typing in Composer)
        if key.code == KeyCode::PageUp {
            self.scroll_chat_up(8);
            return;
        }
        if key.code == KeyCode::PageDown {
            self.scroll_chat_down(8);
            return;
        }

        // Global Tab focus cycle (when slash popup is closed; skips hidden sidebar!)
        if key.code == KeyCode::Tab && !self.slash_popup_open {
            self.focus = match (self.focus, self.sidebar_open) {
                (FocusPane::Sidebar, _) => FocusPane::Main,
                (FocusPane::Main, _) => FocusPane::Composer,
                (FocusPane::Composer, true) => FocusPane::Sidebar,
                (FocusPane::Composer, false) => FocusPane::Main,
            };
            return;
        }
        if key.code == KeyCode::BackTab && !self.slash_popup_open {
            self.focus = match (self.focus, self.sidebar_open) {
                (FocusPane::Sidebar, _) => FocusPane::Composer,
                (FocusPane::Main, true) => FocusPane::Sidebar,
                (FocusPane::Main, false) => FocusPane::Composer,
                (FocusPane::Composer, _) => FocusPane::Main,
            };
            return;
        }

        // Global ? opens help when not typing text in composer
        if key.code == KeyCode::Char('?') && self.focus != FocusPane::Composer {
            self.help_open = true;
            return;
        }

        // Quick '/' jumps straight into composer from anywhere (always resets popup_kind to Slash!)
        if key.code == KeyCode::Char('/') && self.focus != FocusPane::Composer {
            self.focus = FocusPane::Composer;
            self.clear_composer();
            self.composer_lines[0].push('/');
            self.popup_kind = ComposerPopupKind::Slash;
            self.slash_popup_open = true;
            self.slash_selected = 0;
            return;
        }

        match self.focus {
            FocusPane::Sidebar => self.handle_sidebar_key(key),
            FocusPane::Main => self.handle_main_key(key),
            FocusPane::Composer => self.handle_composer_key(key),
        }
    }

    fn handle_sidebar_key(&mut self, key: KeyEvent) {
        let nodes = self.sidebar_nodes();
        if nodes.is_empty() {
            return;
        }
        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Up | KeyCode::Char('k') => {
                self.sidebar_cursor = self.sidebar_cursor.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.sidebar_cursor + 1 < nodes.len() {
                    self.sidebar_cursor += 1;
                }
            }
            KeyCode::Char('+') => {
                let start = std::env::var_os("HOME")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| std::path::PathBuf::from("."));
                self.folder_picker = Some(FolderPickerState::open(
                    FolderPickerTarget::AddProject,
                    start,
                ));
            }
            KeyCode::Char('x') | KeyCode::Delete => {
                if let Some(SidebarNode::Bot { handle, .. }) = nodes.get(self.sidebar_cursor).cloned() {
                    self.delete_bot_by_handle(&handle);
                }
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                if let Some(node) = nodes.get(self.sidebar_cursor).cloned() {
                    match node {
                        SidebarNode::Section { id, .. } => {
                            if let Some(pos) =
                                self.collapsed_sections.iter().position(|s| *s == id)
                            {
                                self.collapsed_sections.remove(pos);
                            } else {
                                self.collapsed_sections.push(id);
                            }
                        }
                        SidebarNode::Project { name } => {
                            self.state.screen = Screen::TeamChat;
                            self.focus = FocusPane::Composer;
                            self.auto_follow = true;
                            self.main_scroll = 0;
                            self.state.status_toast = Some(format!("Switched to project {name}"));
                        }
                        SidebarNode::Bot { handle, .. } => {
                            self.active_bot = Some(handle.clone());
                            self.load_direct_history(&handle);
                            self.state.screen = Screen::DirectChat {
                                bot_handle: handle.clone(),
                            };
                            self.focus = FocusPane::Composer;
                            self.auto_follow = true;
                            self.main_scroll = 0;
                            self.state.status_toast = Some(format!("Chatting with {handle}"));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_main_key(&mut self, key: KeyEvent) {
        if key.code == KeyCode::Char('q') {
            self.should_quit = true;
            return;
        }
        if matches!(key.code, KeyCode::Char('G') | KeyCode::End) {
            self.auto_follow = true;
        }

        // Screen-aware Up/Down/j/k navigation (no global double-mutation or unbounded cursor!)
        let is_up = matches!(key.code, KeyCode::Up | KeyCode::Char('k'));
        let is_down = matches!(key.code, KeyCode::Down | KeyCode::Char('j'));
        if is_up || is_down {
            match &self.state.screen {
                Screen::TeamChat | Screen::DirectChat { .. } => {
                    if is_up {
                        self.scroll_chat_up(2);
                    } else {
                        self.scroll_chat_down(2);
                    }
                    return;
                }
                Screen::Plugins => {
                    let max_i = self.state.plugins.len().saturating_sub(1);
                    self.list_cursor = if is_up {
                        self.list_cursor.saturating_sub(1)
                    } else {
                        (self.list_cursor + 1).min(max_i)
                    };
                    return;
                }
                Screen::Skills => {
                    let max_i = self.state.skills.len().saturating_sub(1);
                    self.list_cursor = if is_up {
                        self.list_cursor.saturating_sub(1)
                    } else {
                        (self.list_cursor + 1).min(max_i)
                    };
                    return;
                }
                Screen::Providers => {
                    let max_i = self.state.providers.len().saturating_sub(1);
                    self.list_cursor = if is_up {
                        self.list_cursor.saturating_sub(1)
                    } else {
                        (self.list_cursor + 1).min(max_i)
                    };
                    return;
                }
                Screen::Workflows => {
                    let max_i = self.state.workflows.len().saturating_sub(1);
                    self.list_cursor = if is_up {
                        self.list_cursor.saturating_sub(1)
                    } else {
                        (self.list_cursor + 1).min(max_i)
                    };
                    return;
                }
                Screen::Lessons => {
                    let domain = crate::ui::lessons::LESSON_DOMAINS
                        [self.lesson_domain_idx % crate::ui::lessons::LESSON_DOMAINS.len()];
                    let count = self
                        .lessons
                        .iter()
                        .filter(|l| domain == "All" || l.domain.eq_ignore_ascii_case(domain))
                        .count();
                    let max_i = count.saturating_sub(1);
                    self.list_cursor = if is_up {
                        self.list_cursor.saturating_sub(1)
                    } else {
                        (self.list_cursor + 1).min(max_i)
                    };
                    return;
                }
                Screen::Approve => {
                    let max_i = self.state.approvals.len().saturating_sub(1);
                    self.state.selected_approval = if is_up {
                        self.state.selected_approval.saturating_sub(1)
                    } else {
                        (self.state.selected_approval + 1).min(max_i)
                    };
                    return;
                }
                Screen::DevStudio => {
                    let max_i = self.state.studio_assets.len().saturating_sub(1);
                    self.state.selected_studio_asset = if is_up {
                        self.state.selected_studio_asset.saturating_sub(1)
                    } else {
                        (self.state.selected_studio_asset + 1).min(max_i)
                    };
                    return;
                }
                Screen::Connect => {
                    // Handled exclusively by handle_connect_key below
                }
                _ => {}
            }
        }

        match self.state.screen.clone() {
            Screen::Entry => match key.code {
                KeyCode::Char('1') if self.first_run_setup => self.quick_create_first_bot(),
                KeyCode::Char('2') if self.first_run_setup => {
                    self.open_wizard(Some("@builder"));
                }
                KeyCode::Char('r') => {
                    self.state.runtimes = probe_local_runtimes();
                    self.state.providers = build_live_providers(&self.state.runtimes);
                    self.state.skills = scan_local_skills();
                    let found = self.state.runtimes.iter().filter(|r| r.detected).count();
                    self.state.status_toast = Some(format!(
                        "Rescanned PC: {found} AI agents, {} skills detected",
                        self.state.skills.len()
                    ));
                }
                KeyCode::Char('s') if self.first_run_setup => {
                    self.first_run_setup = false;
                    self.focus = FocusPane::Composer;
                    self.state.status_toast = Some("Skipped first-run setup · Press / for commands".into());
                }
                _ => {}
            },
            Screen::TeamChat | Screen::Approve => match key.code {
                KeyCode::Char('y') => self.resolve_selected_approval(ApprovalStatus::Approved),
                KeyCode::Char('n') => self.resolve_selected_approval(ApprovalStatus::Rejected),
                KeyCode::Char('d') => {
                    self.state.screen = Screen::Approve;
                    self.state.status_toast = Some("Opened full diff & Warden inspector".into());
                }
                KeyCode::Right | KeyCode::Char('l') => {
                    if !self.state.approvals.is_empty() {
                        self.state.selected_approval =
                            (self.state.selected_approval + 1) % self.state.approvals.len();
                    }
                }
                KeyCode::Left | KeyCode::Char('h') => {
                    if !self.state.approvals.is_empty() {
                        self.state.selected_approval = if self.state.selected_approval == 0 {
                            self.state.approvals.len() - 1
                        } else {
                            self.state.selected_approval - 1
                        };
                    }
                }
                _ => {}
            },
            Screen::DirectChat { .. } => match key.code {
                KeyCode::Char('t') => {
                    for msg in &mut self.state.direct_messages {
                        if msg.thinking.is_some() {
                            msg.thinking_expanded = !msg.thinking_expanded;
                        }
                    }
                }
                KeyCode::Char('y') => {
                    if let Some(last) = self.state.direct_messages.iter().rev().find(|m| !m.is_user && !m.body.is_empty()) {
                        self.pending_clipboard_copy = Some(last.body.clone());
                        self.state.status_toast = Some("Copied last bot reply to clipboard (OSC 52 / wl-copy)".into());
                    }
                }
                KeyCode::Char('c') => {
                    if let Some(last) = self.state.direct_messages.iter().rev().find(|m| !m.is_user && !m.body.is_empty()) {
                        let code = extract_last_code_block(&last.body).unwrap_or_else(|| last.body.clone());
                        self.pending_clipboard_copy = Some(code);
                        self.state.status_toast = Some("Copied last code block to clipboard".into());
                    }
                }
                KeyCode::Char('1') | KeyCode::Char('2') | KeyCode::Char('3') => {
                    let idx = match key.code {
                        KeyCode::Char('1') => 0,
                        KeyCode::Char('2') => 1,
                        _ => 2,
                    };
                    for msg in &mut self.state.direct_messages {
                        if let Some(card) = &mut msg.ask_card {
                            if idx < card.options.len() {
                                card.selected = idx;
                                card.answered = Some(idx);
                                self.state.status_toast = Some(format!(
                                    "Answered {}: option [{}]",
                                    card.id,
                                    idx + 1
                                ));
                            }
                        }
                    }
                }
                _ => {}
            },
            Screen::Pty { .. } => match key.code {
                KeyCode::Left | KeyCode::Right | KeyCode::Char(' ') => {
                    if !self.state.pty_sessions.is_empty() {
                        self.active_pty_idx =
                            (self.active_pty_idx + 1) % self.state.pty_sessions.len();
                    }
                }
                _ => {}
            },
            Screen::Plugins => match key.code {
                KeyCode::Char('m') => {
                    self.connect.tab = ConnectTab::McpMarketplace;
                    self.state.screen = Screen::Connect;
                    self.state.status_toast = Some("Opened Curated MCP Marketplace (/connect mcp)".into());
                }
                KeyCode::Enter | KeyCode::Char(' ') => {
                    let len = self.state.plugins.len();
                    if len > 0 {
                        let idx = self.list_cursor % len;
                        let name = self.state.plugins[idx].name.clone();
                        self.open_mcp_connect_modal(&name);
                    }
                }
                _ => {}
            },
            Screen::Skills => match key.code {
                KeyCode::Enter | KeyCode::Char(' ') => {
                    let len = self.state.skills.len();
                    if len > 0 {
                        let idx = self.list_cursor % len;
                        let s = &mut self.state.skills[idx];
                        s.enabled = !s.enabled;
                        let count = self.state.skills.iter().filter(|x| x.enabled).count();
                        self.state.status_toast = Some(format!(
                            "Skill {} {} ({count} selected · ~{} tok index)",
                            self.state.skills[idx].name,
                            if self.state.skills[idx].enabled { "checked" } else { "unchecked" },
                            count * 30
                        ));
                    }
                }
                KeyCode::Char('a') => {
                    let any_off = self.state.skills.iter().any(|s| !s.enabled);
                    for s in &mut self.state.skills {
                        s.enabled = any_off;
                    }
                    let count = self.state.skills.iter().filter(|x| x.enabled).count();
                    self.state.status_toast = Some(format!(
                        "{} all skills ({count} selected)",
                        if any_off { "Selected" } else { "Cleared" }
                    ));
                }
                KeyCode::Char('n') => {
                    self.skill_wizard = Some(CreateSkillWizard::new(None));
                    self.state.status_toast = Some("Opened /create-skill builder".into());
                }
                _ => {}
            },
            Screen::Providers => match key.code {
                KeyCode::Char('b') => {
                    self.state.execution_backend = self.state.execution_backend.next();
                    self.state.status_toast = Some(format!(
                        "ExecutionBackend -> {}",
                        self.state.execution_backend.label()
                    ));
                }
                KeyCode::Char('r') => {
                    self.state.runtimes = probe_local_runtimes();
                    self.state.providers = build_live_providers(&self.state.runtimes);
                    self.sync_all_detected_providers();
                    self.state.status_toast = Some(format!(
                        "Rescanned PC: {} providers · syncing live models...",
                        self.state.providers.len()
                    ));
                }
                KeyCode::Enter | KeyCode::Char(' ') => {
                    let len = self.state.providers.len();
                    if len > 0 {
                        let idx = self.list_cursor % len;
                        let p = self.state.providers[idx].clone();
                        let key = canonical_provider_key(&p.name);
                        self.active_provider = p.name.clone();
                        self.active_model = self
                            .synced_models
                            .get(&key)
                            .and_then(|v| v.first().cloned())
                            .unwrap_or_else(|| p.default_model.clone());
                        self.request_model_sync(&p.name);
                        self.state.status_toast = Some(format!(
                            "Active provider -> {} ({})",
                            self.active_provider, self.active_model
                        ));
                    }
                }
                _ => {}
            },
            Screen::Settings => {
                if key.code == KeyCode::Char('b') || key.code == KeyCode::Enter {
                    self.state.execution_backend = self.state.execution_backend.next();
                    self.state.status_toast = Some(format!(
                        "ExecutionBackend -> {}",
                        self.state.execution_backend.label()
                    ));
                }
            }
            Screen::Workflows => match key.code {
                KeyCode::Enter | KeyCode::Char(' ') => {
                    let len = self.state.workflows.len();
                    if len > 0 {
                        let idx = self.list_cursor % len;
                        let w = &mut self.state.workflows[idx];
                        w.active = !w.active;
                        self.state.status_toast = Some(format!(
                            "Loop '{}' {}",
                            w.name,
                            if w.active { "active" } else { "paused" }
                        ));
                    }
                }
                KeyCode::Char('n') => {
                    let next_tpl = STARTER_WORKFLOW_TEMPLATES
                        .iter()
                        .find(|t| !self.state.workflows.iter().any(|w| w.name == t.name))
                        .unwrap_or(&STARTER_WORKFLOW_TEMPLATES[0]);
                    self.state.workflows.push(next_tpl.to_loop());
                    self.state.status_toast = Some(format!("Added starter workflow: {}", next_tpl.name));
                }
                KeyCode::Char('s') => {
                    self.schedule_wizard = Some(ScheduleWizard::new(None, None));
                    self.state.status_toast = Some("Opened /schedule timer wizard".into());
                }
                _ => {}
            },
            Screen::Connect => self.handle_connect_key(key),
            Screen::Lessons => self.handle_lessons_key(key),
            Screen::DevStudio => match key.code {
                KeyCode::Char('o') => {
                    if let Some(asset) = self.state.studio_assets.get(self.state.selected_studio_asset) {
                        let path = asset.metadata.clone();
                        match std::process::Command::new("xdg-open")
                            .arg(&path)
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .spawn()
                        {
                            Ok(_) => {
                                self.state.status_toast = Some(format!("Opened `{path}` with xdg-open"));
                            }
                            Err(e) => {
                                self.state.status_toast = Some(format!("Failed to open `{path}`: {e}"));
                            }
                        }
                    }
                }
                KeyCode::Char('r') => {
                    self.refresh_studio_assets();
                    self.state.status_toast = Some(format!(
                        "Rescanned .quel/media/ ({} assets found)",
                        self.state.studio_assets.len()
                    ));
                }
                KeyCode::Char('i') => {
                    self.studio_image_provider = self.studio_image_provider.next();
                    let est = estimate_imagegen_cost(self.studio_image_provider, 1);
                    self.state.status_toast = Some(format!(
                        "imagegen -> {} (~${:.3} · {})",
                        self.studio_image_provider.label(),
                        est.est_usd,
                        if est.requires_approval { "/approve gated" } else { "$0 instant" }
                    ));
                }
                KeyCode::Char('v') => {
                    self.studio_video_provider = self.studio_video_provider.next();
                    let est = estimate_videogen_cost(self.studio_video_provider, 5);
                    self.state.status_toast = Some(format!(
                        "videogen -> {} (~${:.2}/5s · {})",
                        self.studio_video_provider.label(),
                        est.est_usd,
                        if est.requires_approval { "/approve gated" } else { "$0 local" }
                    ));
                }
                KeyCode::Char('g') => {
                    let direct_native = matches!(
                        self.studio_image_provider,
                        ImageGenProvider::PollinationsFluxFree
                            | ImageGenProvider::HuggingFaceFluxFree
                            | ImageGenProvider::CloudflareFluxFree
                    ) || (matches!(
                        self.studio_image_provider,
                        ImageGenProvider::NanoBananaFlash
                            | ImageGenProvider::NanoBananaLite
                            | ImageGenProvider::NanoBananaPro
                    ) && resolve_gemini_api_key().is_some());

                    if direct_native {
                        if let Some(tx) = &self.dispatch_tx {
                            let tid = self
                                .resolved_active_bot()
                                .map(|b| format!("dm:{b}"))
                                .unwrap_or_else(|| "team".into());
                            let _ = tx.send(BackendDispatch::GenerateImage {
                                thread_id: tid,
                                prompt: "Minimalist dark graphite developer product hero card for QUEL AI agent workspace, crisp Swiss typography, warm amber accent, studio lighting, ultra clean".into(),
                                provider: self.studio_image_provider,
                            });
                            self.active_turns += 1;
                            self.active_runtime_label = Some(self.studio_image_provider.label().into());
                            self.turn_started_at = Some(std::time::Instant::now());
                            self.state.status_toast = Some(format!(
                                "Generating sample raster PNG via {}...",
                                self.studio_image_provider.label()
                            ));
                        } else {
                            self.state.status_toast = Some("Use /imagegen <your prompt> in live mode to generate!".into());
                        }
                    } else {
                        let est = estimate_imagegen_cost(self.studio_image_provider, 1);
                        if est.requires_approval {
                            let id = format!("APR-IMG-{}", self.state.approvals.len() + 1);
                            self.state.approvals.push(ApprovalItem {
                                id: id.clone(),
                                bot_handle: "@studio".into(),
                                kind: "MediaCost".into(),
                                title: format!("Approve imagegen ({}, ~${:.3})", self.studio_image_provider.label(), est.est_usd),
                                summary: est.note,
                                command_or_path: self.studio_image_provider.label().into(),
                                diff_lines: vec![
                                    format!("+ provider: {}", self.studio_image_provider.label()),
                                    format!("+ est_cost_usd: ${:.3}", est.est_usd),
                                ],
                                warden_policy: vec!["media.cost_gate: HITL_REQUIRED".into()],
                                status: ApprovalStatus::Pending,
                            });
                            self.state.status_toast = Some(format!("Queued paid imagegen for cost approval ({id}) in /approve"));
                        } else {
                            let out_dir = std::path::PathBuf::from(".quel/media/images");
                            let title = format!("Quel Asset #{}", self.state.studio_assets.len() + 1);
                            match render_local_imagegen_svg(&title, "3.76 MiB Idle · 0.0% CPU", AspectPreset::Landscape16x9, &out_dir) {
                                Ok(path) => {
                                    let id = format!("IMG-{}", self.state.studio_assets.len() + 1);
                                    self.state.studio_assets.push(StudioAsset {
                                        id,
                                        title: title.clone(),
                                        kind: "imagegen (Local SVG $0)".into(),
                                        resolution: "1280x720".into(),
                                        protocol: "Pure-Rust SVG -> Kitty/Halfblocks".into(),
                                        preview_art: vec![
                                            "┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓".into(),
                                            "┃  [QUEL STUDIO]                       ┃".into(),
                                            format!("┃  {:<36}┃", title),
                                            "┃  3.76 MiB Idle · 0.0% CPU            ┃".into(),
                                            "┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛".into(),
                                        ],
                                        metadata: format!("Saved to {}", path.display()),
                                    });
                                    self.state.selected_studio_asset = self.state.studio_assets.len().saturating_sub(1);
                                    self.state.status_toast = Some(format!("Generated $0 SVG -> {}", path.display()));
                                }
                                Err(e) => {
                                    self.state.status_toast = Some(format!("imagegen failed: {e}"));
                                }
                            }
                        }
                    }
                }
                KeyCode::Char('p') => {
                    let plan = build_videocreator_plan(
                        "Quel Launch Reel",
                        AspectPreset::Portrait9x16,
                        self.studio_image_provider,
                        self.studio_video_provider,
                        std::path::Path::new(".quel/media/clips/quel-launch-reel.mp4"),
                    );
                    let id = format!("VID-{}", self.state.studio_assets.len() + 1);
                    self.state.studio_assets.push(StudioAsset {
                        id,
                        title: format!("videocreator: {}", plan.title),
                        kind: format!("9:16 Reel ({} scenes · ~${:.2})", plan.scenes.len(), plan.total_est_usd),
                        resolution: "1080x1920".into(),
                        protocol: "Remotion + Typst + FFmpeg (+faststart)".into(),
                        preview_art: plan
                            .scenes
                            .iter()
                            .map(|s| format!("Scene {} ({}s · {}): {}", s.index, s.duration_secs, s.tool, s.caption))
                            .collect(),
                        metadata: "Ready to drip via /market-yourself (Buffer/IG/YT)".into(),
                    });
                    self.state.publish_slots.push(PublishSlot {
                        channel: "IG Reels / YT Shorts".into(),
                        time: "Next Drip Slot".into(),
                        title: plan.title.clone(),
                        status: "DRAFT (videocreator)".into(),
                    });
                    self.state.selected_studio_asset = self.state.studio_assets.len().saturating_sub(1);
                    self.state.status_toast = Some(format!(
                        "Created 4-scene videocreator plan (~${:.2}) & queued draft in /market-yourself",
                        plan.total_est_usd
                    ));
                }
                KeyCode::Left | KeyCode::Char('h') => {
                    let len = self.state.studio_assets.len();
                    if len > 0 {
                        self.state.selected_studio_asset = if self.state.selected_studio_asset == 0 {
                            len - 1
                        } else {
                            self.state.selected_studio_asset - 1
                        };
                    }
                }
                KeyCode::Right | KeyCode::Char('l') | KeyCode::Enter => {
                    let len = self.state.studio_assets.len();
                    if len > 0 {
                        self.state.selected_studio_asset = (self.state.selected_studio_asset + 1) % len;
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn handle_composer_key(&mut self, key: KeyEvent) {
        if self.slash_popup_open {
            let options = self.active_popup_options();
            match key.code {
                KeyCode::Esc => {
                    self.slash_popup_open = false;
                    return;
                }
                KeyCode::Up => {
                    self.slash_selected = self.slash_selected.saturating_sub(1);
                    return;
                }
                KeyCode::Down => {
                    if !options.is_empty() && self.slash_selected + 1 < options.len() {
                        self.slash_selected += 1;
                    }
                    return;
                }
                KeyCode::Tab | KeyCode::Enter => {
                    if self.popup_kind == ComposerPopupKind::Slash {
                        let raw = self.composer_text();
                        if key.code == KeyCode::Enter && (raw.contains(' ') || options.is_empty()) {
                            self.slash_popup_open = false;
                            self.execute_slash_command(&raw);
                            self.clear_composer();
                        } else if let Some(opt) = options.get(self.slash_selected) {
                            self.slash_popup_open = false;
                            if key.code == KeyCode::Tab
                                || matches!(opt.value.as_str(), "/imagegen" | "/videogen" | "/videocreator")
                            {
                                self.composer_lines = vec![format!("{} ", opt.value)];
                                self.composer_row = 0;
                                self.state.status_toast = Some(format!(
                                    "Type your idea after `{} ` and press Enter (Research -> Plan -> Generate)",
                                    opt.value
                                ));
                            } else {
                                self.execute_slash_command(&opt.value);
                                self.clear_composer();
                            }
                        }
                        return;
                    }
                    // Non-slash inline popups (@bot, $skill, @provider, @model, @effort):
                    // If empty or Enter pressed when last token already matches an option, close & submit!
                    let raw = self.composer_text();
                    let last_tok = raw.split_whitespace().last().unwrap_or("");
                    let exact_match = options.iter().any(|o| o.value.eq_ignore_ascii_case(last_tok));
                    if key.code == KeyCode::Enter && (options.is_empty() || exact_match) {
                        self.slash_popup_open = false;
                        // Fall through to normal Enter submission below!
                    } else if let Some(opt) = options.get(self.slash_selected).cloned() {
                        self.apply_inline_popup_selection(opt.value);
                        return;
                    } else {
                        self.slash_popup_open = false;
                        return;
                    }
                }
                _ => {}
            }
        }

        match key.code {
            KeyCode::Esc => {
                self.focus = FocusPane::Main;
            }
            KeyCode::Enter if key.modifiers.contains(KeyModifiers::SHIFT) => {
                self.composer_lines.push(String::new());
                self.composer_row += 1;
            }
            KeyCode::Enter => {
                let text = self.composer_text().trim().to_string();
                if !text.is_empty() {
                    if text.starts_with('/') || text == "?" {
                        self.execute_slash_command(&text);
                    } else {
                        self.send_chat_message(text);
                    }
                    self.clear_composer();
                }
            }
            KeyCode::Backspace => {
                if let Some(line) = self.composer_lines.get_mut(self.composer_row) {
                    if line.pop().is_none() && self.composer_row > 0 {
                        self.composer_lines.remove(self.composer_row);
                        self.composer_row -= 1;
                    }
                }
                self.sync_slash_popup();
            }
            KeyCode::Char(c) if !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) => {
                if let Some(line) = self.composer_lines.get_mut(self.composer_row) {
                    line.push(c);
                }
                self.sync_slash_popup();
            }
            _ => {}
        }
    }

    fn apply_inline_popup_selection(&mut self, value: String) {
        let kind = self.popup_kind;
        self.slash_popup_open = false;
        self.slash_selected = 0;

        if kind == ComposerPopupKind::AtTrigger {
            match value.as_str() {
                "@provider" => {
                    self.popup_kind = ComposerPopupKind::Provider;
                    self.slash_popup_open = true;
                    return;
                }
                "@model" => {
                    self.request_model_sync(&self.active_provider.clone());
                    self.popup_kind = ComposerPopupKind::Model;
                    self.slash_popup_open = true;
                    return;
                }
                "@effort" => {
                    self.popup_kind = ComposerPopupKind::Effort;
                    self.slash_popup_open = true;
                    return;
                }
                _ => {
                    // Bot @selection: set as active_bot so right-bottom shows @botname immediately!
                    self.active_bot = Some(value.clone());
                    if let Some(line) = self.composer_lines.get_mut(self.composer_row) {
                        if let Some(pos) = line.rfind(|c: char| c.is_whitespace()) {
                            // Mid-sentence mention -> keep `@bot ` for inter-bot delegation
                            line.truncate(pos + 1);
                            line.push_str(&format!("{value} "));
                        } else {
                            // Standalone `@bot` switch -> clear input so user can type cleanly to that bot
                            line.clear();
                        }
                    }
                    self.state.status_toast = Some(format!("Active bot -> {value}"));
                    return;
                }
            }
        }

        if let Some(line) = self.composer_lines.get_mut(self.composer_row) {
            if let Some(pos) = line.rfind(|c: char| c.is_whitespace()) {
                line.truncate(pos + 1);
            } else {
                line.clear();
            }
            if kind == ComposerPopupKind::Skill {
                line.push_str(&format!("{value} "));
                self.state.status_toast = Some(format!("Attached skill {value} to prompt"));
                return;
            }
        }

        match kind {
            ComposerPopupKind::Provider => {
                self.active_provider = value.clone();
                self.active_model = self
                    .synced_models
                    .get(&value)
                    .and_then(|v| v.first().cloned())
                    .unwrap_or_else(|| default_model_for_provider(&value).to_string());
                self.request_model_sync(&value);
                self.state.status_toast = Some(format!(
                    "Switched provider -> {} ({})",
                    self.active_provider, self.active_model
                ));
            }
            ComposerPopupKind::Model => {
                self.active_model = value.clone();
                self.state.status_toast = Some(format!("Switched model -> {value}"));
            }
            ComposerPopupKind::Effort => {
                self.active_effort = value.clone();
                self.state.status_toast = Some(format!("Switched effort -> {value}"));
            }
            _ => {}
        }
    }

    pub fn request_model_sync(&self, provider: &str) {
        if let Some(tx) = &self.dispatch_tx {
            let _ = tx.send(BackendDispatch::SyncModels {
                provider: canonical_provider_key(provider),
            });
        }
    }

    pub fn sync_all_detected_providers(&self) {
        for p in &self.state.providers {
            self.request_model_sync(&p.name);
        }
        self.request_model_sync(&self.active_provider);
    }

    pub fn update_synced_models(&mut self, provider: String, models: Vec<String>) {
        if !models.is_empty() {
            let key = canonical_provider_key(&provider);
            if key == canonical_provider_key(&self.active_provider)
                && !models.contains(&self.active_model)
            {
                self.active_model = models[0].clone();
            }
            for p in &mut self.state.providers {
                if canonical_provider_key(&p.name) == key {
                    p.default_model = models[0].clone();
                }
            }
            self.synced_models.insert(key, models);
        }
    }

    fn sync_slash_popup(&mut self) {
        let text = self.composer_text();
        let last_tok = text.split_whitespace().last().unwrap_or("");
        let trailing_space = text.ends_with(' ');

        if text.starts_with('/') && !text.contains('\n') && !text.contains(' ') {
            self.popup_kind = ComposerPopupKind::Slash;
            self.slash_popup_open = true;
        } else if text.starts_with('/') && text.contains(' ') {
            // Once a slash command has arguments (e.g. `/imagegen ...` or `/chat @bot`), never trap Enter in an inline popup
            self.slash_popup_open = false;
            return;
        } else if !trailing_space && last_tok.starts_with('$') {
            self.popup_kind = ComposerPopupKind::Skill;
            self.slash_popup_open = true;
        } else if !trailing_space && last_tok.eq_ignore_ascii_case("@provider") {
            self.popup_kind = ComposerPopupKind::Provider;
            self.slash_popup_open = true;
        } else if !trailing_space && last_tok.eq_ignore_ascii_case("@model") {
            self.request_model_sync(&self.active_provider.clone());
            self.popup_kind = ComposerPopupKind::Model;
            self.slash_popup_open = true;
        } else if !trailing_space
            && (last_tok.eq_ignore_ascii_case("@effort") || last_tok.eq_ignore_ascii_case("@effor"))
        {
            self.popup_kind = ComposerPopupKind::Effort;
            self.slash_popup_open = true;
        } else if !trailing_space && last_tok.starts_with('@') {
            self.popup_kind = ComposerPopupKind::AtTrigger;
            self.slash_popup_open = true;
        } else {
            self.slash_popup_open = false;
            return;
        }

        let count = self.active_popup_options().len();
        if count == 0 {
            if matches!(self.popup_kind, ComposerPopupKind::AtTrigger | ComposerPopupKind::Skill) {
                self.slash_popup_open = false;
            }
            self.slash_selected = 0;
        } else if self.slash_selected >= count {
            self.slash_selected = count - 1;
        }
    }

    pub fn execute_slash_command(&mut self, raw: &str) {
        let trimmed = raw.trim();
        let mut parts = trimmed.split_whitespace();
        let cmd = parts.next().unwrap_or("").to_lowercase();
        let arg = parts.next();

        self.main_scroll = 0;
        self.auto_follow = true;
        self.list_cursor = 0;

        match cmd.as_str() {
            "/create-bot" | "/new" => {
                self.open_wizard(arg);
                self.state.status_toast = Some("Launched interactive /create-bot wizard".into());
            }
            "/delete-bot" | "/rm" | "/remove-bot" => {
                let target = arg
                    .map(|s| s.to_string())
                    .or_else(|| match &self.state.screen {
                        Screen::DirectChat { bot_handle } => Some(bot_handle.clone()),
                        _ => None,
                    });
                if let Some(h) = target {
                    self.delete_bot_by_handle(&h);
                } else {
                    self.state.status_toast = Some("Usage: /delete-bot @handle (or press x on a bot in Sidebar)".into());
                }
            }
            "/chat" | "/dm" => {
                let handle = arg
                    .map(|a| {
                        if a.starts_with('@') {
                            a.to_string()
                        } else {
                            format!("@{a}")
                        }
                    })
                    .or_else(|| self.state.bots.first().map(|b| b.handle.clone()))
                    .unwrap_or_else(|| "@assistant".to_string());
                self.load_direct_history(&handle);
                self.state.screen = Screen::DirectChat {
                    bot_handle: handle.clone(),
                };
                self.state.status_toast = Some(format!("Direct 1-on-1 chat with {handle}"));
            }
            "/team" | "/room" => {
                self.state.screen = Screen::TeamChat;
                self.state.status_toast = Some("Team Chat · Press y/n/d on Main pane to approve".into());
            }
            "/approve" | "/diff" => {
                self.state.screen = Screen::Approve;
                self.focus = FocusPane::Main;
                self.state.status_toast = Some("Approval & Diff Inspector · y=Approve n=Reject".into());
            }
            "/pty" | "/term" => {
                if arg.is_some_and(|a| a.eq_ignore_ascii_case("freebuff")) {
                    self.pending_tty_handoff = Some(("freebuff".into(), vec![]));
                    self.state.status_toast = Some("Handing off terminal to freebuff...".into());
                } else {
                    let handle = arg.unwrap_or("@builder").to_string();
                    self.state.screen = Screen::Pty { bot_handle: handle };
                    self.focus = FocusPane::Main;
                    self.state.status_toast =
                        Some("Live Agent PTY Pane · Space to switch session · /pty freebuff for interactive Freebuff".into());
                }
            }
            "/board" | "/kanban" => {
                self.state.screen = Screen::Board;
                self.focus = FocusPane::Main;
                self.state.status_toast = Some("Kanban Org Board · WIP leases active".into());
            }
            "/vault" | "/docs" => {
                self.state.screen = Screen::Vault;
                self.focus = FocusPane::Main;
                self.state.status_toast = Some("Docs Vault · RepoSpine semantic index".into());
            }
            "/plugins" | "/mcp" => {
                self.state.screen = Screen::Plugins;
                self.focus = FocusPane::Main;
                self.state.status_toast = Some("MCP Plugins · Space/Enter to toggle server".into());
            }
            "/skills" => {
                self.state.screen = Screen::Skills;
                self.focus = FocusPane::Main;
                self.state.status_toast = Some("Multi-Select Skills · Space: check · a: all · n: /create-skill".into());
            }
            "/create-skill" | "/new-skill" => {
                self.skill_wizard = Some(CreateSkillWizard::new(arg));
                self.state.status_toast = Some("Opened 4-step /create-skill wizard".into());
            }
            "/schedule" | "/cron" | "/timer" => {
                let bot = arg;
                let rest: Vec<&str> = parts.collect();
                let when = if rest.is_empty() {
                    None
                } else {
                    Some(rest.join(" "))
                };
                self.schedule_wizard = Some(ScheduleWizard::new(bot, when.as_deref()));
                self.state.status_toast = Some("Opened Zero-RAM /schedule wizard".into());
            }
            "/connect" | "/box" | "/remote" => {
                match arg.map(|s| s.to_lowercase()).as_deref() {
                    Some("vps") | Some("box") => self.connect.tab = ConnectTab::VpsQuelBox,
                    Some("mcp") | Some("market") => self.connect.tab = ConnectTab::McpMarketplace,
                    Some("colab") | Some("gpu") => self.connect.tab = ConnectTab::Colab,
                    _ => {}
                }
                self.state.screen = Screen::Connect;
                self.focus = FocusPane::Main;
                if let Some(tx) = &self.dispatch_tx {
                    let _ = tx.send(BackendDispatch::ProbeColab);
                    let _ = tx.send(BackendDispatch::DiscoverTailscale);
                }
                self.state.status_toast = Some("Unified /connect Wizard · [1] Colab · [2] VPS · [3] MCP Marketplace".into());
            }
            "/lessons" | "/agent-tube" | "/qlesson" => {
                self.state.screen = Screen::Lessons;
                self.focus = FocusPane::Main;
                self.state.status_toast = Some("AgentTube .qlesson Library (Phase 7)".into());
            }
            "/workflows" | "/loops" => {
                self.state.screen = Screen::Workflows;
                self.focus = FocusPane::Main;
                self.state.status_toast = Some("Autonomous Objective Loops · Space to pause/resume".into());
            }
            "/market-yourself" | "/growth" => {
                self.state.screen = Screen::MarketYourself;
                self.focus = FocusPane::Main;
                self.state.status_toast = Some("Market Yourself · Trend Radar + taste.rs + Buffer $0".into());
            }
            "/dev-studio" | "/studio" => {
                self.refresh_studio_assets();
                self.state.screen = Screen::DevStudio;
                self.focus = FocusPane::Main;
                self.state.status_toast = Some(format!(
                    "Dev Studio Gallery ({} assets) · [o] xdg-open · [r] rescan",
                    self.state.studio_assets.len()
                ));
            }
            "/imagegen" | "/img" | "/videogen" | "/vid" | "/videocreator" | "/reel" => {
                let kind = match cmd.as_str() {
                    "/videogen" | "/vid" => CreativePowerKind::VideoGen,
                    "/videocreator" | "/reel" => CreativePowerKind::VideoCreator,
                    _ => CreativePowerKind::ImageGen,
                };
                let mut idea_parts: Vec<&str> = Vec::new();
                if let Some(first) = arg {
                    idea_parts.push(first);
                }
                idea_parts.extend(parts);
                let idea = idea_parts.join(" ").trim().to_string();

                if idea.is_empty() {
                    // Pre-fill chat bar so user can type their prompt right away!
                    self.focus = FocusPane::Composer;
                    self.composer_lines = vec![format!("{} ", kind.command())];
                    self.composer_row = 0;
                    self.slash_popup_open = false;
                    self.state.status_toast = Some(format!(
                        "Describe what you want after `{}` and press Enter — your bot will research, plan art direction & generate!",
                        kind.command()
                    ));
                } else {
                    let provider_label = match kind {
                        CreativePowerKind::ImageGen => self.studio_image_provider.label(),
                        CreativePowerKind::VideoGen => self.studio_video_provider.label(),
                        CreativePowerKind::VideoCreator => self.studio_video_provider.label(),
                    };
                    let direct_native = kind == CreativePowerKind::ImageGen
                        && (matches!(
                            self.studio_image_provider,
                            ImageGenProvider::PollinationsFluxFree
                                | ImageGenProvider::HuggingFaceFluxFree
                                | ImageGenProvider::CloudflareFluxFree
                        ) || (matches!(
                            self.studio_image_provider,
                            ImageGenProvider::NanoBananaFlash
                                | ImageGenProvider::NanoBananaLite
                                | ImageGenProvider::NanoBananaPro
                        ) && resolve_gemini_api_key().is_some()));

                    if direct_native {
                        if !matches!(self.state.screen, Screen::DirectChat { .. } | Screen::TeamChat) {
                            if let Some(bh) = self.resolved_active_bot() {
                                self.load_direct_history(&bh);
                                self.state.screen = Screen::DirectChat { bot_handle: bh };
                            } else {
                                self.state.screen = Screen::TeamChat;
                            }
                        }
                        let tid = match &self.state.screen {
                            Screen::DirectChat { bot_handle } => format!("dm:{bot_handle}"),
                            _ => "team".into(),
                        };
                        let user_msg = ChatMessage {
                            sender: "You".into(),
                            handle: "@you".into(),
                            timestamp: "just now".into(),
                            body: format!("/imagegen {idea}"),
                            thinking: None,
                            thinking_expanded: false,
                            ask_card: None,
                            is_user: true,
                        };
                        if tid == "team" {
                            self.state.team_messages.push(user_msg.clone());
                        } else {
                            self.state.direct_messages.push(user_msg.clone());
                        }
                        if let Some(store) = &self.store {
                            let kind = if tid == "team" { "team" } else { "direct" };
                            let _ = store.append_message(&tid, kind, &user_msg, None);
                        }
                        self.auto_follow = true;
                        if let Some(tx) = &self.dispatch_tx {
                            let _ = tx.send(BackendDispatch::GenerateImage {
                                thread_id: tid,
                                prompt: idea.clone(),
                                provider: self.studio_image_provider,
                            });
                            self.active_turns += 1;
                            self.active_runtime_label = Some(self.studio_image_provider.label().into());
                            self.turn_started_at = Some(std::time::Instant::now());
                            self.state.status_toast = Some(format!(
                                "Generating raster image via {}...",
                                self.studio_image_provider.label()
                            ));
                            return;
                        }
                    }
                    let director_prompt = build_creative_director_prompt(kind, &idea, provider_label);
                    // Works in 1-on-1 DirectChat, TeamChat, or switches to active bot / TeamChat
                    if !matches!(self.state.screen, Screen::DirectChat { .. } | Screen::TeamChat) {
                        if let Some(bh) = self.resolved_active_bot() {
                            self.load_direct_history(&bh);
                            self.state.screen = Screen::DirectChat { bot_handle: bh };
                        } else {
                            self.state.screen = Screen::TeamChat;
                        }
                    }
                    self.focus = FocusPane::Composer;
                    self.send_chat_message(director_prompt);
                }
            }
            "/lab" | "/arena" => {
                self.state.screen = Screen::Lab;
                self.focus = FocusPane::Main;
                self.state.status_toast = Some("ModelCheck A/B Arena & quel-rea Explorer".into());
            }
            "/providers" | "/models" => {
                self.state.screen = Screen::Providers;
                self.focus = FocusPane::Main;
                self.sync_all_detected_providers();
                self.state.status_toast = Some("Providers · syncing live models (r: rescan · b: backend)".into());
            }
            "/settings" | "/config" => {
                self.state.screen = Screen::Settings;
                self.focus = FocusPane::Main;
                self.state.status_toast = Some("Settings · Press b to toggle ExecutionBackend".into());
            }
            "/home" | "/entry" => {
                self.state.screen = Screen::Entry;
                self.state.status_toast = Some("Entry Screen".into());
            }
            "/help" | "?" => {
                self.help_open = true;
            }
            _ => {
                self.state.status_toast = Some(format!("Unknown command: {cmd} (try /help)"));
            }
        }
    }

    fn send_chat_message(&mut self, text: String) {
        let user_msg = ChatMessage {
            sender: "You".into(),
            handle: "@you".into(),
            timestamp: "now".into(),
            body: text.clone(),
            thinking: None,
            thinking_expanded: false,
            ask_card: None,
            is_user: true,
        };

        let (thread_id, kind, bot_handle) = match self.state.screen.clone() {
            Screen::DirectChat { bot_handle } => {
                self.state.direct_messages.push(user_msg.clone());
                (format!("dm:{bot_handle}"), "direct", bot_handle)
            }
            Screen::Entry if self.active_bot.is_some() => {
                let bh = self.active_bot.clone().unwrap();
                self.load_direct_history(&bh);
                self.state.direct_messages.push(user_msg.clone());
                self.state.screen = Screen::DirectChat {
                    bot_handle: bh.clone(),
                };
                (format!("dm:{bh}"), "direct", bh)
            }
            _ => {
                self.state.screen = Screen::TeamChat;
                self.state.team_messages.push(user_msg.clone());
                (
                    "team".to_string(),
                    "team",
                    self.resolved_active_bot()
                        .unwrap_or_else(|| "@builder".to_string()),
                )
            }
        };

        if let Some(store) = &self.store {
            let _ = store.append_message(&thread_id, kind, &user_msg, None);
        }

        // Phase 7: Detect `@botname` inter-bot delegation mentions (e.g., `@cto` inside `@ceo` chat)
        let mentioned_targets = extract_mentioned_bots(&text, &self.state.bots, Some(&bot_handle));
        let mut active_target_handle = bot_handle.clone();
        let mut effective_user_prompt = text.clone();
        if let Some(target_handle) = mentioned_targets.first() {
            match build_delegation_handoff(&bot_handle, target_handle, &text, &[], &self.state.bots) {
                Ok(handoff) => {
                    self.state.kanban_tasks.push(KanbanTask {
                        id: handoff.id.clone(),
                        title: format!("{} -> {}: {}", handoff.from_handle, handoff.to_handle, handoff.task_brief),
                        owner: handoff.to_handle.clone(),
                        lane: KanbanLane::InProgress,
                        wip_lease: Some("delegated".into()),
                    });
                    let notice = ChatMessage {
                        sender: format!("Delegation ({})", handoff.id),
                        handle: handoff.from_handle.clone(),
                        timestamp: "now".into(),
                        body: format!(
                            "↳ **Delegated to {}** (`{}`)\nChain: `{}` · Warden sandbox & `/approve` policy inherited.",
                            handoff.to_handle,
                            handoff.id,
                            handoff.chain.join(" -> ")
                        ),
                        thinking: None,
                        thinking_expanded: false,
                        ask_card: None,
                        is_user: false,
                    };
                    if thread_id == "team" {
                        self.state.team_messages.push(notice.clone());
                    } else {
                        self.state.direct_messages.push(notice.clone());
                    }
                    if let Some(store) = &self.store {
                        let _ = store.append_message(&thread_id, kind, &notice, None);
                    }
                    active_target_handle = handoff.to_handle;
                    effective_user_prompt = handoff.capsule_prompt;
                }
                Err(err) => {
                    self.state.status_toast = Some(format!("Delegation blocked: {err}"));
                }
            }
        }

        // If wired to live backend, dispatch real async CLI or Tier-1 Ollama turn
        if let Some(tx) = &self.dispatch_tx {
            let bot_opt = self.state.bots.iter().find(|b| b.handle == active_target_handle);
            let mut system_prompt = bot_opt
                .map(|b| {
                    build_charter_status_context(
                        b,
                        &self.state.bots,
                        &self.state.kanban_tasks,
                        &self.state.approvals,
                    )
                })
                .unwrap_or_else(|| "You are a helpful, concise Quel engineering assistant.".into());

            // Include recent conversation memory (last 8 messages, excluding the brand-new user turn)
            // so the bot remembers what it just created, file paths, and prior decisions!
            let history_slice = if thread_id == "team" {
                &self.state.team_messages
            } else {
                &self.state.direct_messages
            };
            let prev_len = history_slice.len().saturating_sub(1);
            let start_idx = prev_len.saturating_sub(8);
            if prev_len > start_idx {
                system_prompt.push_str("\n\n=== RECENT CONVERSATION HISTORY ===\n");
                for m in &history_slice[start_idx..prev_len] {
                    if m.body.trim().is_empty() {
                        continue;
                    }
                    let role = if m.is_user { "User" } else { m.handle.as_str() };
                    let snippet: String = m.body.chars().take(1200).collect();
                    system_prompt.push_str(&format!("{role}: {snippet}\n\n"));
                }
            }

            // Hydrate any `$skill-name` tags mentioned in the user's prompt directly from SKILL.md!
            for tok in text.split_whitespace() {
                if let Some(skill_name) = tok.strip_prefix('$') {
                    let clean = skill_name.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_');
                    if let Some(skill_md) = load_local_skill_content(clean) {
                        system_prompt.push_str(&format!("\n\n[SKILL: ${clean}]\n{skill_md}"));
                    }
                }
            }

            let runtime = if !self.active_provider.is_empty() {
                self.active_provider.clone()
            } else {
                bot_opt
                    .map(|b| b.runtime.clone())
                    .unwrap_or_else(|| "ollama/native".into())
            };

            // Phase 7: Small-Model Frontier Scaffolding + AgentTube .qlesson injection
            system_prompt = boost_prompt_for_model(
                &runtime,
                &self.active_model,
                &system_prompt,
                &effective_user_prompt,
                &self.lessons,
                None,
            );

            // Interactive full-screen TUI agent handoff (e.g. `freebuff`)
            if runtime.eq_ignore_ascii_case("freebuff") {
                self.pending_tty_handoff = Some(("freebuff".into(), vec![]));
                self.state.status_toast = Some("Handing off interactive terminal to freebuff (exit freebuff to return to Quel)".into());
                return;
            }
            let model = self.active_model.clone();
            let effort = self.active_effort.clone();

            let placeholder = ChatMessage {
                sender: active_target_handle.trim_start_matches('@').to_string(),
                handle: active_target_handle.clone(),
                timestamp: "now".into(),
                body: String::new(),
                thinking: None,
                thinking_expanded: false,
                ask_card: None,
                is_user: false,
            };
            if thread_id == "team" {
                self.state.team_messages.push(placeholder);
            } else {
                self.state.direct_messages.push(placeholder);
            }
            if tx
                .send(BackendDispatch::ChatTurn {
                    thread_id,
                    bot_handle: active_target_handle.clone(),
                    runtime: runtime.clone(),
                    model: model.clone(),
                    effort: effort.clone(),
                    system_prompt,
                    user_prompt: effective_user_prompt,
                })
                .is_ok()
            {
                self.active_turns += 1;
                self.auto_follow = true;
                self.live_tool_events.clear();
                self.active_runtime_label = Some(format!("{active_target_handle} · {runtime}/{model}"));
                self.turn_started_at = Some(std::time::Instant::now());
                self.state.status_toast = Some(format!(
                    "Thinking ({runtime} · {model} · {effort}) for {active_target_handle}..."
                ));
                self.emit_osc(Osc7501State::Running {
                    bot: bot_handle,
                    task: text,
                });
            } else {
                self.state.status_toast = Some("Backend worker channel closed — restart Quel".into());
            }
            return;
        }

        // Demo mode response
        self.auto_follow = true;
        let reply = ChatMessage {
            sender: bot_handle.trim_start_matches('@').to_string(),
            handle: bot_handle.clone(),
            timestamp: "now".into(),
            body: format!("Acknowledged (demo): \"{text}\". Running inside Warden sandbox."),
            thinking: Some(format!("Demo mode reply for {bot_handle}.")),
            thinking_expanded: false,
            ask_card: None,
            is_user: false,
        };
        if thread_id == "team" {
            self.state.team_messages.push(reply);
        } else {
            self.state.direct_messages.push(reply);
        }
        self.emit_osc(Osc7501State::Running {
            bot: bot_handle,
            task: text,
        });
    }

    pub fn refresh_studio_assets(&mut self) {
        let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
        let disk_assets = scan_local_media_assets(&cwd);
        if !disk_assets.is_empty() {
            self.state.studio_assets = disk_assets;
            if self.state.selected_studio_asset >= self.state.studio_assets.len() {
                self.state.selected_studio_asset = 0;
            }
        }
    }

    fn thread_matches_active_direct(&self, thread_id: &str) -> bool {
        if thread_id == "team" {
            return true;
        }
        match &self.state.screen {
            Screen::DirectChat { bot_handle } => format!("dm:{bot_handle}") == thread_id,
            _ => self
                .active_bot
                .as_deref()
                .is_some_and(|bh| format!("dm:{bh}") == thread_id),
        }
    }

    pub fn append_thinking_delta(&mut self, thread_id: &str, text: &str) {
        if !self.thread_matches_active_direct(thread_id) {
            return;
        }
        let msgs = if thread_id == "team" {
            &mut self.state.team_messages
        } else {
            &mut self.state.direct_messages
        };
        if let Some(last) = msgs.last_mut() {
            if !last.is_user {
                let entry = last.thinking.get_or_insert_with(String::new);
                if !entry.is_empty() && !entry.ends_with('\n') {
                    entry.push('\n');
                }
                entry.push_str(text);
                last.thinking_expanded = true;
            }
        }
    }

    pub fn record_tool_started(&mut self, name: String, summary: String) {
        self.live_tool_events.push((name, summary, None));
        if self.live_tool_events.len() > 12 {
            self.live_tool_events.remove(0);
        }
    }

    pub fn record_tool_finished(&mut self, name: String, ok: bool, summary: String) {
        if let Some(ev) = self
            .live_tool_events
            .iter_mut()
            .rev()
            .find(|(n, _, st)| n == &name && st.is_none())
        {
            ev.2 = Some(ok);
            if !summary.is_empty() {
                ev.1 = summary;
            }
        } else {
            self.live_tool_events.push((name, summary, Some(ok)));
            if self.live_tool_events.len() > 12 {
                self.live_tool_events.remove(0);
            }
        }
    }

    pub fn append_stream_delta(&mut self, thread_id: &str, delta: &str) {
        if !self.thread_matches_active_direct(thread_id) {
            return;
        }
        let list = if thread_id == "team" {
            &mut self.state.team_messages
        } else {
            &mut self.state.direct_messages
        };
        if let Some(last) = list.last_mut() {
            if !last.is_user {
                if last.body.starts_with("(running ") && last.body.ends_with("...)") {
                    last.body.clear();
                }
                last.body.push_str(delta);
            }
        }
    }

    pub fn finish_stream_turn(&mut self, thread_id: &str, full_text: String, model: &str) {
        let is_visible_thread = self.thread_matches_active_direct(thread_id);
        let list = if thread_id == "team" {
            &mut self.state.team_messages
        } else {
            &mut self.state.direct_messages
        };
        if is_visible_thread {
            if let Some(last) = list.last_mut() {
                if !last.is_user {
                    // Separate leading short narration lines into collapsible `thinking` dropdown
                    // only when there is a clear multi-paragraph body with narration + final answer.
                    let paragraphs: Vec<&str> = full_text
                        .split("\n\n")
                        .map(|p| p.trim())
                        .filter(|p| !p.is_empty())
                        .collect();
                    if paragraphs.len() >= 3
                        && paragraphs[0].len() < 160
                        && (paragraphs[0].starts_with("I'll ")
                            || paragraphs[0].starts_with("Let me ")
                            || paragraphs[0].starts_with("Checking "))
                    {
                        let split_at = paragraphs.len() - 1;
                        last.thinking = Some(paragraphs[..split_at].join("\n"));
                        last.thinking_expanded = false;
                        last.body = paragraphs[split_at].to_string();
                    } else {
                        last.body = full_text;
                    }
                    if let Some(store) = &self.store {
                        let kind = if thread_id == "team" { "team" } else { "direct" };
                        let _ = store.append_message(thread_id, kind, last, None);
                    }
                }
            }
        } else if let Some(store) = &self.store {
            let kind = if thread_id == "team" { "team" } else { "direct" };
            let handle = thread_id.strip_prefix("dm:").unwrap_or("@bot");
            let msg = ChatMessage {
                sender: handle.trim_start_matches('@').to_string(),
                handle: handle.to_string(),
                timestamp: "now".into(),
                body: full_text,
                thinking: None,
                thinking_expanded: false,
                ask_card: None,
                is_user: false,
            };
            let _ = store.append_message(thread_id, kind, &msg, None);
        }
        self.active_turns = self.active_turns.saturating_sub(1);
        if self.active_turns == 0 {
            self.active_runtime_label = None;
            self.turn_started_at = None;
        }
        self.refresh_studio_assets();
        self.state.status_toast = Some(format!("Completed turn ({model})"));
        self.emit_osc(Osc7501State::Idle);
    }

    fn resolve_selected_approval(&mut self, status: ApprovalStatus) {
        if let Some(item) = self.state.approvals.get_mut(self.state.selected_approval) {
            item.status = status;
            let verb = if status == ApprovalStatus::Approved {
                "Approved"
            } else {
                "Rejected"
            };
            let id = item.id.clone();
            if let Some(store) = &self.store {
                let _ = store.upsert_approval(item);
                let _ = store.decide_approval(&id, status);
            }
            self.state.status_toast = Some(format!("{verb} {id}"));
            let pending = self.pending_approvals();
            if pending == 0 {
                self.emit_osc(Osc7501State::Done {
                    summary: "All approvals resolved".into(),
                });
            } else {
                self.emit_osc(Osc7501State::NeedsApproval { count: pending });
            }
        }
    }

    fn handle_wizard_key(&mut self, key: KeyEvent) {
        let Some(mut w) = self.wizard.take() else {
            return;
        };

        // If already spawned, offer [1] Chat now or [2] Assign task or Esc to close
        if let Some(handle) = w.spawned_handle.clone() {
            match key.code {
                KeyCode::Char('1') | KeyCode::Enter => {
                    self.active_bot = Some(handle.clone());
                    self.state.screen = Screen::DirectChat {
                        bot_handle: handle.clone(),
                    };
                    self.focus = FocusPane::Composer;
                    self.state.status_toast = Some(format!("Chatting with new bot {handle}"));
                    return;
                }
                KeyCode::Char('2') => {
                    self.state.screen = Screen::Board;
                    self.focus = FocusPane::Main;
                    self.state.status_toast = Some(format!("Assign a task to {handle} on Org Board"));
                    return;
                }
                KeyCode::Esc => return,
                _ => {
                    self.wizard = Some(w);
                    return;
                }
            }
        }

        match key.code {
            KeyCode::Esc => {
                self.state.status_toast = Some("Cancelled /create-bot wizard".into());
                return;
            }
            KeyCode::Right if w.step != 1 && w.step != 2 => {
                if w.step < 6 {
                    w.step += 1;
                }
            }
            KeyCode::Left if w.step != 1 && w.step != 2 => {
                w.step = w.step.saturating_sub(1);
            }
            KeyCode::BackTab => {
                w.step = w.step.saturating_sub(1);
            }
            _ => match w.step {
                // Step 1: Purpose & Role
                0 => match key.code {
                    KeyCode::Up | KeyCode::Char('k') => {
                        w.role_idx = w.role_idx.saturating_sub(1);
                        w.instructions = w.role().default_rules().to_string();
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        if w.role_idx + 1 < BotRole::ALL.len() {
                            w.role_idx += 1;
                            w.instructions = w.role().default_rules().to_string();
                        }
                    }
                    KeyCode::Enter | KeyCode::Tab => w.step = 1,
                    _ => {}
                },
                // Step 2: Name, @Handle & Worktree
                1 => match key.code {
                    KeyCode::Up => w.field_focus = w.field_focus.saturating_sub(1),
                    KeyCode::Down => {
                        if w.field_focus < 2 {
                            w.field_focus += 1;
                        }
                    }
                    KeyCode::Tab => {
                        if w.field_focus < 2 {
                            w.field_focus += 1;
                        } else {
                            w.step = 2;
                        }
                    }
                    KeyCode::Enter => w.step = 2,
                    KeyCode::Backspace => {
                        let target = match w.field_focus {
                            0 => &mut w.name,
                            1 => &mut w.handle,
                            _ => &mut w.worktree,
                        };
                        target.pop();
                    }
                    KeyCode::Char('+') if w.field_focus == 2 => {
                        let start = std::path::PathBuf::from(&w.worktree);
                        self.folder_picker = Some(FolderPickerState::open(
                            FolderPickerTarget::CreateBotWorktree,
                            start,
                        ));
                    }
                    KeyCode::Char('o') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        w.field_focus = 2;
                        let start = std::path::PathBuf::from(&w.worktree);
                        self.folder_picker = Some(FolderPickerState::open(
                            FolderPickerTarget::CreateBotWorktree,
                            start,
                        ));
                    }
                    KeyCode::Char(c) => {
                        let target = match w.field_focus {
                            0 => &mut w.name,
                            1 => &mut w.handle,
                            _ => &mut w.worktree,
                        };
                        target.push(c);
                    }
                    _ => {}
                },
                // Step 3: System Instructions & Rules
                2 => match key.code {
                    KeyCode::Tab => w.step = 3,
                    KeyCode::Enter if !key.modifiers.contains(KeyModifiers::SHIFT) => w.step = 3,
                    KeyCode::Enter => w.instructions.push('\n'),
                    KeyCode::Backspace => {
                        w.instructions.pop();
                    }
                    KeyCode::Char(c) => w.instructions.push(c),
                    _ => {}
                },
                // Step 4: Runtime & Provider
                3 => match key.code {
                    KeyCode::Up | KeyCode::Char('k') => {
                        w.brain_idx = w.brain_idx.saturating_sub(1);
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        if w.brain_idx + 1 < w.available_runtimes.len() {
                            w.brain_idx += 1;
                        }
                    }
                    KeyCode::Enter | KeyCode::Tab => w.step = 4,
                    _ => {}
                },
                // Step 5: Skills ($skill)
                4 => match key.code {
                    KeyCode::Up | KeyCode::Char('k') => {
                        w.skill_cursor = w.skill_cursor.saturating_sub(1);
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        if w.skill_cursor + 1 < w.available_skills.len() {
                            w.skill_cursor += 1;
                        }
                    }
                    KeyCode::Char(' ') => {
                        if let Some(sk) = w.available_skills.get(w.skill_cursor).cloned() {
                            if let Some(pos) = w.selected_skills.iter().position(|s| s == &sk) {
                                w.selected_skills.remove(pos);
                            } else {
                                w.selected_skills.push(sk);
                            }
                        }
                    }
                    KeyCode::Enter | KeyCode::Tab => w.step = 5,
                    _ => {}
                },
                // Step 6: Powers & Warden Sandbox Permissions
                5 => match key.code {
                    KeyCode::Up | KeyCode::Char('k') => {
                        w.power_cursor = w.power_cursor.saturating_sub(1);
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        if w.power_cursor < 8 {
                            w.power_cursor += 1;
                        }
                    }
                    KeyCode::Char(' ') => match w.power_cursor {
                        0 => w.powers.read_repo = !w.powers.read_repo,
                        1 => w.powers.edit_worktree = !w.powers.edit_worktree,
                        2 => w.powers.run_shell = !w.powers.run_shell,
                        3 => w.powers.shared_mcp = !w.powers.shared_mcp,
                        4 => w.powers.web_trend_radar = !w.powers.web_trend_radar,
                        5 => w.powers.social_mode = w.powers.social_mode.next(),
                        6 => w.powers.imagegen = !w.powers.imagegen,
                        7 => w.powers.videogen = !w.powers.videogen,
                        _ => w.powers.videocreator = !w.powers.videocreator,
                    },
                    KeyCode::Char('c') => {
                        w.compute_target = w.compute_target.next();
                    }
                    KeyCode::Enter | KeyCode::Tab => w.step = 6,
                    _ => {}
                },
                // Step 7: Confirm & Spawn
                _ => match key.code {
                    KeyCode::Enter | KeyCode::Char('y') => {
                        if !w.handle.starts_with('@') {
                            w.handle = format!("@{}", w.handle);
                        }
                        let bot = w.to_bot();
                        let warden_yaml = w.generate_warden_yaml();
                        let handle = bot.handle.clone();
                        if let Some(store) = &self.store {
                            let _ = store.save_bot(&bot, &warden_yaml);
                        }
                        self.first_run_setup = false;
                        self.state.bots.push(bot.clone());
                        // Phase 7: Proactive Bot Onboarding — auto-scan project, read charter,
                        // and send the bot's self-initiated first message into its direct chat!
                        let proactive_msg = build_proactive_first_message(
                            &bot,
                            &self.state.bots,
                            &self.state.kanban_tasks,
                        );
                        let dm_thread = format!("dm:{handle}");
                        if let Some(store) = &self.store {
                            let _ = store.append_message(&dm_thread, "direct", &proactive_msg, None);
                        }
                        self.state.direct_messages = vec![proactive_msg];
                        self.emit_osc(Osc7501State::Done {
                            summary: format!("Spawned {handle} (proactive greeting ready)"),
                        });
                        self.state.status_toast = Some(format!(
                            "Spawned {handle} — auto-scanned workspace & sent proactive first message!"
                        ));
                        w.spawned_handle = Some(handle);
                    }
                    _ => {}
                },
            },
        }

        self.wizard = Some(w);
    }

    fn handle_lessons_key(&mut self, key: KeyEvent) {
        let domains = crate::ui::lessons::LESSON_DOMAINS;
        match key.code {
            KeyCode::Char('f') => {
                self.lesson_domain_idx = (self.lesson_domain_idx + 1) % domains.len();
                self.list_cursor = 0;
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                let domain = domains[self.lesson_domain_idx % domains.len()];
                let matching_ids: Vec<String> = self
                    .lessons
                    .iter()
                    .filter(|l| domain == "All" || l.domain.eq_ignore_ascii_case(domain))
                    .map(|l| l.id.clone())
                    .collect();
                if !matching_ids.is_empty() {
                    let chosen_id = &matching_ids[self.list_cursor % matching_ids.len()];
                    if let Some(lesson) = self.lessons.iter_mut().find(|l| &l.id == chosen_id) {
                        lesson.enabled = !lesson.enabled;
                        self.state.status_toast = Some(format!(
                            ".qlesson `{}` {} for all models",
                            lesson.title,
                            if lesson.enabled { "enabled" } else { "disabled" }
                        ));
                    }
                }
            }
            KeyCode::Char('g') => {
                let last_reply = self
                    .state
                    .direct_messages
                    .iter()
                    .chain(self.state.team_messages.iter())
                    .rev()
                    .find(|m| !m.is_user)
                    .map(|m| m.body.clone())
                    .unwrap_or_else(|| {
                        "Verified solution pattern distilled from latest frontier session.".into()
                    });
                let title = format!("Distilled Playbook #{}", self.lessons.len() + 1);
                let dir = default_lessons_dir();
                match distill_session_to_qlesson(
                    &title,
                    "Optimization",
                    &self.active_model,
                    &last_reply,
                    &dir,
                ) {
                    Ok((lesson, path)) => {
                        self.state.status_toast = Some(format!(
                            "Distilled `{}` -> {} (active for all small models)",
                            lesson.title,
                            path.display()
                        ));
                        self.lessons.push(lesson);
                    }
                    Err(e) => {
                        self.state.status_toast = Some(format!("Failed distilling .qlesson: {e}"));
                    }
                }
            }
            _ => {}
        }
    }

    fn open_mcp_connect_modal(&mut self, id_or_name: &str) {
        if let Some(entry) = find_mcp_catalog_entry(id_or_name) {
            let already = self.connect.connected_mcps.iter().any(|id| id == entry.id);
            self.mcp_connect_modal = Some(McpConnectModal::from_entry(entry, already));
            self.state.status_toast = Some(format!("Configure & connect {}", entry.name));
        }
    }

    fn handle_mcp_connect_modal_key(&mut self, key: KeyEvent) {
        let Some(mut m) = self.mcp_connect_modal.take() else {
            return;
        };
        match key.code {
            KeyCode::Esc => {
                self.state.status_toast = Some("Cancelled MCP connect".into());
                return;
            }
            KeyCode::Tab | KeyCode::Down | KeyCode::Up => {
                m.field_focus = (m.field_focus + 1) % 2;
            }
            KeyCode::Char('d') if key.modifiers.contains(KeyModifiers::CONTROL) && m.already_connected => {
                if let Some(store) = &self.store {
                    let _ = store.upsert_mcp_server(&m.id, &m.name, &m.transport, &m.command_or_url, None, false);
                }
                self.connect.connected_mcps.retain(|id| id != &m.id);
                if let Some(p) = self.state.plugins.iter_mut().find(|p| p.name == m.name) {
                    p.enabled = false;
                    p.memory_mib = 0.0;
                }
                self.state.status_toast = Some(format!("Disconnected {} (saved in quel.db)", m.name));
                return;
            }
            KeyCode::Enter => {
                let secret_ref = if !m.secret_input.trim().is_empty() {
                    let alias = format!("quel:mcp:{}", m.id);
                    if let Some(tx) = &self.dispatch_tx {
                        let _ = tx.send(BackendDispatch::SaveSecret {
                            alias: alias.clone(),
                            value: m.secret_input.trim().to_string(),
                        });
                    }
                    Some(alias)
                } else if m.requires_secret {
                    Some(format!("quel:mcp:{}", m.id))
                } else {
                    None
                };

                if let Some(store) = &self.store {
                    let _ = store.upsert_mcp_server(
                        &m.id,
                        &m.name,
                        &m.transport,
                        &m.command_or_url,
                        secret_ref.as_deref(),
                        true,
                    );
                }
                if !self.connect.connected_mcps.iter().any(|id| id == &m.id) {
                    self.connect.connected_mcps.push(m.id.clone());
                }
                if let Some(p) = self.state.plugins.iter_mut().find(|p| p.name == m.name) {
                    p.enabled = true;
                    p.memory_mib = 3.5;
                }
                let count = self.connect.connected_mcps.len();
                self.state.status_toast = Some(
                    check_mcp_bloat_warning(count).unwrap_or_else(|| {
                        format!(
                            "✓ Connected {} (saved in quel.db{})",
                            m.name,
                            if secret_ref.is_some() { " · token -> OS Keychain" } else { "" }
                        )
                    }),
                );
                return;
            }
            KeyCode::Backspace => {
                let target = if m.field_focus == 0 { &mut m.command_or_url } else { &mut m.secret_input };
                target.pop();
            }
            KeyCode::Char(c) if !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) => {
                let target = if m.field_focus == 0 { &mut m.command_or_url } else { &mut m.secret_input };
                target.push(c);
            }
            _ => {}
        }
        self.mcp_connect_modal = Some(m);
    }

    fn handle_connect_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('1') => self.connect.tab = ConnectTab::Colab,
            KeyCode::Char('2') => self.connect.tab = ConnectTab::VpsQuelBox,
            KeyCode::Char('3') => self.connect.tab = ConnectTab::McpMarketplace,
            _ => match self.connect.tab {
                ConnectTab::Colab => match key.code {
                    KeyCode::Char('g') => {
                        self.connect.colab_gpu_idx = (self.connect.colab_gpu_idx + 1) % 4;
                    }
                    KeyCode::Char('m') => {
                        self.connect.colab_oneshot = !self.connect.colab_oneshot;
                    }
                    KeyCode::Char('r') => {
                        if let Some(tx) = &self.dispatch_tx {
                            let _ = tx.send(BackendDispatch::ProbeColab);
                            self.state.status_toast = Some("Probing local google-colab-cli...".into());
                        }
                    }
                    KeyCode::Char('i') => {
                        let (bin, args) = colab_install_command();
                        self.pending_tty_handoff = Some((
                            bin.to_string(),
                            args.into_iter().map(str::to_string).collect(),
                        ));
                    }
                    KeyCode::Char('l') => {
                        let (bin, args) = colab_auth_command();
                        self.pending_tty_handoff = Some((
                            bin.to_string(),
                            args.into_iter().map(str::to_string).collect(),
                        ));
                    }
                    KeyCode::Char('b') => {
                        self.state.execution_backend = ExecutionBackend::ByoColabCli;
                        self.state.status_toast = Some("ExecutionBackend -> BYO Colab CLI (GPU Burst)".into());
                    }
                    _ => {}
                },
                ConnectTab::VpsQuelBox => match key.code {
                    KeyCode::Tab | KeyCode::Right => {
                        self.connect.vps_mode = (self.connect.vps_mode + 1) % 3;
                    }
                    KeyCode::Left => {
                        self.connect.vps_mode = (self.connect.vps_mode + 2) % 3;
                    }
                    KeyCode::Char('r') => {
                        if let Some(tx) = &self.dispatch_tx {
                            let _ = tx.send(BackendDispatch::DiscoverTailscale);
                            self.state.status_toast = Some("Scanning Tailscale Linux peers...".into());
                        }
                    }
                    KeyCode::Char('c') => {
                        let spec = QuelBoxSpec {
                            hostname: self.connect.vps_hostname.clone(),
                            ssh_user: "ubuntu".into(),
                            tailscale_authkey_placeholder: self.connect.vps_authkey.clone(),
                        };
                        let content = if self.connect.vps_mode == 1 {
                            generate_oracle_cloud_init(&spec)
                        } else {
                            generate_ssh_bootstrap_cmd(&self.connect.vps_user_host, None, &self.connect.vps_hostname)
                        };
                        let out_path = if self.connect.vps_mode == 1 {
                            "/tmp/quel-box-cloud-init.yaml"
                        } else {
                            "/tmp/quel-box-bootstrap.sh"
                        };
                        let _ = std::fs::write(out_path, content);
                        self.state.status_toast = Some(format!("Exported Quel Box setup to {out_path}"));
                    }
                    KeyCode::Char('b') => {
                        self.state.execution_backend = ExecutionBackend::SshRemote;
                        self.state.status_toast = Some("ExecutionBackend -> VPS / Quel Box (Tailscale SSH)".into());
                    }
                    _ => {}
                },
                ConnectTab::McpMarketplace => {
                    if self.connect.mcp_search_active {
                        match key.code {
                            KeyCode::Esc => {
                                self.connect.mcp_search.clear();
                                self.connect.mcp_search_active = false;
                                self.connect.mcp_cursor = 0;
                            }
                            KeyCode::Enter => {
                                self.connect.mcp_search_active = false;
                            }
                            KeyCode::Backspace => {
                                self.connect.mcp_search.pop();
                                self.connect.mcp_cursor = 0;
                            }
                            KeyCode::Char(c) if !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) => {
                                self.connect.mcp_search.push(c);
                                self.connect.mcp_cursor = 0;
                            }
                            _ => {}
                        }
                        return;
                    }
                    let items = filter_mcp_catalog(&self.connect.mcp_search, self.connect.mcp_category_filter);
                    match key.code {
                        KeyCode::Char('s') => {
                            self.connect.mcp_search_active = true;
                        }
                        KeyCode::Char('f') => {
                            self.connect.mcp_category_filter =
                                McpCatalogCategory::next_filter(self.connect.mcp_category_filter);
                            self.connect.mcp_cursor = 0;
                        }
                        KeyCode::Up | KeyCode::Char('k') => {
                            self.connect.mcp_cursor = self.connect.mcp_cursor.saturating_sub(1);
                        }
                        KeyCode::Down | KeyCode::Char('j') => {
                            if self.connect.mcp_cursor + 1 < items.len() {
                                self.connect.mcp_cursor += 1;
                            }
                        }
                        KeyCode::Enter | KeyCode::Char(' ') => {
                            if let Some(entry) = items.get(self.connect.mcp_cursor) {
                                self.open_mcp_connect_modal(entry.id);
                            }
                        }
                        _ => {}
                    }
                }
            },
        }
    }

    fn handle_folder_picker_key(&mut self, key: KeyEvent) {
        let Some(mut fp) = self.folder_picker.take() else {
            return;
        };
        match key.code {
            KeyCode::Esc => {
                self.state.status_toast = Some("Folder picker cancelled".into());
                return;
            }
            KeyCode::Up => fp.cursor = fp.cursor.saturating_sub(1),
            KeyCode::Down => {
                if fp.cursor + 1 < fp.entries.len() {
                    fp.cursor += 1;
                }
            }
            KeyCode::Left => fp.go_parent(),
            KeyCode::Char('~') => {
                if let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) {
                    fp.current_dir = home;
                    fp.filter.clear();
                    fp.refresh();
                }
            }
            KeyCode::Enter => fp.enter_selected(),
            KeyCode::Char(' ') => {
                let chosen = fp.current_dir.to_string_lossy().to_string();
                match fp.target {
                    FolderPickerTarget::CreateBotWorktree => {
                        if let Some(w) = &mut self.wizard {
                            w.worktree = chosen.clone();
                        }
                        self.state.status_toast = Some(format!("Selected worktree: {chosen}"));
                    }
                    FolderPickerTarget::AddProject => {
                        let name = fp
                            .current_dir
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| "project".into());
                        if !self.state.projects.iter().any(|p| p.path == chosen) {
                            self.state.projects.push(Project {
                                name: name.clone(),
                                path: chosen.clone(),
                                branch: "main".into(),
                                active_bots: 0,
                            });
                        }
                        self.state.status_toast = Some(format!("Added project folder: {name} ({chosen})"));
                    }
                }
                return;
            }
            KeyCode::Backspace => {
                if fp.filter.is_empty() {
                    fp.go_parent();
                } else {
                    fp.filter.pop();
                    fp.refresh();
                }
            }
            KeyCode::Char(c) => {
                fp.filter.push(c);
                fp.refresh();
            }
            _ => {}
        }
        self.folder_picker = Some(fp);
    }

    fn handle_skill_wizard_key(&mut self, key: KeyEvent) {
        let Some(mut sw) = self.skill_wizard.take() else {
            return;
        };
        if sw.created_path.is_some() {
            if matches!(key.code, KeyCode::Esc | KeyCode::Enter) {
                return;
            }
            self.skill_wizard = Some(sw);
            return;
        }
        match key.code {
            KeyCode::Esc => return,
            KeyCode::BackTab => {
                sw.step = sw.step.saturating_sub(1);
                sw.field_focus = 0;
            }
            KeyCode::Tab => {
                let field_count = if sw.step == 0 { 3 } else { 2 };
                sw.field_focus = (sw.field_focus + 1) % field_count;
            }
            KeyCode::Char(' ') | KeyCode::Char('g') if sw.step == 0 && sw.field_focus == 2 => {
                sw.save_global = !sw.save_global;
            }
            KeyCode::Enter => {
                if sw.step < 3 {
                    sw.step += 1;
                    sw.field_focus = 0;
                } else {
                    let draft = sw.to_draft();
                    let root = quel_core::skills::creator::default_skills_root(draft.save_global);
                    match create_skill_on_disk(&draft, &root) {
                        Ok(created) => {
                            self.state.skills.push(SkillItem {
                                name: created.slug.clone(),
                                pack: if draft.save_global { "global".into() } else { "project".into() },
                                enabled: true,
                                tokens_on_load: 30,
                                description: draft.description.clone(),
                            });
                            sw.created_path = Some(created.path.to_string_lossy().to_string());
                            sw.created_sha256 = Some(created.sha256);
                            self.state.status_toast = Some(format!("Created skill ${} + SHA-256 lockfile", created.slug));
                        }
                        Err(e) => {
                            self.state.status_toast = Some(format!("Failed saving skill: {e}"));
                        }
                    }
                }
            }
            KeyCode::Backspace => {
                let target = match (sw.step, sw.field_focus) {
                    (0, 0) => Some(&mut sw.name),
                    (0, 1) => Some(&mut sw.description),
                    (1, 0) => Some(&mut sw.triggers),
                    (1, 1) => Some(&mut sw.tools),
                    (2, 0) => Some(&mut sw.steps_text),
                    (2, 1) => Some(&mut sw.verification_check),
                    _ => None,
                };
                if let Some(t) = target {
                    t.pop();
                }
            }
            KeyCode::Char(c) if !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) => {
                let target = match (sw.step, sw.field_focus) {
                    (0, 0) => Some(&mut sw.name),
                    (0, 1) => Some(&mut sw.description),
                    (1, 0) => Some(&mut sw.triggers),
                    (1, 1) => Some(&mut sw.tools),
                    (2, 0) => Some(&mut sw.steps_text),
                    (2, 1) => Some(&mut sw.verification_check),
                    _ => None,
                };
                if let Some(t) = target {
                    t.push(c);
                }
            }
            _ => {}
        }
        self.skill_wizard = Some(sw);
    }

    fn handle_schedule_wizard_key(&mut self, key: KeyEvent) {
        let Some(mut w) = self.schedule_wizard.take() else {
            return;
        };
        if w.saved_summary.is_some() {
            if matches!(key.code, KeyCode::Esc | KeyCode::Enter) {
                return;
            }
            self.schedule_wizard = Some(w);
            return;
        }
        match key.code {
            KeyCode::Esc => return,
            KeyCode::Tab | KeyCode::Down => w.field_focus = (w.field_focus + 1) % 4,
            KeyCode::BackTab | KeyCode::Up => w.field_focus = (w.field_focus + 3) % 4,
            KeyCode::Char('c') | KeyCode::Char(' ') | KeyCode::Right | KeyCode::Left if w.field_focus == 3 => {
                w.target = w.target.next();
            }
            KeyCode::Enter => {
                let job = build_scheduled_job_from_nl(&w.bot_handle, &w.when_text, &w.prompt, w.persistent);
                if let Some(store) = &self.store {
                    let _ = store.upsert_scheduled_job(&job);
                }
                let quel_bin = std::env::current_exe()
                    .unwrap_or_else(|_| std::path::PathBuf::from("quel"));
                let sched = SystemdUserScheduler::new(SystemdUserScheduler::default_dir(), quel_bin);
                let _ = sched.write_units(&job);
                self.state.workflows.push(WorkflowLoop {
                    name: format!("Scheduled: {}", job.bot_handle),
                    owner: job.bot_handle.clone(),
                    schedule: job.on_calendar.clone(),
                    objective: job.prompt.clone(),
                    last_run: format!("Target: {}", w.target.label()),
                    active: true,
                });
                let summary = format!(
                    "Saved {} (OnCalendar={} · {})",
                    job.id,
                    job.on_calendar,
                    w.target.label()
                );
                self.state.status_toast = Some(summary.clone());
                w.saved_summary = Some(summary);
            }
            KeyCode::Backspace => {
                let target = match w.field_focus {
                    0 => Some(&mut w.bot_handle),
                    1 => Some(&mut w.when_text),
                    2 => Some(&mut w.prompt),
                    _ => None,
                };
                if let Some(t) = target {
                    t.pop();
                }
            }
            KeyCode::Char(c) => {
                let target = match w.field_focus {
                    0 => Some(&mut w.bot_handle),
                    1 => Some(&mut w.when_text),
                    2 => Some(&mut w.prompt),
                    _ => None,
                };
                if let Some(t) = target {
                    t.push(c);
                }
            }
            _ => {}
        }
        self.schedule_wizard = Some(w);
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
}
