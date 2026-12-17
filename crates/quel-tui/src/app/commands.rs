use super::*;

impl App {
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
                            || i.value
                                .trim_start_matches('@')
                                .to_lowercase()
                                .contains(&needle)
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
                    for p in [
                        "claude", "codex", "gemini", "devin", "kiro", "agy", "opencode", "ollama",
                    ] {
                        items.push(PopupOption {
                            value: p.into(),
                            hint: "Provider".into(),
                        });
                    }
                }
                items
            }
            ComposerPopupKind::Model => {
                let (list, is_live) = self.all_models_for_active_provider();
                let query = self.model_popup_query().unwrap_or_default();
                let tokens: Vec<String> = query
                    .split_whitespace()
                    .map(|t| t.to_lowercase())
                    .collect();
                list.into_iter()
                    .filter(|m| {
                        if tokens.is_empty() {
                            true
                        } else {
                            let lower = m.to_lowercase();
                            tokens.iter().all(|tok| lower.contains(tok))
                        }
                    })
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

    fn all_models_for_active_provider(&self) -> (Vec<String>, bool) {
        let key = canonical_provider_key(&self.active_provider);
        match self.synced_models.get(&key) {
            Some(v) if !v.is_empty() => (v.clone(), true),
            _ => (
                models_for_provider(&self.active_provider)
                    .into_iter()
                    .map(|s| s.to_string())
                    .collect(),
                false,
            ),
        }
    }

    /// Extract the live search filter after `@model` in the active composer line
    /// (e.g., `@model flash` -> `Some("flash")`, `@model` -> `Some("")`).
    pub fn model_popup_query(&self) -> Option<String> {
        let line = self.composer_lines.get(self.composer_row)?;
        let lower = line.to_lowercase();
        let idx = lower.rfind("@model")?;
        // Ensure `@model` starts at line start or after whitespace
        if idx > 0 && !line[..idx].chars().last().is_some_and(char::is_whitespace) {
            return None;
        }
        let rest = &line[idx + "@model".len()..];
        if rest.is_empty() {
            return Some(String::new());
        }
        if rest.starts_with(char::is_whitespace) {
            return Some(rest.trim_start().to_string());
        }
        None
    }

    /// Return `(matching_count, total_count)` for the active provider's model picker.
    pub fn model_popup_counts(&self) -> (usize, usize) {
        let (all, _) = self.all_models_for_active_provider();
        let total = all.len();
        let query = self.model_popup_query().unwrap_or_default();
        let tokens: Vec<String> = query
            .split_whitespace()
            .map(|t| t.to_lowercase())
            .collect();
        if tokens.is_empty() {
            return (total, total);
        }
        let matched = all
            .iter()
            .filter(|m| {
                let lower = m.to_lowercase();
                tokens.iter().all(|tok| lower.contains(tok))
            })
            .count();
        (matched, total)
    }

    pub fn filtered_slash_commands(&self) -> Vec<&'static SlashCommand> {
        let text = self.composer_text();
        let first_token = text.split_whitespace().next().unwrap_or("");
        filter_commands(first_token)
    }

    pub(super) fn apply_inline_popup_selection(&mut self, value: String) {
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
                    if let Some(line) = self.composer_lines.get_mut(self.composer_row) {
                        if let Some(pos) = line.rfind(|c: char| c.is_whitespace()) {
                            line.truncate(pos + 1);
                            line.push_str("@model ");
                        } else {
                            *line = "@model ".to_string();
                        }
                    }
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
                    // Bot @selection: if standalone, switch active bot + sync brain; if mid-sentence, keep `@bot ` for delegation
                    if let Some(line) = self.composer_lines.get_mut(self.composer_row) {
                        if let Some(pos) = line.rfind(|c: char| c.is_whitespace()) {
                            // Mid-sentence mention -> keep `@bot ` for inter-bot delegation
                            line.truncate(pos + 1);
                            line.push_str(&format!("{value} "));
                            self.state.status_toast =
                                Some(format!("Mentioned {value} for delegation"));
                            return;
                        } else {
                            // Standalone `@bot` switch -> clear input and sync brain
                            line.clear();
                        }
                    }
                    self.sync_active_brain_from_bot(&value);
                    self.state.status_toast = Some(format!(
                        "Active bot -> {value} ({}/{})",
                        self.active_provider, self.active_model
                    ));
                    return;
                }
            }
        }

        if let Some(line) = self.composer_lines.get_mut(self.composer_row) {
            if kind == ComposerPopupKind::Model {
                let lower = line.to_lowercase();
                if let Some(idx) = lower.rfind("@model") {
                    line.truncate(idx);
                } else if let Some(pos) = line.rfind(|c: char| c.is_whitespace()) {
                    line.truncate(pos + 1);
                } else {
                    line.clear();
                }
            } else if let Some(pos) = line.rfind(|c: char| c.is_whitespace()) {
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
                let key = canonical_provider_key(&value);
                self.active_provider = value.clone();
                self.active_model = self
                    .synced_models
                    .get(&key)
                    .and_then(|v| v.first().cloned())
                    .unwrap_or_else(|| default_model_for_provider(&value).to_string());
                self.persist_active_brain_to_bot();
                self.request_model_sync(&value);
                self.state.status_toast = Some(format!(
                    "Switched provider -> {} ({}) · saved",
                    self.active_provider, self.active_model
                ));
            }
            ComposerPopupKind::Model => {
                self.active_model = value.clone();
                self.persist_active_brain_to_bot();
                self.state.status_toast = Some(format!("Switched model -> {value} · saved"));
            }
            ComposerPopupKind::Effort => {
                self.active_effort = value.clone();
                self.persist_active_brain_to_bot();
                self.state.status_toast = Some(format!("Switched effort -> {value} · saved"));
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

    /// Update the live synced-models cache ONLY — never overwrite a bot's non-empty saved model.
    pub fn update_synced_models(&mut self, provider: String, models: Vec<String>) {
        if !models.is_empty() {
            let key = canonical_provider_key(&provider);
            if key == canonical_provider_key(&self.active_provider)
                && self.active_model.trim().is_empty()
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

    pub(super) fn sync_slash_popup(&mut self) {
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
        } else if self.model_popup_query().is_some() {
            if self.popup_kind != ComposerPopupKind::Model || !self.slash_popup_open {
                self.request_model_sync(&self.active_provider.clone());
            }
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
            if matches!(
                self.popup_kind,
                ComposerPopupKind::AtTrigger | ComposerPopupKind::Skill
            ) {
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
                    self.state.status_toast =
                        Some("Usage: /delete-bot @handle (or press x on a bot in Sidebar)".into());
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
                self.open_direct_chat(&handle);
                self.state.status_toast = Some(format!(
                    "Direct 1-on-1 chat with {handle} ({}/{})",
                    self.active_provider, self.active_model
                ));
            }
            "/team" | "/room" => {
                self.state.screen = Screen::TeamChat;
                self.state.status_toast =
                    Some("Team Chat · Press y/n/d on Main pane to approve".into());
            }
            "/approve" | "/diff" => {
                self.state.screen = Screen::Approve;
                self.focus = FocusPane::Main;
                self.state.status_toast =
                    Some("Approval & Diff Inspector · y=Approve n=Reject".into());
            }
            "/pty" | "/term" | "/playground" => {
                if let Some(a) = arg {
                    if a.eq_ignore_ascii_case("freebuff") {
                        self.spawn_playground("freebuff", "freebuff", vec![]);
                    } else if a.eq_ignore_ascii_case("shell") || a.eq_ignore_ascii_case("sh") {
                        let sh = crate::pty_manager::PtyManager::default_shell();
                        self.spawn_playground("shell", &sh, vec![]);
                    } else if a.starts_with('@') {
                        self.state.screen = Screen::Pty {
                            bot_handle: a.to_string(),
                        };
                        self.focus = FocusPane::Main;
                        self.state.status_toast = Some(
                            "Live Agent PTY Pane · Space to switch session · /pty shell or /pty freebuff for background playground".into(),
                        );
                    } else {
                        let extra_args: Vec<String> = parts.map(str::to_string).collect();
                        self.spawn_playground(a, a, extra_args);
                    }
                } else if let Some(first) = self.pty_manager.session_by_index(0).map(str::to_string)
                {
                    self.focus_playground(&first);
                } else {
                    let sh = crate::pty_manager::PtyManager::default_shell();
                    self.spawn_playground("shell", &sh, vec![]);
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
                self.state.status_toast =
                    Some("Multi-Select Skills · Space: check · a: all · n: /create-skill".into());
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
                self.connect.mcp_search_active = false;
                match arg.map(|s| s.to_lowercase()).as_deref() {
                    Some("higgsfield") => {
                        self.start_cloud_provider_auth(CloudProviderId::Higgsfield);
                        return;
                    }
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
                self.state.status_toast = Some(
                    "Unified /connect Wizard · [1] Colab · [2] VPS · [3] MCP Marketplace".into(),
                );
            }
            "/lessons" | "/agent-tube" | "/qlesson" => {
                self.state.screen = Screen::Lessons;
                self.focus = FocusPane::Main;
                self.state.status_toast = Some("AgentTube .qlesson Library (Phase 7)".into());
            }
            "/workflows" | "/loops" => {
                self.state.screen = Screen::Workflows;
                self.focus = FocusPane::Main;
                self.state.status_toast =
                    Some("Autonomous Objective Loops · Space to pause/resume".into());
            }
            "/market-yourself" | "/growth" => {
                self.state.screen = Screen::MarketYourself;
                self.focus = FocusPane::Main;
                self.state.status_toast =
                    Some("Market Yourself · Trend Radar + taste.rs + Buffer $0".into());
            }
            "/dev-studio" | "/studio" => {
                self.refresh_studio_assets();
                self.state.screen = Screen::DevStudio;
                self.focus = FocusPane::Main;
                if let Some(tx) = &self.dispatch_tx {
                    let _ = tx.send(BackendDispatch::ProbeCloudKeyStatuses);
                }
                self.state.status_toast = Some(format!(
                    "Dev Studio ({} assets) · [1]Brief [2]Bible [3]Storyboard [4]Render [5]Publish",
                    self.state.studio_assets.len()
                ));
            }
            "/raw-img" => {
                let mut idea_parts: Vec<&str> = Vec::new();
                if let Some(first) = arg {
                    idea_parts.push(first);
                }
                idea_parts.extend(parts);
                let idea = idea_parts.join(" ").trim().to_string();

                if idea.is_empty() {
                    self.focus = FocusPane::Composer;
                    self.composer_lines = vec!["/raw-img ".into()];
                    self.composer_row = 0;
                    self.slash_popup_open = false;
                    self.state.status_toast = Some(
                        "Type a raw image prompt after `/raw-img ` and press Enter to bypass Creative Director.".into(),
                    );
                } else {
                    if !matches!(
                        self.state.screen,
                        Screen::DirectChat { .. } | Screen::TeamChat
                    ) {
                        if let Some(bh) = self.resolved_active_bot() {
                            self.load_direct_history(&bh);
                            self.state.screen = Screen::DirectChat { bot_handle: bh };
                        } else {
                            self.state.screen = Screen::TeamChat;
                        }
                    }
                    let tid = match &self.state.screen {
                        Screen::DirectChat { bot_handle } => format!("direct:{bot_handle}"),
                        _ => "team".into(),
                    };
                    let user_msg = ChatMessage {
                        sender: "You".into(),
                        handle: "@you".into(),
                        timestamp: "just now".into(),
                        body: format!("/raw-img {idea}"),
                        thinking: None,
                        thinking_expanded: false,
                        tool_calls: Vec::new(),
                        duration_ms: None,
                        ask_card: None,
                        is_user: true,
                    };
                    self.push_message_to_thread(&tid, user_msg);
                    self.auto_follow = true;
                    if let Some(tx) = self.dispatch_tx.clone() {
                        let (turn_id, cancel) = self.allocate_turn_token();
                        let out_dir = self.active_project_dir().join(".quel/media/images");
                        let cancel_for_run = cancel.clone();
                        let _ = tx.send(BackendDispatch::GenerateImage {
                            turn_id,
                            cancel,
                            thread_id: tid.clone(),
                            prompt: idea.clone(),
                            provider: self.studio_image_provider,
                            out_dir,
                        });
                        self.active_turns += 1;
                        self.thread_runs.insert(
                            tid.clone(),
                            ThreadRunState::new(
                                self.studio_image_provider.label().into(),
                                None,
                                false,
                            )
                            .bind_turn(turn_id, cancel_for_run),
                        );
                        self.record_tool_started(
                            &tid,
                            "generate_image".into(),
                            format!("raw-img · {}", self.studio_image_provider.label()),
                        );
                        self.state.status_toast = Some(format!(
                            "Generating raw raster image via {}...",
                            self.studio_image_provider.label()
                        ));
                    } else {
                        self.state.status_toast =
                            Some("Connect live mode to run `/raw-img` image generation.".into());
                    }
                }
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
                    let director_prompt =
                        build_creative_director_prompt(kind, &idea, provider_label);
                    // Works in 1-on-1 DirectChat, TeamChat, or switches to active bot / TeamChat
                    if !matches!(
                        self.state.screen,
                        Screen::DirectChat { .. } | Screen::TeamChat
                    ) {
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
                self.state.status_toast =
                    Some("Providers · syncing live models (r: rescan · b: backend)".into());
            }
            "/mode" | "/perm" | "/permissions" => {
                if let Some(m) = arg.and_then(PermissionMode::from_str_loose) {
                    self.permission_mode = m;
                } else {
                    self.permission_mode = self.permission_mode.next();
                }
                self.state.status_toast = Some(format!(
                    "Permission mode -> {} (Alt+P to cycle · plan | approve-edits | auto | full)",
                    self.permission_mode.label()
                ));
            }
            "/settings" | "/config" => {
                self.state.screen = Screen::Settings;
                self.focus = FocusPane::Main;
                self.state.status_toast =
                    Some("Settings · Press b to toggle ExecutionBackend".into());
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
}
