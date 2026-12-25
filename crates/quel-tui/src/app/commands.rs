use super::*;

fn extract_aspect_ratio_token(prompt: &str) -> Option<String> {
    let low = prompt.to_ascii_lowercase();
    for token in ["16:9", "9:16", "4:5", "1:1", "2:1", "3:2", "3:1"] {
        if low.contains(token) {
            return Some(token.to_string());
        }
    }
    if low.contains("portrait") || low.contains("vertical") {
        return Some("4:5".to_string());
    }
    if low.contains("square") {
        return Some("1:1".to_string());
    }
    None
}

impl App {
    pub fn active_popup_options(&self) -> Vec<PopupOption> {
        let active_line = self
            .composer_lines
            .get(self.composer_row)
            .map(|s| s.as_str())
            .unwrap_or("");
        let last_tok = active_line.split_whitespace().last().unwrap_or("");
        match self.popup_kind {
            ComposerPopupKind::Slash => self
                .filtered_slash_commands()
                .into_iter()
                .map(|c| PopupOption {
                    value: c.name.to_string(),
                    hint: format!(
                        "[{}] {} {}",
                        c.group.label(),
                        c.args_hint,
                        c.description
                    ),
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
                let tokens: Vec<String> =
                    query.split_whitespace().map(|t| t.to_lowercase()).collect();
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
        let lower = line.to_ascii_lowercase();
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
        let tokens: Vec<String> = query.split_whitespace().map(|t| t.to_lowercase()).collect();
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
                        if truncate_after_last_whitespace(line) {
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
                    // Bot @selection: if standalone on single line (non-shared), switch active bot + sync brain;
                    // otherwise keep `@bot ` inline in the prompt (start, middle, or end of any line)
                    let is_shared =
                        self.active_thread_idx > 0 || matches!(self.state.screen, Screen::TeamChat);
                    let is_single_line = self.composer_lines.len() <= 1;
                    if let Some(line) = self.composer_lines.get_mut(self.composer_row) {
                        if truncate_after_last_whitespace(line) {
                            line.push_str(&format!("{value} "));
                            self.state.status_toast = Some(format!("Mentioned {value} in prompt"));
                            return;
                        } else if !is_single_line || is_shared {
                            line.clear();
                            line.push_str(&format!("{value} "));
                            self.state.status_toast = Some(format!("Mentioned {value} in prompt"));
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
                let lower = line.to_ascii_lowercase();
                if let Some(idx) = lower.rfind("@model") {
                    line.truncate(idx);
                } else if !truncate_after_last_whitespace(line) {
                    line.clear();
                }
            } else if !truncate_after_last_whitespace(line) {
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

    pub fn request_model_sync(&mut self, provider: &str) {
        let request_id = next_model_sync_request_id();
        if let Some(tx) = &self.dispatch_tx {
            let _ = tx.send(BackendDispatch::SyncModels {
                provider: canonical_provider_key(provider),
                request_id,
            });
        }
    }

    pub fn sync_all_detected_providers(&mut self) {
        let mut providers = Vec::new();
        for p in &self.state.providers {
            let key = canonical_provider_key(&p.name);
            if !providers.contains(&key) {
                providers.push(key);
            }
        }
        let active_key = canonical_provider_key(&self.active_provider);
        if !providers.contains(&active_key) {
            providers.push(active_key);
        }
        let requests: Vec<(String, u64)> = providers
            .into_iter()
            .map(|provider| (provider, next_model_sync_request_id()))
            .collect();
        if let Some(tx) = &self.dispatch_tx {
            let _ = tx.send(BackendDispatch::SyncAllModels { requests });
        }
    }

    /// Apply a model-sync report only if it is at least as new as the last applied report
    /// for this provider. Older slow replies must not overwrite newer fast replies.
    pub fn apply_synced_models_report(
        &mut self,
        provider: String,
        request_id: u64,
        models: Vec<String>,
        warning: Option<String>,
        source_summary: String,
    ) -> bool {
        let key = canonical_provider_key(&provider);
        let latest = self.model_sync_last_applied.entry(key).or_insert(0);
        if request_id < *latest {
            return false;
        }
        *latest = request_id;
        self.update_synced_models_report(provider, models, warning, source_summary);
        true
    }

    /// Apply a structured model-sync report: live models, warning, and source counts.
    pub fn update_synced_models_report(
        &mut self,
        provider: String,
        mut models: Vec<String>,
        warning: Option<String>,
        source_summary: String,
    ) {
        let key = canonical_provider_key(&provider);
        let mut dedup = Vec::new();
        for model in models.drain(..) {
            let m = model.trim();
            if !m.is_empty() && !dedup.iter().any(|x| x == m) {
                dedup.push(m.to_string());
            }
        }
        models = dedup;
        match &warning {
            Some(w) if !w.trim().is_empty() => {
                self.model_sync_warnings.insert(key.clone(), w.clone());
            }
            _ => {
                self.model_sync_warnings.remove(&key);
            }
        }
        if !source_summary.trim().is_empty() {
            self.model_sync_summaries
                .insert(key.clone(), source_summary);
        }
        self.update_synced_models(provider, models);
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
        self.slash_explicitly_selected = false;
        let text = self.composer_text();
        let active_line = self
            .composer_lines
            .get(self.composer_row)
            .map(|s| s.as_str())
            .unwrap_or("");
        let last_tok = active_line.split_whitespace().last().unwrap_or("");
        let trailing_space = active_line.ends_with(char::is_whitespace);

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


    fn dispatch_local_or_http_image(&mut self, raw_args: &str, label: &str) {
        let mut prompt = raw_args.trim();
        let mut provider = self.studio_image_provider;
        if let Some(rest) = prompt.strip_prefix("--local ") {
            prompt = rest.trim();
            provider = ImageGenProvider::LocalSvg;
        }
        if prompt.is_empty() {
            self.state.status_toast = Some("Image prompt is empty".into());
            return;
        }
        if !matches!(self.state.screen, Screen::DirectChat { .. } | Screen::TeamChat) {
            if let Some(bh) = self.resolved_active_bot() {
                self.load_direct_history(&bh);
                self.state.screen = Screen::DirectChat { bot_handle: bh };
            } else {
                self.state.screen = Screen::TeamChat;
            }
        }
        self.active_modal = None;
        let tid = match &self.state.screen {
            Screen::DirectChat { bot_handle } => self.active_thread_key_for_bot(bot_handle),
            _ => "team".into(),
        };
        let reference_images = self.reference_images_for_prompt(&tid, prompt);
        self.record_composer_attachments_as_artifacts(&tid, prompt);
        let aspect_ratio = extract_aspect_ratio_token(prompt);
        let user_msg = ChatMessage {
            sender: "You".into(),
            handle: "@you".into(),
            timestamp: "just now".into(),
            body: format!("/{label} {raw_args}"),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: true,
        };
        self.push_message_to_thread(&tid, user_msg);
        let placeholder_idx = self.push_studio_job_placeholder(&tid, "Image Studio", "@studio");
        let job = super::ActiveStudioJob::new_image(tid.clone(), placeholder_idx, provider.label());
        self.active_studio_job = Some(job);
        self.sync_studio_job_message();
        self.auto_follow = true;
        if let Some(tx) = self.dispatch_tx.clone() {
            let (turn_id, cancel) = self.allocate_turn_token();
            let project_dir = self.active_project_dir();
            let out_dir = project_dir.join(".quel/media/images");
            let cancel_for_run = cancel.clone();
            let sent = tx
                .send(BackendDispatch::GenerateImage {
                    turn_id,
                    cancel,
                    thread_id: tid.clone(),
                    prompt: prompt.to_string(),
                    provider,
                    out_dir,
                    project_dir,
                    reference_images,
                    aspect_ratio,
                })
                .is_ok();
            if !sent {
                self.state.status_toast = Some("Image backend is not available".into());
                return;
            }
            self.last_dispatched_image_meta.insert(
                tid.clone(),
                (prompt.to_string(), label.to_string(), provider.label().to_string()),
            );
            self.thread_runs.insert(
                turn_id,
                ThreadRunState::new(provider.label().into(), None, false)
                    .with_target(tid.clone(), "@studio", None)
                    .bind_turn(turn_id, cancel_for_run),
            );
            self.record_tool_started_for_turn(
                turn_id,
                &tid,
                "generate_image".into(),
                format!("{label} · {}", provider.label()),
            );
            self.state.status_toast = Some(format!(
                "Generating {label} image via {}...",
                provider.label()
            ));
        } else {
            self.state.status_toast = Some(format!(
                "Directed {label} prompt ready (connect live mode to render)"
            ));
        }
    }

    /// Execute a slash command. Returns `true` when the command pre-filled the composer
    /// with a template that the caller must preserve instead of clearing.
    pub fn execute_slash_command(&mut self, raw: &str) -> bool {
        let trimmed = raw.trim();
        let cmd = trimmed
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_lowercase();
        if quel_core::command_is_destructive(trimmed) {
            self.pending_destructive_command = Some(trimmed.to_string());
            self.state.status_toast = Some(format!("Confirm destructive command `{cmd}`? [y/N]"));
            return false;
        }
        self.execute_confirmed_slash_command(trimmed)
    }

    /// Execute a confirmed slash command. Returns `true` when the composer was intentionally
    /// pre-filled with a command template and should not be cleared by the caller.
    pub fn execute_confirmed_slash_command(&mut self, raw: &str) -> bool {
        let trimmed = raw.trim();
        let original_cmd = trimmed
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_lowercase();

        if let Some(phase) = quel_core::command_stub_phase(&original_cmd) {
            self.state.status_toast = Some(format!(
                "`{original_cmd}` is a {phase} stub and is not implemented yet"
            ));
            return false;
        }
        let rewritten = quel_core::rewrite_slash_line(trimmed);
        let mut parts = rewritten.split_whitespace();
        let canonical = parts.next().unwrap_or("").to_lowercase();
        let arg = parts.next();
        if let Some(phase) = quel_core::command_stub_phase(&canonical) {
            self.state.status_toast = Some(format!(
                "`{original_cmd}` is a {phase} stub and is not implemented yet"
            ));
            return false;
        }

        // Utility screens open as modals over chat: keep the chat scroll position intact.
        if !quel_core::command_opens_modal(&original_cmd) {
            self.main_scroll = 0;
            self.auto_follow = true;
        }
        self.list_cursor = 0;
        let mut keep_composer = false;

        // `/kiro login`, `/grok login`, ... or `/login <agent>`.
        let login_candidate = if canonical == "/login" {
            Some(
                arg.map(str::to_string)
                    .unwrap_or_else(|| self.active_provider.clone()),
            )
        } else if arg.is_some_and(|a| a.eq_ignore_ascii_case("login"))
            && quel_core::resolve_command_alias(&original_cmd).is_none()
        {
            Some(original_cmd.trim_start_matches('/').to_string())
        } else {
            None
        };
        if let Some(name) = login_candidate {
            self.start_agent_login(&name);
            return false;
        }

        match canonical.as_str() {
            "/agent" | "/create-bot" => {
                self.open_wizard(arg);
                self.state.status_toast = Some(format!("Launched interactive {canonical} wizard"));
            }
            "/spawn" => {
                let role_arg = arg.unwrap_or("").trim();
                let rest: Vec<&str> = parts.collect();
                let task = rest.join(" ").trim().to_string();
                if role_arg.is_empty() {
                    self.state.status_toast = Some(
                        "Usage: /spawn <role> <task> (e.g. /spawn reviewer audit src/)".into(),
                    );
                } else {
                    let bot = self.quick_spawn_specialist_bot(role_arg, None);
                    let handle = bot.handle.clone();
                    if task.is_empty() {
                        self.state.status_toast = Some(format!(
                            "Spawned {} {handle} ({})",
                            bot.resolved_avatar(),
                            bot.role.label()
                        ));
                    } else {
                        self.send_chat_message(format!("{handle} {task}"));
                    }
                }
            }
            "/delete-bot" => {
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
            "/clear" => {
                if original_cmd == "/reset" {
                    if let Some(tid) = self.focused_thread_id()
                        && self.has_running_turn_in_thread(&tid)
                    {
                        self.cancel_thread_turn(&tid);
                    }
                    self.clear_active_chat_messages();
                    self.state.status_toast = Some("Reset current session".into());
                } else {
                    self.clear_active_chat_messages();
                    self.state.status_toast = Some("Cleared current chat messages".into());
                }
            }
            "/chat" => {
                self.active_modal = None;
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
            "/thread" => {
                let sub = arg.map(|s| s.to_lowercase());
                let rest: Vec<&str> = parts.collect();
                let tail = rest.join(" ");
                match sub.as_deref() {
                    Some("clear") => {
                        self.clear_active_chat_messages();
                        self.state.status_toast = Some("Cleared current chat messages".into());
                    }
                    Some("reset") => {
                        if let Some(tid) = self.focused_thread_id()
                            && self.has_running_turn_in_thread(&tid)
                        {
                            self.cancel_thread_turn(&tid);
                        }
                        self.clear_active_chat_messages();
                        self.state.status_toast = Some("Reset current session".into());
                    }
                    Some("new") | Some("create") | Some("branch") => {
                        let title = if tail.trim().is_empty() {
                            None
                        } else {
                            Some(tail.as_str())
                        };
                        self.create_workspace_thread(title);
                    }
                    Some("switch") | Some("go") | Some("select") => {
                        if tail.trim().is_empty() {
                            self.thread_switcher_cursor = self.active_thread_idx;
                            self.thread_switcher_open = true;
                        } else {
                            self.switch_workspace_thread(&tail);
                        }
                    }
                    Some("rename") => {
                        self.rename_active_workspace_thread(&tail);
                    }
                    Some("list") | None => {
                        self.thread_switcher_cursor = self.active_thread_idx;
                        self.thread_switcher_open = true;
                        self.state.status_toast = Some(format!(
                            "Workspace threads ({}) · ↑↓ Enter to switch",
                            self.workspace_threads.len()
                        ));
                    }
                    Some(other) => {
                        self.switch_workspace_thread(other);
                    }
                }
            }
            "/team" => {
                self.active_modal = None;
                self.state.screen = Screen::TeamChat;
                self.state.status_toast =
                    Some("Team Chat · Press y/n/d on Main pane to approve".into());
            }
            "/approve" => {
                self.state.screen = Screen::Approve;
                self.focus = FocusPane::Main;
                self.state.status_toast =
                    Some("Approval & Diff Inspector · y=Approve n=Reject".into());
            }
            "/pty" => {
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
            "/board" => {
                self.open_modal(Screen::Board);
                self.state.status_toast = Some("Kanban Org Board · WIP leases active".into());
            }
            "/vault" => {
                self.open_modal(Screen::Vault);
                self.state.status_toast = Some("Docs Vault · RepoSpine semantic index".into());
            }
            "/plugins" => {
                self.open_modal(Screen::Plugins);
                self.state.status_toast = Some("MCP Plugins · Space/Enter to toggle server".into());
            }
            "/skills" => {
                let rest: Vec<&str> = parts.collect();
                let lessons = arg.is_some_and(|a| a.eq_ignore_ascii_case("list"))
                    && rest.iter().any(|a| *a == "--lessons");
                if lessons {
                    self.open_modal(Screen::Lessons);
                    self.state.status_toast = Some("AgentTube .qlesson Library (Phase 7)".into());
                } else {
                    self.open_modal(Screen::Skills);
                    self.state.status_toast = Some(
                        "Multi-Select Skills · Space: check · a: all · n: /create-skill".into(),
                    );
                }
            }
            "/create-skill" => {
                self.skill_wizard = Some(CreateSkillWizard::new(arg));
                self.state.status_toast = Some("Opened 4-step /create-skill wizard".into());
            }
            "/schedule" => {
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
            "/connect" => {
                self.connect.mcp_search_active = false;
                let mut studio_hint = None;
                match arg.map(|s| s.to_lowercase()).as_deref() {
                    Some("vps") | Some("box") => self.connect.tab = ConnectTab::VpsQuelBox,
                    Some("mcp") | Some("market") => {
                        self.connect.tab = ConnectTab::McpMarketplace;
                        studio_hint = Some(quel_core::companion::mcp_connect_hint());
                    }
                    _ => {}
                }
                self.open_modal(Screen::Connect);
                if let Some(tx) = &self.dispatch_tx {
                    let _ = tx.send(BackendDispatch::DiscoverTailscale);
                }
                self.state.status_toast = Some(studio_hint.unwrap_or_else(|| {
                    "Unified /connect Wizard · [1] VPS · [2] MCP Marketplace (use `/connect mcp` for quel-studio hint)".into()
                }));
            }
            "/lessons" => {
                self.open_modal(Screen::Lessons);
                self.state.status_toast = Some("AgentTube .qlesson Library (Phase 7)".into());
            }
            "/workflows" => {
                self.open_modal(Screen::Workflows);
                self.state.status_toast =
                    Some("Autonomous Objective Loops · Space to pause/resume".into());
            }
            "/capture" => {
                let rest: Vec<&str> = parts.collect();
                let raw_path = arg
                    .map(|a| if rest.is_empty() { a.to_string() } else { format!("{a} {}", rest.join(" ")) })
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if raw_path.is_empty() {
                    self.state.status_toast =
                        Some("Usage: /capture <plan.json> — loads the exact plan for approval in Dev Studio".into());
                } else {
                    let mut path = std::path::PathBuf::from(&raw_path);
                    if path.is_relative() && !path.exists() {
                        let alt = self.active_project_dir().join(&path);
                        if alt.exists() {
                            path = alt;
                        }
                    }
                    match quel_core::CapturePlan::load(&path) {
                        Ok(plan) => {
                            self.capture_plan = Some(plan);
                            self.open_modal(Screen::DevStudio);
                            self.state.status_toast = Some(
                                "Capture plan loaded — review exact plan, press [y] approve · [m] manual-guided · [n]/Esc cancel".into(),
                            );
                        }
                        Err(e) => {
                            self.state.status_toast = Some(format!("Capture plan failed to load: {e}"));
                        }
                    }
                }
            }
            "/dev-studio" => {
                self.refresh_studio_images();
                self.open_modal(Screen::DevStudio);
                self.state.status_toast = Some(format!(
                    "Dev Studio · Image model: {} · [i] change model · [o] open media · [d] images folder",
                    self.studio_image_provider.label()
                ));
            }
            "/imggen" => {
                let rest: Vec<&str> = parts.collect();
                let raw_args = arg
                    .map(|a| if rest.is_empty() { a.to_string() } else { format!("{a} {}", rest.join(" ")) })
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if raw_args.is_empty() {
                    self.focus = FocusPane::Composer;
                    self.composer_lines = vec!["/imggen ".into()];
                    self.composer_row = 0;
                    self.slash_popup_open = false;
                    keep_composer = true;
                    self.state.status_toast = Some(
                        "Usage: /imggen <prompt> or /imggen <launch_pack.json>".into(),
                    );
                } else if raw_args.ends_with(".json")
                    && let Some((_file, launch_path)) = raw_args
                        .split_whitespace()
                        .find(|tok| tok.ends_with(".json"))
                        .map(|p| (p, std::path::PathBuf::from(p)))
                {
                    let out = self.active_project_dir().join(".quel/media/studio");
                    match quel_core::companion::run_launch_pack(&launch_path, &out) {
                        Ok(stdout) => {
                            self.state.status_toast = Some(format!(
                                "quel-studio finished: {}",
                                stdout.lines().last().unwrap_or("ok")
                            ));
                        }
                        Err(err) => {
                            self.state.status_toast = Some(format!("quel-studio: {err}"));
                        }
                    }
                } else {
                    self.dispatch_local_or_http_image(&raw_args, "imggen");
                }
            }
            "/rawimage" => {
                let rest: Vec<&str> = parts.collect();
                let raw_args = arg
                    .map(|a| if rest.is_empty() { a.to_string() } else { format!("{a} {}", rest.join(" ")) })
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if raw_args.is_empty() {
                    self.focus = FocusPane::Composer;
                    self.composer_lines = vec!["/rawimage ".into()];
                    self.composer_row = 0;
                    self.slash_popup_open = false;
                    keep_composer = true;
                    self.state.status_toast = Some("Usage: /rawimage <prompt>".into());
                } else {
                    self.dispatch_local_or_http_image(&raw_args, "rawimage");
                }
            }
            "/videogen" => {
                let rest: Vec<&str> = parts.collect();
                if arg.is_some_and(|a| a == "--studio") {
                    self.refresh_studio_images();
                    self.open_modal(Screen::DevStudio);
                    self.state.status_toast = Some(format!(
                        "Dev Studio · Image model: {} · [i] change model · [o] open media · [d] images folder",
                        self.studio_image_provider.label()
                    ));
                } else if arg.is_some_and(|a| a.eq_ignore_ascii_case("capture")) {
                    let raw_path = rest.join(" ").trim().to_string();
                    if raw_path.is_empty() {
                        self.state.status_toast =
                            Some("Usage: /capture <plan.json> — loads the exact plan for approval in Dev Studio".into());
                    } else {
                        let mut path = std::path::PathBuf::from(&raw_path);
                        if path.is_relative() && !path.exists() {
                            let alt = self.active_project_dir().join(&path);
                            if alt.exists() {
                                path = alt;
                            }
                        }
                        match quel_core::CapturePlan::load(&path) {
                            Ok(plan) => {
                                self.capture_plan = Some(plan);
                                self.open_modal(Screen::DevStudio);
                                self.state.status_toast = Some(
                                    "Capture plan loaded — review exact plan, press [y] approve · [m] manual-guided · [n]/Esc cancel".into(),
                                );
                            }
                            Err(e) => {
                                self.state.status_toast = Some(format!("Capture plan failed to load: {e}"));
                            }
                        }
                    }
                } else {
                let (raw_mode, raw_path) = if let Some(first) = arg {
                    (first.to_string(), rest.join(" "))
                } else {
                    (String::new(), String::new())
                };
                let raw_mode = raw_mode.trim();
                if raw_mode.is_empty() {
                    self.focus = FocusPane::Composer;
                    self.composer_lines = vec!["/videogen:".into()];
                    self.composer_row = 0;
                    self.slash_popup_open = false;
                    keep_composer = true;
                    self.state.status_toast = Some(
                        "Usage: /videogen:<x-launch|reels-short|landing-loop|technical|youtube-explainer|changelog|documentary|concept> [storyboard.json]".into(),
                    );
                } else if let Some(blueprint) = {
                    // Canonicalize aliases first so load_blueprint never eprintln!s into the TUI.
                    let (canonical, _) = quel_core::video::resolve_mode_alias(raw_mode);
                    quel_core::video::load_blueprint(&canonical, Some(&self.active_project_dir())).ok()
                } {
                    let mode = quel_core::video::video_mode_for_blueprint(&blueprint.id);
                    let blueprint_id = blueprint.id.clone();
                    if self.video_render_active {
                        self.state.status_toast = Some(
                            "Video render already running · wait for it to finish".into(),
                        );
                    } else {
                        let current_project = self.active_project_dir();
                        let analysis = analyze_video_prompt(raw_path.trim(), &current_project, &self.state.projects);
                        let project_dir = analysis.project_dir.clone();
                        if video_arg_is_prompt(&project_dir, raw_path.trim()) {
                            self.start_video_planning(
                                mode,
                                blueprint.clone(),
                                raw_path.trim(),
                                project_dir,
                                analysis.target_url.clone(),
                                analysis.summary(),
                            );
                        } else {
                            match resolve_video_storyboard(&project_dir, raw_path.trim(), mode, analysis.target_url.clone()) {
                                Ok(storyboard) => self.dispatch_video_render(
                                    mode,
                                    &blueprint_id,
                                    storyboard,
                                    project_dir,
                                    Vec::new(),
                                    &analysis.summary(),
                                ),
                                Err(err) => self.state.status_toast = Some(err),
                            }
                        }
                    }
                } else {
                    self.state.status_toast = Some(format!(
                        "Unknown video mode `{raw_mode}` · use /videogen:x-launch, reels-short, landing-loop, technical, youtube-explainer, changelog, documentary, or concept (aliases: marketing, presenter)"
                    ));
                }
                }
            }

            "/lab" => {
                self.state.screen = Screen::Lab;
                self.focus = FocusPane::Main;
                self.state.status_toast = Some("ModelCheck A/B Arena & quel-rea Explorer".into());
            }
            "/providers" => {
                self.open_modal(Screen::Providers);
                self.sync_all_detected_providers();
                self.state.status_toast =
                    Some("Providers · syncing live models (r: rescan · b: backend)".into());
            }
            "/mode" => {
                let next = arg
                    .and_then(PermissionMode::from_str_loose)
                    .unwrap_or_else(|| self.permission_mode.next());
                self.set_permission_mode(next);
                self.state.status_toast = Some(format!(
                    "Permission mode -> {} (Shift+Tab / Alt+P to cycle · plan | manual | auto-accept-edits | full-access)",
                    self.permission_mode.label()
                ));
            }
            "/settings" => {
                self.open_modal(Screen::Settings);
                self.state.status_toast =
                    Some("Settings · Press b to toggle ExecutionBackend".into());
            }
            "/sandbox" => {
                let sub = arg.map(|s| s.trim()).unwrap_or("");
                let sub_lower = sub.to_ascii_lowercase();
                if sub_lower == "hosts" {
                    let proj = self.active_project_dir().to_string_lossy().into_owned();
                    let summary = if let Some(store) = &self.store {
                        let pairs = list_workspace_warden_allow_hosts(store, &proj);
                        if pairs.is_empty() {
                            "No custom workspace Warden hosts saved.".to_string()
                        } else {
                            pairs
                                .into_iter()
                                .map(|(rt, hs)| format!("{rt}: {}", hs.join(", ")))
                                .collect::<Vec<_>>()
                                .join(" · ")
                        }
                    } else {
                        "No SQLite store active.".to_string()
                    };
                    self.state.status_toast = Some(summary);
                } else if sub_lower == "clear" {
                    let proj = self.active_project_dir().to_string_lossy().into_owned();
                    if let Some(store) = &self.store {
                        let _ = clear_workspace_warden_allow_hosts(store, &proj, None);
                    }
                    self.workspace_warden_allow_hosts.clear();
                    self.state.status_toast =
                        Some("Cleared all saved workspace Warden egress hosts".into());
                } else if let Some(mode) = SandboxNetworkMode::from_str_loose(sub) {
                    self.sandbox_network_mode = mode;
                    if let Some(store) = &self.store {
                        let _ = save_sandbox_network_mode(store, mode);
                    }
                    self.state.status_toast =
                        Some(format!("Sandbox network mode -> {}", mode.label()));
                } else {
                    self.state.status_toast = Some(format!(
                        "Sandbox: {} · use `/sandbox dev`, `/sandbox strict`, `/sandbox hosts`, or `/sandbox clear`",
                        self.sandbox_network_mode.label()
                    ));
                }
            }
            "/home" => {
                self.state.screen = Screen::Entry;
                self.state.status_toast = Some("Entry Screen".into());
            }
            "/help" => {
                self.help_open = true;
            }
            _ => {
                self.state.status_toast =
                    Some(format!("Unknown command: {original_cmd} (try /help)"));
            }
        }
        keep_composer
    }

    /// Open the in-Quel browser/device login modal for an agent.
    pub fn start_agent_login(&mut self, raw_name: &str) {
        let name = raw_name.trim().trim_start_matches('/').trim_start_matches('@');
        let Some(spec) = quel_core::agent_login_spec(name) else {
            self.state.status_toast = Some(format!(
                "In-app login is not available for `{name}`. Supported: {}",
                quel_core::supported_agent_login_names()
            ));
            return;
        };
        if let Some(tx) = &self.dispatch_tx {
            if let Some(old) = self.agent_login_prompt.take()
                && !old.done
            {
                let _ = tx.send(BackendDispatch::CancelAgentLogin { agent: old.agent });
            }
            let cancel = CancellationToken::new();
            let _ = tx.send(BackendDispatch::StartAgentLogin {
                agent: spec.agent.to_string(),
                cancel,
            });
            self.toast_expires_at = None;
            self.state.status_toast = Some(format!("Opening {} login in browser...", spec.label));
            self.agent_login_prompt = Some(AgentLoginPrompt {
                agent: spec.agent.to_string(),
                label: spec.label.to_string(),
                auth_url: None,
                user_code: None,
                input: String::new(),
                input_hint: spec.input_hint.to_string(),
                paste_code: spec.paste_code,
                status_line: format!("Starting {} login and waiting for the sign-in URL...", spec.label),
                opened_browser: false,
                done: false,
                ok: false,
            });
        } else {
            self.state.status_toast = Some(format!(
                "{} login needs live mode (not demo).",
                spec.label
            ));
        }
    }

    pub fn apply_agent_login_update(
        &mut self,
        agent: &str,
        url: Option<String>,
        code: Option<String>,
        status: String,
    ) {
        let Some(prompt) = self.agent_login_prompt.as_mut() else {
            return;
        };
        if prompt.agent != agent || prompt.done {
            return;
        }
        let mut opened_now = false;
        if let Some(new_url) = url
            && prompt.auth_url.as_deref() != Some(new_url.as_str())
        {
            prompt.auth_url = Some(new_url.clone());
            prompt.opened_browser = quel_core::open_agent_login_url(&new_url).is_ok();
            opened_now = true;
        }
        if let Some(new_code) = code
            && !new_code.trim().is_empty()
        {
            prompt.user_code = Some(new_code);
        }
        if opened_now {
            let action = if prompt.paste_code {
                "Browser opened. Finish there, then paste the code below and press Enter."
            } else if let Some(code) = &prompt.user_code {
                prompt.status_line = format!(
                    "Browser opened. Enter code {code} in the browser to finish."
                );
                self.state.status_toast = Some(prompt.status_line.clone());
                return;
            } else {
                "Browser opened. Finish sign-in in your browser."
            };
            prompt.status_line = action.to_string();
        } else if !status.trim().is_empty() {
            prompt.status_line = status;
        }
        self.state.status_toast = Some(prompt.status_line.clone());
    }

    pub fn apply_agent_login_finished(&mut self, agent: &str, ok: bool, status: &str) {
        let Some(prompt) = self.agent_login_prompt.as_mut() else {
            return;
        };
        if prompt.agent != agent {
            return;
        }
        prompt.done = true;
        prompt.ok = ok;
        prompt.status_line = status.to_string();
        self.state.status_toast = Some(status.to_string());
    }

    fn clear_active_chat_messages(&mut self) {
        match &self.state.screen {
            Screen::DirectChat { bot_handle } => {
                let tid = self.active_thread_key_for_bot(bot_handle);
                self.state.direct_messages.clear();
                self.thread_messages_cache.remove(&tid);
            }
            Screen::TeamChat => {
                self.state.team_messages.clear();
                self.thread_messages_cache.remove("team");
            }
            _ => {
                self.state.direct_messages.clear();
            }
        }
    }

    fn push_studio_job_placeholder(&mut self, tid: &str, sender: &str, handle: &str) -> usize {
        let msg = ChatMessage {
            sender: sender.into(),
            handle: handle.into(),
            timestamp: "just now".into(),
            body: String::new(),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: false,
        };
        let len_before = match &self.state.screen {
            Screen::DirectChat { .. } => self.state.direct_messages.len(),
            _ => self.state.team_messages.len(),
        };
        self.push_message_to_thread(tid, msg);
        len_before
    }

    pub fn sync_studio_job_message(&mut self) {
        let spinner = self.spinner_glyph();
        let workspace_root = self.active_project_dir();
        let Some(job) = &self.active_studio_job else {
            return;
        };
        let body = job.render_markdown_in_workspace(spinner, Some(&workspace_root));
        let tool_calls = job.tool_calls.clone();
        let tid = job.thread_id.clone();
        let idx = job.msg_idx;
        let elapsed = Some(job.started_at.elapsed().as_millis() as u64);
        if let Some(msgs) = self.thread_messages_cache.get_mut(&tid)
            && let Some(msg) = msgs.get_mut(idx)
        {
            msg.body = body.clone();
            msg.tool_calls = tool_calls.clone();
            msg.duration_ms = elapsed;
        }
        let target_list = if tid == "team" {
            &mut self.state.team_messages
        } else {
            &mut self.state.direct_messages
        };
        if let Some(msg) = target_list.get_mut(idx) {
            msg.body = body;
            msg.tool_calls = tool_calls;
            msg.duration_ms = elapsed;
        }
    }

    pub fn apply_studio_event(&mut self, event: quel_core::RenderEvent) {
        if let Some(job) = &mut self.active_studio_job {
            job.apply_event(&event);
            self.sync_studio_job_message();
        }
    }

    pub fn on_video_render_finished(&mut self, ok: bool, message: String) {
        self.video_render_active = false;
        let clean_msg = super::sanitize_footer_paths(&message);
        if let Some(job) = &mut self.active_studio_job
            && job.kind == super::StudioJobKind::Video
        {
            job.finished = true;
            job.ok = ok;
            if ok {
                if let Some(path) = message.split("saved to ").nth(1) {
                    job.output_path = Some(path.trim().to_string());
                }
            } else {
                for step in &mut job.steps {
                    if step.status == super::StudioStepStatus::Active {
                        step.status = super::StudioStepStatus::Failed;
                        step.detail = Some(clean_msg.clone());
                    }
                }
                for tc in &mut job.tool_calls {
                    if tc.ok.is_none() {
                        tc.ok = Some(false);
                    }
                }
            }
            self.sync_studio_job_message();
        }
        if ok {
            self.refresh_studio_images();
            self.open_modal(Screen::DevStudio);
            self.state.status_toast = Some(format!("{clean_msg} · press [o] to open"));
        } else {
            self.state.status_toast = Some(clean_msg);
        }
    }

    /// Open the completed active studio job's exact `output_path` via the OS
    /// opener, surfacing a clean inline error if the file no longer exists.
    pub fn open_active_studio_output(&mut self) -> Result<String, String> {
        let Some(path) = self
            .active_studio_job
            .as_ref()
            .and_then(|j| j.output_path.clone())
        else {
            let err = "No studio output path recorded yet.".to_string();
            self.state.status_toast = Some(err.clone());
            return Err(err);
        };
        if !std::path::Path::new(&path).exists() {
            let err = format!("Output file no longer exists: {path}");
            self.state.status_toast = Some(err.clone());
            return Err(err);
        }
        match crate::clipboard::open_media_detached(&path) {
            Ok(opener) => {
                let openable =
                    super::format_openable_output_path(&path, Some(&self.active_project_dir()));
                self.state.status_toast = Some(format!("Opened `{openable}` with {opener}"));
                Ok(path)
            }
            Err(e) => {
                let err = format!("Could not open `{path}`: {e}");
                self.state.status_toast = Some(err.clone());
                Err(err)
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct PromptAnalysis {
    pub project_dir: std::path::PathBuf,
    pub matched_local_project: bool,
    pub target_url: Option<String>,
    pub github_url: Option<String>,
}

impl PromptAnalysis {
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if let Some(name) = self.project_dir.file_name().and_then(|n| n.to_str()) {
            let tag = if self.matched_local_project { "local" } else { "active" };
            parts.push(format!("project={name} ({tag})"));
        }
        if let Some(gh) = &self.github_url {
            parts.push(format!("github={gh}"));
        } else if let Some(url) = &self.target_url {
            parts.push(format!("url={url}"));
        }
        if parts.is_empty() {
            "analyzed prompt".into()
        } else {
            parts.join(" · ")
        }
    }
}

/// Analyze a video prompt BEFORE rendering: extract any website/GitHub URL
/// and match a local project folder on the user's PC or workspace list.
pub fn analyze_video_prompt(
    prompt: &str,
    current_project: &std::path::Path,
    known_projects: &[quel_core::Project],
) -> PromptAnalysis {
    let mut target_url: Option<String> = None;
    let mut github_url: Option<String> = None;
    for raw_tok in prompt.split_whitespace() {
        let tok = raw_tok.trim_matches(|c: char| matches!(c, ',' | ';' | ')' | '(' | '"' | '\'' | '<' | '>'));
        if tok.starts_with("http://") || tok.starts_with("https://") {
            let trimmed = tok.trim_end_matches('.');
            if trimmed.to_ascii_lowercase().contains("github.com/") && github_url.is_none() {
                github_url = Some(trimmed.to_string());
            }
            if target_url.is_none() {
                target_url = Some(trimmed.to_string());
            }
        }
    }
    let repo_hint = github_url.as_deref().and_then(|u| {
        u.split("github.com/").nth(1).and_then(|rest| {
            let mut segs = rest.split('/').filter(|s| !s.is_empty());
            let _owner = segs.next()?;
            let repo = segs.next()?.trim_end_matches(".git");
            (!repo.is_empty()).then(|| repo.to_ascii_lowercase())
        })
    });
    let low_prompt = prompt.to_ascii_lowercase();
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    for proj in known_projects {
        candidates.push(std::path::PathBuf::from(&proj.path));
    }
    if let Some(parent) = current_project.parent()
        && let Ok(entries) = std::fs::read_dir(parent)
    {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                candidates.push(p);
            }
        }
    }
    if let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) {
        for base in ["Documents", "Projects", "projects", "code", "workspace"] {
            let dir = home.join(base);
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for e in entries.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        candidates.push(p);
                    }
                }
            }
        }
    }
    // Prefer explicit GitHub repo name match, then known project name in prompt.
    let mut matched_dir: Option<std::path::PathBuf> = None;
    for dir in &candidates {
        let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let low = name.to_ascii_lowercase();
        if low.len() < 3 || matches!(low.as_str(), "src" | "app" | "out" | "tmp" | "docs" | "test" | "tests") {
            continue;
        }
        if repo_hint.as_deref() == Some(low.as_str()) {
            matched_dir = Some(dir.clone());
            break;
        }
        if matched_dir.is_none()
            && low_prompt
                .split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_'))
                .any(|w| w == low)
        {
            matched_dir = Some(dir.clone());
        }
    }
    let matched_local_project = matched_dir.is_some();
    let project_dir = matched_dir.unwrap_or_else(|| current_project.to_path_buf());
    PromptAnalysis {
        project_dir,
        matched_local_project,
        target_url,
        github_url,
    }
}

fn resolve_video_storyboard(
    project_dir: &std::path::Path,
    raw_path: &str,
    _mode: quel_core::VideoMode,
    _target_url: Option<String>,
) -> std::result::Result<std::path::PathBuf, String> {
    let raw_path = raw_path.trim();
    if !raw_path.is_empty() {
        let candidate = std::path::PathBuf::from(raw_path);
        let resolved = if candidate.is_absolute() || candidate.exists() {
            candidate
        } else {
            project_dir.join(candidate)
        };
        if resolved.is_file() {
            return Ok(resolved);
        }
        if raw_path.ends_with(".json") {
            return Err(format!("Storyboard not found: {raw_path}"));
        }
        return Err(quel_core::video::VIDEO_PLANNER_UNAVAILABLE_MSG.into());
    }
    for rel in [".quel/video/storyboard.json", "storyboard.json"] {
        let candidate = project_dir.join(rel);
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    let examples_dir = project_dir.join("examples/video");
    let mut newest: Option<(std::time::SystemTime, std::path::PathBuf)> = None;
    if let Ok(entries) = std::fs::read_dir(&examples_dir) {
        for entry in entries.flatten() {
            let candidate = entry.path().join("storyboard.json");
            if candidate.is_file() {
                let modified = candidate
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::UNIX_EPOCH);
                if newest
                    .as_ref()
                    .is_none_or(|(best, _)| modified > *best)
                {
                    newest = Some((modified, candidate));
                }
            }
        }
    }
    if let Some((_, path)) = newest {
        return Ok(path);
    }
    Err("No storyboard found. Run /videogen:<mode> <prompt> or pass a storyboard.json path.".into())
}

/// True when the `/videogen` argument is free-form prompt text rather than a
/// storyboard path (existing file or `*.json`).
fn video_arg_is_prompt(project_dir: &std::path::Path, raw: &str) -> bool {
    let raw = raw.trim();
    if raw.is_empty() || raw.ends_with(".json") {
        return false;
    }
    let candidate = std::path::PathBuf::from(raw);
    let resolved = if candidate.is_absolute() || candidate.exists() {
        candidate
    } else {
        project_dir.join(candidate)
    };
    !resolved.is_file()
}

impl App {
    /// `/providers` API key / local model ready for the active provider?
    fn active_provider_ready_for_planning(&self) -> bool {
        let prov = self
            .active_provider
            .split('/')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        self.native_provider_configured(&prov)
    }

    pub(super) fn video_planner_route(&self) -> quel_core::video::VideoPlannerRoute {
        quel_core::video::choose_video_planner_route(
            self.active_provider_ready_for_planning(),
            self.resolved_active_bot(),
        )
    }

    /// Dispatch the final render once a storyboard.json is ready.
    pub(super) fn dispatch_video_render(
        &mut self,
        mode: quel_core::VideoMode,
        blueprint_id: &str,
        storyboard: std::path::PathBuf,
        project_dir: std::path::PathBuf,
        mut capture_plan: Vec<quel_core::CapturePlan>,
        summary: &str,
    ) {
        let Some(tx) = self.dispatch_tx.clone() else {
            self.state.status_toast =
                Some("Video rendering is only available in the live TUI".into());
            return;
        };
        let out_dir = project_dir.join(".quel/media/videos");
        let shots_dir = if capture_plan.is_empty() {
            None
        } else {
            let dir = project_dir.join(".quel/video/shots");
            for item in &mut capture_plan {
                item.shots_dir = dir.clone();
            }
            Some(dir)
        };
        let abort = quel_core::AbortFlag::new();
        self.capture_abort = Some(abort.clone());
        let sent = tx
            .send(BackendDispatch::RenderVideo {
                mode,
                blueprint_id: blueprint_id.to_string(),
                storyboard,
                project_dir,
                out_dir,
                shots_dir,
                capture_plan,
                abort,
            })
            .is_ok();
        if !sent {
            self.state.status_toast = Some("Video backend is not available".into());
            return;
        }
        self.video_render_active = true;
        let tid = match &self.state.screen {
            Screen::DirectChat { bot_handle } => self.active_thread_key_for_bot(bot_handle),
            _ => "team".into(),
        };
        let msg_idx = self.push_studio_job_placeholder(&tid, "Video Studio", "@studio");
        let mut job =
            super::ActiveStudioJob::new_video(tid, msg_idx, format!("{blueprint_id} video"));
        if let Some(step1) = job.steps.first_mut() {
            step1.status = super::StudioStepStatus::Active;
            step1.detail = Some(summary.to_string());
        }
        self.active_studio_job = Some(job);
        self.sync_studio_job_message();
        self.state.status_toast = Some(format!(
            "Video: {blueprint_id} · {}",
            super::sanitize_footer_paths(summary)
        ));
    }

    /// Plan `/videogen:<mode> <prompt>` through the `/providers` model or, as a
    /// fallback, the active CLI agent bot. Never slices raw prompt text.
    pub(super) fn start_video_planning(
        &mut self,
        mode: quel_core::VideoMode,
        blueprint: quel_core::video::ModeBlueprint,
        prompt: &str,
        project_dir: std::path::PathBuf,
        target_url: Option<String>,
        summary: String,
    ) {
        use quel_core::video::VideoPlannerRoute as Route;
        let route = self.video_planner_route();
        let route_label = match &route {
            Route::DirectProvider => format!("provider {}", self.active_provider),
            Route::ActiveAgent(bot) => format!("agent {bot}"),
            Route::Unavailable => {
                self.state.status_toast =
                    Some(quel_core::video::VIDEO_PLANNER_UNAVAILABLE_MSG.into());
                return;
            }
        };
        if self.dispatch_tx.is_none() {
            self.state.status_toast =
                Some("Video planning is only available in the live TUI".into());
            return;
        }
        let mut ctx = match quel_core::build_product_context(&quel_core::ProductContextInput {
            project_dir: project_dir.clone(),
            shots_dir: project_dir.join(".quel/media/shots"),
            brand_override: None,
            target_url,
            palette: None,
            extra_metrics: Vec::new(),
        }) {
            Ok(c) => c,
            Err(err) => {
                self.state.status_toast = Some(format!("Product grounding failed: {err:#}"));
                return;
            }
        };
        if let Some(git_url) = quel_core::video::detect_git_origin_url(&project_dir) {
            ctx.repo_url = Some(git_url);
        }
        // Keep `@mentions` / `$skills` in the user's brief from hijacking routing.
        let safe_prompt = prompt.replace('@', "(at)").replace('$', "(dollar)");
        let director_prompt =
            quel_core::video::build_director_chat_prompt(&blueprint, &safe_prompt, &ctx);

        if let Route::ActiveAgent(bot) = &route
            && !matches!(self.state.screen, Screen::DirectChat { .. } | Screen::TeamChat)
        {
            self.active_bot = Some(bot.clone());
        }
        let thread_id = match self.state.screen.clone() {
            Screen::DirectChat { bot_handle } => self.active_thread_key_for_bot(&bot_handle),
            Screen::Entry if self.active_bot.is_some() => {
                let bh = self.active_bot.clone().unwrap_or_default();
                self.active_thread_key_for_bot(&bh)
            }
            _ => "team".to_string(),
        };
        // Push user prompt FIRST so chronological order is always `user prompt -> @studio todo card`.
        self.pending_video_plan = Some(super::PendingVideoPlan {
            thread_id: thread_id.clone(),
            mode,
            blueprint: blueprint.clone(),
            project_dir,
            user_prompt: prompt.to_string(),
            route_label: route_label.clone(),
            attempt: 0,
            display_text: format!("/videogen:{} {prompt}", blueprint.id),
            summary,
        });
        self.send_chat_message(director_prompt);

        // Immediately show the 6-step Live Todo Timeline Card BELOW the user's prompt.
        let msg_idx = self.push_studio_job_placeholder(&thread_id, "Video Studio", "@studio");
        let mut job = super::ActiveStudioJob::new_video(
            thread_id,
            msg_idx,
            format!("{} video", blueprint.id),
        );
        if let Some(step1) = job.steps.first_mut() {
            step1.status = super::StudioStepStatus::Done;
            step1.detail = Some(format!(
                "{}{}",
                ctx.brand_name,
                ctx.repo_url
                    .as_deref()
                    .map(|u| format!(" · {u}"))
                    .unwrap_or_default()
            ));
        }
        if let Some(step2) = job.steps.get_mut(1) {
            step2.status = super::StudioStepStatus::Active;
            step2.detail = Some(format!("Planning via {route_label}"));
        }
        self.active_studio_job = Some(job);
        self.sync_studio_job_message();
        self.state.status_toast = Some(format!(
            "Planning {} video via {route_label}… (live 6-step card active)",
            blueprint.id
        ));
    }

    /// Called when a chat turn finishes: parses/validates a pending Director
    /// reply (1 targeted retry) and dispatches the render.
    pub fn on_video_plan_turn_finished(&mut self, thread_id: &str, full_text: &str) {
        let Some(pending) = self.pending_video_plan.clone() else {
            return;
        };
        if pending.thread_id != thread_id {
            return;
        }
        // Quietly persist raw Director reply to `.quel/video/last_director_plan.json`
        // so it never floods main chat; inspect via `[t]` tool dropdown summary.
        let last_plan_dir = pending.project_dir.join(".quel/video");
        let last_plan_path = last_plan_dir.join("last_director_plan.json");
        let _ = std::fs::create_dir_all(&last_plan_dir)
            .and_then(|_| std::fs::write(&last_plan_path, full_text));
        match quel_core::video::validate_director_reply(
            full_text,
            pending.mode,
            &pending.blueprint,
            &pending.project_dir,
        ) {
            Ok(plan) => {
                self.pending_video_plan = None;
                let dir = pending.project_dir.join(".quel/video");
                let board_path = dir.join("storyboard.json");
                let capture_path = dir.join("capture_plan.json");
                let written = std::fs::create_dir_all(&dir)
                    .and_then(|_| {
                        std::fs::write(
                            &board_path,
                            serde_json::to_string_pretty(&plan.storyboard).unwrap_or_default(),
                        )
                    })
                    .and_then(|_| {
                        std::fs::write(
                            &capture_path,
                            serde_json::to_string_pretty(&plan.capture_plan).unwrap_or_default(),
                        )
                    });
                if let Err(err) = written {
                    self.fail_active_studio_director_step(&format!("save error: {err}"));
                    self.set_last_assistant_message_body(
                        thread_id,
                        &format!("Director plan failed — could not save storyboard: {err}"),
                    );
                    self.state.status_toast =
                        Some(format!("Could not save planned storyboard: {err}"));
                    return;
                }
                if let Some(job) = &mut self.active_studio_job {
                    if let Some(step2) = job.steps.get_mut(1) {
                        step2.status = super::StudioStepStatus::Done;
                        step2.detail = Some(format!(
                            "{} scenes · {} captures",
                            plan.storyboard.scenes.len(),
                            plan.capture_plan.len()
                        ));
                    }
                    job.tool_calls.push(quel_core::ToolCallRecord {
                        name: "director_plan".into(),
                        summary: ".quel/video/last_director_plan.json".into(),
                        ok: Some(true),
                        duration_ms: None,
                    });
                }
                self.sync_studio_job_message();
                self.set_last_assistant_message_body(
                    thread_id,
                    "Planning complete — see the 6-step Video Studio card and `.quel/video/last_director_plan.json` (`[t]` tools).",
                );
                if self.video_render_active {
                    self.state.status_toast = Some(
                        "Plan saved to .quel/video/storyboard.json · a render is already running"
                            .into(),
                    );
                    return;
                }
                let summary = format!("{} · planned via {}", pending.summary, pending.route_label);
                self.dispatch_video_render(
                    pending.mode,
                    &pending.blueprint.id,
                    board_path,
                    pending.project_dir.clone(),
                    plan.capture_plan,
                    &summary,
                );
            }
            Err(err) if pending.attempt == 0 => {
                let mut retry = pending.clone();
                retry.attempt = 1;
                retry.display_text = "↻ Fixing Director plan (1 retry)…".into();
                self.pending_video_plan = Some(retry);
                if let Some(job) = &mut self.active_studio_job
                    && let Some(step2) = job.steps.get_mut(1)
                {
                    step2.status = super::StudioStepStatus::Active;
                    step2.detail = Some("Retrying plan schema (1/1)".into());
                }
                self.sync_studio_job_message();
                self.set_last_assistant_message_body(
                    thread_id,
                    "Retrying Director plan (1/1)…",
                );
                self.state.status_toast =
                    Some("Director plan failed validation · retrying once…".into());
                self.send_chat_message(quel_core::video::build_director_retry_prompt(&err));
            }
            Err(err) => {
                self.pending_video_plan = None;
                let _saved = quel_core::video::save_failed_director_plan(&pending.project_dir, full_text);
                let first_err = err.lines().next().unwrap_or(&err);
                self.fail_active_studio_director_step(first_err);
                self.set_last_assistant_message_body(
                    thread_id,
                    "Director plan failed — see `.quel/video/last_failed_director_plan.json`.",
                );
                self.state.status_toast = Some(format!(
                    "Director plan failed — see .quel/video/last_failed_director_plan.json: {first_err}"
                ));
            }
        }
    }

    fn fail_active_studio_director_step(&mut self, reason: &str) {
        if let Some(job) = &mut self.active_studio_job
            && job.kind == super::StudioJobKind::Video
        {
            if let Some(step2) = job.steps.get_mut(1) {
                step2.status = super::StudioStepStatus::Failed;
                step2.detail = Some(reason.chars().take(80).collect());
            }
            job.finished = true;
            job.ok = false;
            job.tool_calls.push(quel_core::ToolCallRecord {
                name: "director_plan".into(),
                summary: ".quel/video/last_failed_director_plan.json".into(),
                ok: Some(false),
                duration_ms: None,
            });
        }
        self.sync_studio_job_message();
    }

    fn set_last_assistant_message_body(&mut self, thread_id: &str, body: &str) {
        let update = |msgs: &mut Vec<quel_core::ChatMessage>| {
            if let Some(m) = msgs
                .iter_mut()
                .rev()
                .find(|m| !m.is_user && m.handle != "@studio")
            {
                m.body = body.to_string();
            }
        };
        if thread_id == "team" {
            update(&mut self.state.team_messages);
        } else {
            if let Some(cached) = self.thread_messages_cache.get_mut(thread_id) {
                update(cached);
            }
            if self.thread_matches_active_direct(thread_id) {
                update(&mut self.state.direct_messages);
            }
        }
    }

    pub fn clear_pending_video_plan(&mut self, thread_id: &str) {
        if self
            .pending_video_plan
            .as_ref()
            .is_some_and(|p| p.thread_id == thread_id)
        {
            self.pending_video_plan = None;
            self.fail_active_studio_director_step("cancelled or failed");
        }
    }
}

/// Truncate `line` right after its last Unicode whitespace character (safe for multibyte
/// whitespace such as `\u{00A0}` or `\u{3000}`). Returns `true` if whitespace was found.
pub(crate) fn truncate_after_last_whitespace(line: &mut String) -> bool {
    if let Some(pos) = line.rfind(char::is_whitespace) {
        let end = pos + line[pos..].chars().next().map_or(1, char::len_utf8);
        line.truncate(end);
        true
    } else {
        false
    }
}
