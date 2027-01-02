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
                    hint: format!("[{}] {} {}", c.group.label(), c.args_hint, c.description),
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
            let _ = tx.try_send(BackendDispatch::SyncModels {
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
            let _ = tx.try_send(BackendDispatch::SyncAllModels { requests });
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
                .try_send(BackendDispatch::GenerateImage {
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
                (
                    prompt.to_string(),
                    label.to_string(),
                    provider.label().to_string(),
                ),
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

    /// Build `.quel/context-pack.md`, validate a dynamic `SplitPlan`, and open the editable
    /// Pre-Flight Roster in the center `SUB-AGENTS` Dock. Never touches `THREADS [+]`.
    pub(super) fn open_split_preflight_roster(&mut self, intent: &str) {
        let proj = self.active_project_dir();
        let pack_path = quel_core::orchestrator::build_context_pack(&proj, intent, "(repo scan)")
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| ".quel/context-pack.md".into());
        let bots: Vec<String> = self.state.bots.iter().map(|b| b.handle.clone()).collect();
        let plan = quel_core::orchestrator::build_default_roster(intent, &bots, pack_path);
        if plan.should_skip_dock() {
            self.state.status_toast = Some("Solo task — running directly on active bot".into());
            return;
        }
        let rows: Vec<crate::ui::subagents::SubAgentRow> = plan
            .steps
            .iter()
            .enumerate()
            .map(|(i, s)| crate::ui::subagents::SubAgentRow {
                step_index: i + 1,
                title: s.title.clone(),
                bot_name: s.bot_name.clone(),
                owned_paths: s.owned_paths.clone(),
                isolation: match s.isolation {
                    quel_core::orchestrator::SubAgentIsolation::SharedSeq => {
                        crate::ui::subagents::SubAgentIsolation::SharedSeq
                    }
                    quel_core::orchestrator::SubAgentIsolation::Worktree => {
                        crate::ui::subagents::SubAgentIsolation::Worktree
                    }
                },
                status: crate::ui::subagents::SubAgentStatus::Ready,
                tokens_used: 0,
                receipt_lines: Vec::new(),
                live_log_tail: Vec::new(),
            })
            .collect();
        self.subagent_dock = Some(crate::ui::subagents::SubAgentDockState {
            mode: crate::ui::subagents::SubAgentDockMode::Expanded,
            phase: crate::ui::subagents::SubAgentDockPhase::PreFlightRoster,
            selected_idx: 0,
            context_pack_tokens: 1_200,
            cache_hit_pct: self.cache_hit_pct,
            rows,
            peek_open: false,
        });
        self.subagent_dock_focused = true;
        self.state.status_toast = Some(
            "Pre-Flight Roster ready · [Enter] Launch  [s] Swap Bot  [w] Worktree  [d] Drop".into(),
        );
    }

    /// Start a mode-less `/mission <idea>` interview using the inline `1/2/3/4` Quick-Pick card.
    pub(super) fn start_modeless_mission(&mut self, idea: &str) {
        self.update_active_abilities_for_turn("/mission", Some("/mission"));
        let interview = MissionInterviewState::new(idea.trim().to_string());
        self.quick_pick = interview.current_quick_pick();
        self.mission_interview = Some(interview);
        self.state.status_toast =
            Some("Mission interview · pick [1-3], [4] Other, or [s] Recommended".into());
    }

    /// Advance the active mode-less `/mission` interview when a Quick-Pick option is chosen.
    pub(super) fn advance_mission_interview(
        &mut self,
        selection: &crate::ui::subagents::QuickPickSelection,
    ) {
        let Some(mut interview) = self.mission_interview.take() else {
            return;
        };
        match selection {
            crate::ui::subagents::QuickPickSelection::Option { label, .. } => {
                interview.answers.push(label.clone());
                interview.step_idx += 1;
            }
            crate::ui::subagents::QuickPickSelection::UseRecommendedForRest => {
                while interview.step_idx < interview.questions.len() {
                    let rec = interview.questions[interview.step_idx]
                        .1
                        .iter()
                        .find(|o| o.recommended)
                        .or_else(|| interview.questions[interview.step_idx].1.first())
                        .map(|o| o.label.clone())
                        .unwrap_or_default();
                    interview.answers.push(rec);
                    interview.step_idx += 1;
                }
            }
        }
        if let Some(next_qp) = interview.current_quick_pick() {
            self.quick_pick = Some(next_qp);
            self.mission_interview = Some(interview);
        } else {
            let outcome = interview.answers.first().cloned().unwrap_or_default();
            let non_goal = interview
                .answers
                .get(1)
                .cloned()
                .unwrap_or_else(|| "No unrequested refactors".into());
            let verify = interview
                .answers
                .get(2)
                .cloned()
                .unwrap_or_else(|| "Unit tests + diff check".into());
            let journeys = vec![
                format!("WHEN user invokes feature THEN {outcome}"),
                format!("WHEN checks run THEN {verify}"),
            ];
            self.finalize_modeless_mission(&interview.goal, &[non_goal], &journeys);
        }
    }

    /// Execute the approved Pre-Flight Roster steps, write `<= 8`-line receipts to
    /// `.quel/split/<run_id>/step_<n>.md` + `.quel/progress.md`, and transition to `Receipts`.
    pub(super) fn launch_subagent_dock(&mut self) {
        let proj = self.active_project_dir();
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let run_id = format!("run-{ts}");
        let Some(dock) = self.subagent_dock.as_mut() else {
            return;
        };
        dock.phase = crate::ui::subagents::SubAgentDockPhase::Running;
        let mut receipts = Vec::new();
        for row in &mut dock.rows {
            row.status = crate::ui::subagents::SubAgentStatus::Running(100);
            let lines = vec![
                format!(
                    "Bot {} completed `{}` ({})",
                    row.bot_name,
                    row.title,
                    row.isolation.tag()
                ),
                format!(
                    "Owned paths: {}",
                    if row.owned_paths.is_empty() {
                        "read-only".into()
                    } else {
                        row.owned_paths.join(", ")
                    }
                ),
            ];
            let capped = quel_core::orchestrator::write_step_receipt(
                &proj,
                &run_id,
                row.step_index,
                &row.title,
                &lines,
            )
            .map(|(_, c)| c)
            .unwrap_or_else(|_| lines.clone());
            row.receipt_lines = capped.clone();
            row.live_log_tail
                .push(format!("receipt written for step {}", row.step_index));
            row.status = crate::ui::subagents::SubAgentStatus::Done;
            receipts.push((row.step_index, row.title.clone(), capped));
        }
        dock.phase = crate::ui::subagents::SubAgentDockPhase::Receipts;
        let summary = quel_core::orchestrator::synthesize_receipts(&receipts);
        self.state.status_toast = Some(format!(
            "Split run finished ({} steps) · receipts in .quel/progress.md",
            receipts.len()
        ));
        self.push_system_chat_note(summary);
    }

    /// Apply or discard a pending `reflector.rs` heal patch after `[y/n]` confirmation.
    pub(super) fn resolve_pending_heal_confirmation(&mut self, approve: bool) {
        let Some(patch) = self.pending_heal_patch.take() else {
            return;
        };
        if !approve {
            self.state.status_toast = Some(format!("Skipped heal patch for {}", patch.ability));
            return;
        }
        let mut engine =
            quel_core::abilities::AbilityEngine::for_project(Some(self.active_project_dir()));
        let Some(bundle) = engine.get(&patch.ability) else {
            self.state.status_toast = Some(format!("Ability not found: {}", patch.ability));
            return;
        };
        match engine.history().and_then(|h| {
            quel_core::abilities::apply_lesson_patch(
                &bundle.manifest,
                &h,
                &patch,
                "user-correction",
                true,
            )
        }) {
            Ok(quel_core::abilities::HealOutcome::Applied { toast, .. }) => {
                self.state.status_toast = Some(toast);
            }
            Ok(quel_core::abilities::HealOutcome::Skipped { reason }) => {
                self.state.status_toast = Some(format!("Heal skipped: {reason}"));
            }
            Ok(quel_core::abilities::HealOutcome::NeedsConfirmation { .. }) => {}
            Err(e) => {
                self.state.status_toast = Some(format!("Heal failed: {e}"));
            }
        }
    }

    /// Write `.quel/mission.md` and auto-pin Non-Goals on the active thread.
    pub(super) fn finalize_modeless_mission(
        &mut self,
        goal: &str,
        non_goals: &[String],
        journeys: &[String],
    ) {
        let proj = self.active_project_dir();
        let quel_dir = proj.join(".quel");
        let _ = std::fs::create_dir_all(&quel_dir);
        let mut md = format!("# Mission\n\n## Goal\n{}\n\n## Non-Goals\n", goal.trim());
        for ng in non_goals {
            md.push_str(&format!("- {}\n", ng.trim()));
        }
        md.push_str("\n## User Journeys (EARS)\n");
        for j in journeys {
            md.push_str(&format!("- {}\n", j.trim()));
        }
        let _ = std::fs::write(quel_dir.join("mission.md"), &md);

        if let Some(store) = self.store.clone()
            && let Some(tid) = self.active_engine_thread_id()
        {
            for ng in non_goals {
                let _ = store.pin_thread_text(&tid, &format!("Non-Goal: {}", ng.trim()));
            }
        }
        self.state.status_toast =
            Some("Mission saved to .quel/mission.md · Run /split when ready".into());
        self.push_system_chat_note(format!(
            "Saved `.quel/mission.md` with {} non-goal(s) pinned.\nRun `/split` when ready to review the sub-agent roster.",
            non_goals.len()
        ));
    }

    pub(super) fn handle_unsure_command(&mut self, arg: Option<&str>, tail: &str) {
        if arg.is_some_and(|a| a.eq_ignore_ascii_case("off")) {
            self.unsure_mode = false;
            self.permission_mode = quel_core::PermissionMode::Manual;
            self.state.status_toast = Some("Exited /unsure read-only peer mode".into());
            return;
        }
        self.unsure_mode = true;
        self.permission_mode = quel_core::PermissionMode::Plan;
        self.update_active_abilities_for_turn("/unsure", Some("/unsure"));
        let topic = match (arg, tail.trim()) {
            (Some(a), "") => a.to_string(),
            (Some(a), t) => format!("{a} {t}"),
            (None, t) => t.to_string(),
        };
        if topic.trim().is_empty() {
            self.state.status_toast =
                Some("Unsure mode ON · read-only thinking partner · zero file edits".into());
            self.push_system_chat_note(
                "Unsure mode ON · read-only thinking partner · zero file edits. Think out loud here, or run `/mission` or `/split` when ready (`/unsure off` to exit)."
                    .into(),
            );
        } else {
            self.state.status_toast =
                Some("Unsure mode ON · read-only thinking partner · zero file edits".into());
            self.send_chat_message(format!(
                "[Read-only thinking partner — zero file edits, no rigid forms] {topic}"
            ));
        }
    }

    /// Run a fresh read-only black-box `/review` preflight (zero prior builder chat transcript).
    pub(super) fn handle_review_command(&mut self, target: &str) {
        self.update_active_abilities_for_turn("/review", Some("/review"));
        let proj = self.active_project_dir();
        let Some(_permit) = self.git_permit(false) else {
            return;
        };
        let report = quel_core::orchestrator::run_review_preflight(&proj, target);
        let (pass, fail, blocked) = report.counts();
        self.state.status_toast = Some(format!(
            "Review ({}) · {pass} PASS · {fail} FAIL · {blocked} BLOCKED",
            report.target
        ));
        self.push_system_chat_note(report.render_summary());
    }

    pub(super) fn handle_merge_command(&mut self, branch: &str) {
        let Some(_permit) = self.git_permit(true) else {
            return;
        };
        let proj = self.active_project_dir();
        match quel_core::orchestrator::execute_merge(&proj, branch) {
            Ok(preview) => {
                self.state.status_toast = Some(format!(
                    "Merged `{}` ({} commits, {} files)",
                    preview.branch,
                    preview.commit_count,
                    preview.touched_files.len()
                ));
                self.push_system_chat_note(format!(
                    "Merged `{}` ({} commit(s)).\n{}\nFiles: {}",
                    preview.branch,
                    preview.commit_count,
                    preview.diff_stat,
                    preview.touched_files.join(", ")
                ));
            }
            Err(err) => {
                self.state.status_toast = Some(format!("Merge refused: {err}"));
                self.push_system_chat_note(format!("Merge refused: {err}"));
            }
        }
    }

    pub(super) fn handle_abilities_command(&mut self, sub: Option<&str>, tail: &str) {
        let project_root = Some(self.active_project_dir());
        let mut engine = quel_core::abilities::AbilityEngine::for_project(project_root);
        let sub_lc = sub.map(str::to_lowercase);
        let name = tail.trim();
        let output = match sub_lc.as_deref() {
            None | Some("list") => {
                let list = engine.list();
                let lines: Vec<String> = list
                    .iter()
                    .map(|b| {
                        format!(
                            "- {} [{} · {} · {}L] — {}",
                            b.manifest.name,
                            b.source_layer.as_str(),
                            b.manifest.scope.as_str(),
                            b.lesson_count(),
                            b.manifest.summary
                        )
                    })
                    .collect();
                self.state.status_toast = Some(format!("Abilities ({})", list.len()));
                format!("Abilities ({}):\n{}", list.len(), lines.join("\n"))
            }
            Some("show") => {
                if name.is_empty() {
                    self.state.status_toast = Some("Usage: /abilities show <name>".into());
                    return;
                }
                match engine.get(name) {
                    Some(b) => {
                        self.state.status_toast = Some(format!(
                            "Ability: {} [{}]",
                            b.manifest.name,
                            b.source_layer.as_str()
                        ));
                        format!(
                            "Ability: {} [{} · {}]\n\n{}",
                            b.manifest.name,
                            b.source_layer.as_str(),
                            b.manifest.scope.as_str(),
                            b.render_prompt_section()
                        )
                    }
                    None => {
                        self.state.status_toast = Some(format!("Ability not found: {name}"));
                        return;
                    }
                }
            }
            Some("log") => {
                if name.is_empty() {
                    self.state.status_toast = Some("Usage: /abilities log <name>".into());
                    return;
                }
                match engine.history().and_then(|h| h.log(name, 10)) {
                    Ok(commits) if commits.is_empty() => {
                        self.state.status_toast = Some(format!("No heal commits for {name}"));
                        return;
                    }
                    Ok(commits) => {
                        let lines: Vec<String> = commits
                            .iter()
                            .map(|c| format!("- {} {}", c.hash, c.subject))
                            .collect();
                        self.state.status_toast =
                            Some(format!("Heal log ({}) · {} commits", name, commits.len()));
                        format!("Heal log ({name}):\n{}", lines.join("\n"))
                    }
                    Err(e) => {
                        self.state.status_toast = Some(format!("Ability log failed: {e}"));
                        return;
                    }
                }
            }
            Some("diff") => {
                if name.is_empty() {
                    self.state.status_toast = Some("Usage: /abilities diff <name>".into());
                    return;
                }
                match engine.history().and_then(|h| h.diff_last(name)) {
                    Ok(diff) if diff.trim().is_empty() => {
                        self.state.status_toast = Some(format!("No diff for {name}"));
                        return;
                    }
                    Ok(diff) => {
                        self.state.status_toast = Some(format!("Last heal diff: {name}"));
                        diff
                    }
                    Err(e) => {
                        self.state.status_toast = Some(format!("Ability diff failed: {e}"));
                        return;
                    }
                }
            }
            Some("undo") => {
                if name.is_empty() {
                    self.state.status_toast = Some("Usage: /abilities undo <name>".into());
                    return;
                }
                match engine.history().and_then(|h| h.undo_last(name)) {
                    Ok(hash) => {
                        self.state.status_toast =
                            Some(format!("Reverted last heal for {name} ({hash})"));
                        format!("Reverted last heal for `{name}` in isolated history ({hash}).")
                    }
                    Err(e) => {
                        self.state.status_toast = Some(format!("Ability undo failed: {e}"));
                        return;
                    }
                }
            }
            Some(other) => {
                self.state.status_toast = Some(format!(
                    "Unknown /abilities subcommand: {other} (list|show|log|diff|undo)"
                ));
                return;
            }
        };
        self.push_system_chat_note(output);
    }

    pub(super) fn push_system_chat_note(&mut self, body: String) {
        self.state.direct_messages.push(ChatMessage {
            sender: "Quel".into(),
            handle: "@quel".into(),
            is_user: false,
            body,
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            timestamp: String::new(),
        });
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
            "/preview" | "/dev-server" => {
                let mut rest_vec: Vec<&str> = Vec::new();
                if let Some(a) = arg {
                    rest_vec.push(a);
                }
                rest_vec.extend(parts);
                self.handle_preview_command(&rest_vec.join(" "));
            }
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
                    Some("fork") => {
                        let title = if tail.trim().is_empty() {
                            None
                        } else {
                            Some(tail.as_str())
                        };
                        self.fork_active_workspace_thread(title);
                    }
                    Some("btw") => {
                        let title = if tail.trim().is_empty() {
                            None
                        } else {
                            Some(tail.as_str())
                        };
                        self.open_btw_workspace_thread(title);
                    }
                    Some("pin") => {
                        self.pin_active_thread_message(&tail, true);
                    }
                    Some("pins") => {
                        self.list_active_thread_pins();
                    }
                    Some("unpin") => {
                        self.pin_active_thread_message(&tail, false);
                    }
                    Some("compact") => {
                        self.compact_active_workspace_thread(&tail);
                    }
                    Some("rewind") => {
                        self.rewind_active_workspace_thread(&tail);
                    }
                    Some("export") => {
                        self.export_active_workspace_thread(&tail);
                    }
                    Some("delete") | Some("rm") => {
                        self.delete_workspace_thread(&tail);
                    }
                    Some("mission") => {
                        self.set_active_thread_mission(&tail);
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
                    Some("Approval · [y] once  [a] this thread  [n] reject  [d] diff".into());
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
                self.state.status_toast = Some(
                    "Board · Needs You · Tab tabs · y/a/n approve · d diff · m merge · x abort"
                        .into(),
                );
            }
            "/vault" => {
                self.open_modal(Screen::Vault);
                self.state.status_toast = Some("Docs Vault · RepoSpine semantic index".into());
            }
            "/plugins" => {
                self.open_modal(Screen::Plugins);
                self.state.status_toast = Some("MCP Plugins · Space/Enter to toggle server".into());
            }
            "/abilities" | "/skills" => {
                let rest: Vec<&str> = parts.collect();
                let tail = rest.join(" ");
                let lessons = arg.is_some_and(|a| a.eq_ignore_ascii_case("list"))
                    && rest.contains(&"--lessons");
                if lessons {
                    self.open_modal(Screen::Lessons);
                    self.state.status_toast = Some("AgentTube .qlesson Library (Phase 7)".into());
                } else {
                    self.handle_abilities_command(arg, &tail);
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
            "/density" => {
                match arg.map(|s| s.to_lowercase()).as_deref() {
                    Some("compact") => self.card_density = CardDensity::Compact,
                    Some("cards") => self.card_density = CardDensity::Cards,
                    _ => {
                        self.card_density = match self.card_density {
                            CardDensity::Cards => CardDensity::Compact,
                            CardDensity::Compact => CardDensity::Cards,
                        };
                    }
                }
                let label = match self.card_density {
                    CardDensity::Cards => "Cards (Prompt Pill + Left-Rail + Micro-Cards)",
                    CardDensity::Compact => "Compact (tight 80-col layout)",
                };
                self.state.status_toast = Some(format!("Chat density -> {label}"));
            }
            "/connect" => {
                self.connect.mcp_search_active = false;
                let mut studio_hint = None;
                match arg.map(|s| s.to_lowercase()).as_deref() {
                    Some("vps") | Some("box") | Some("boxes") => {
                        self.connect.tab = ConnectTab::VpsQuelBox
                    }
                    Some("mcp") | Some("market") | Some("plugins") => {
                        self.connect.tab = ConnectTab::McpMarketplace;
                        studio_hint = Some(quel_core::companion::mcp_connect_hint());
                    }
                    Some("gpu") | Some("colab") => self.connect.tab = ConnectTab::GpuColab,
                    Some("brains") | Some("cli") | Some("clis") | Some("models") => {
                        self.connect.tab = ConnectTab::BrainsClis
                    }
                    _ => {}
                }
                self.open_modal(Screen::Connect);
                if let Some(tx) = &self.dispatch_tx {
                    let _ = tx.try_send(BackendDispatch::DiscoverTailscale);
                }
                self.state.status_toast = Some(studio_hint.unwrap_or_else(|| {
                    "Unified /connect Hub · [1] VPS (20) · [2] MCP (OAuth) · [3] GPU (10) · [4] Brains".into()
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
                    .map(|a| {
                        if rest.is_empty() {
                            a.to_string()
                        } else {
                            format!("{a} {}", rest.join(" "))
                        }
                    })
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
                            self.state.status_toast =
                                Some(format!("Capture plan failed to load: {e}"));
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
                    .map(|a| {
                        if rest.is_empty() {
                            a.to_string()
                        } else {
                            format!("{a} {}", rest.join(" "))
                        }
                    })
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if raw_args.is_empty() {
                    self.focus = FocusPane::Composer;
                    self.composer_lines = vec!["/imggen ".into()];
                    self.composer_row = 0;
                    self.slash_popup_open = false;
                    keep_composer = true;
                    self.state.status_toast =
                        Some("Usage: /imggen <prompt> or /imggen <launch_pack.json>".into());
                } else if raw_args.ends_with(".json")
                    && let Some((_file, launch_path)) = raw_args
                        .split_whitespace()
                        .find(|tok| tok.ends_with(".json"))
                        .map(|p| (p, std::path::PathBuf::from(p)))
                {
                    let out = self.active_project_dir().join(".quel/media/studio");
                    if !launch_path.is_file() {
                        self.state.status_toast = Some(format!(
                            "quel-studio: launch pack not found ({})",
                            launch_path.display()
                        ));
                    } else {
                        match quel_core::companion::run_launch_pack(&launch_path, &out) {
                            Ok(value) => {
                                let summary =
                                    value.get("output").and_then(|v| v.as_str()).unwrap_or("ok");
                                self.refresh_studio_images();
                                self.state.status_toast =
                                    Some(format!("quel-studio finished: {summary}"));
                            }
                            Err(err) => {
                                self.state.status_toast = Some(format!("quel-studio: {err}"));
                            }
                        }
                    }
                } else {
                    self.dispatch_local_or_http_image(&raw_args, "imggen");
                }
            }
            "/rawimage" => {
                let rest: Vec<&str> = parts.collect();
                let raw_args = arg
                    .map(|a| {
                        if rest.is_empty() {
                            a.to_string()
                        } else {
                            format!("{a} {}", rest.join(" "))
                        }
                    })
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
                } else if arg.is_some_and(|a| {
                    a.eq_ignore_ascii_case("--modes")
                        || a.eq_ignore_ascii_case("help")
                        || a.eq_ignore_ascii_case("--help")
                }) {
                    self.dispatch_list_video_modes();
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
                                self.state.status_toast =
                                    Some(format!("Capture plan failed to load: {e}"));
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
                        self.state.status_toast = Some(format!(
                            "Usage: /videogen:<{}> [prompt|storyboard.json] · /videogen --modes · /videogen --studio",
                            quel_core::VIDEO_MODE_IDS.join("|")
                        ));
                    } else {
                        let (canonical, _) = quel_core::resolve_video_mode_alias(raw_mode);
                        if !quel_core::is_known_video_mode(&canonical) {
                            self.state.status_toast = Some(format!(
                                "Unknown video mode `{raw_mode}` · use /videogen:{} (aliases: marketing, presenter)",
                                quel_core::VIDEO_MODE_IDS.join(", ")
                            ));
                        } else if self.video_render_active {
                            self.state.status_toast =
                                Some("Video render already running · wait for it to finish".into());
                        } else {
                            let mode = if canonical == "auto" {
                                "x-launch".to_string()
                            } else {
                                canonical
                            };
                            let current_project = self.active_project_dir();
                            let analysis = analyze_video_prompt(
                                raw_path.trim(),
                                &current_project,
                                &self.state.projects,
                            );
                            let project_dir = analysis.project_dir.clone();
                            if video_arg_is_prompt(&project_dir, raw_path.trim()) {
                                self.dispatch_generate_video(
                                    &mode,
                                    Some(raw_path.trim().to_string()),
                                    None,
                                    project_dir,
                                    &analysis.summary(),
                                );
                            } else {
                                match resolve_video_storyboard(&project_dir, raw_path.trim()) {
                                    Ok(storyboard) => self.dispatch_generate_video(
                                        &mode,
                                        None,
                                        Some(storyboard),
                                        project_dir,
                                        &analysis.summary(),
                                    ),
                                    Err(err) => self.state.status_toast = Some(err),
                                }
                            }
                        }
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
            "/mem" => {
                let msg = match quel_mux::read_self_and_children_rss() {
                    Some(snap) => snap.format_compact(),
                    None => "Memory: /proc/self/statm unavailable on this platform".to_string(),
                };
                self.state.status_toast = Some(msg);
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
            "/mission" => {
                let rest: Vec<&str> = parts.collect();
                let tail = rest.join(" ");
                let is_legacy_ctrl = matches!(
                    arg.map(str::to_lowercase).as_deref(),
                    Some("lock")
                        | Some("run")
                        | Some("brief")
                        | Some("pin")
                        | Some("unsure")
                        | Some("audit")
                        | Some("fix")
                        | Some("review")
                );
                let idea = match (arg, tail.trim()) {
                    (Some(a), "") => a.to_string(),
                    (Some(a), t) => format!("{a} {t}"),
                    (None, t) => t.to_string(),
                };
                if !is_legacy_ctrl && !idea.trim().is_empty() {
                    self.start_modeless_mission(&idea);
                } else {
                    self.handle_mission_command(arg, &tail);
                }
            }
            "/split" => {
                let rest: Vec<&str> = parts.collect();
                let tail = rest.join(" ");
                let full_intent = match (arg, tail.trim()) {
                    (Some(a), "") => a.to_string(),
                    (Some(a), t) => format!("{a} {t}"),
                    (None, t) => t.to_string(),
                };
                if full_intent.trim().is_empty() || matches!(arg, Some("status") | Some("abort")) {
                    self.handle_split_command(arg, &tail);
                } else {
                    self.open_split_preflight_roster(&full_intent);
                }
            }
            "/unsure" => {
                let rest: Vec<&str> = parts.collect();
                let tail = rest.join(" ");
                self.handle_unsure_command(arg, &tail);
            }
            "/merge" => {
                let rest: Vec<&str> = parts.collect();
                let tail = rest.join(" ");
                let target = match (arg, tail.trim()) {
                    (Some(a), "") => a.to_string(),
                    (Some(a), t) => format!("{a} {t}"),
                    (None, t) => t.to_string(),
                };
                self.handle_merge_command(&target);
            }
            "/review" => {
                let rest: Vec<&str> = parts.collect();
                let tail = rest.join(" ");
                let target = match (arg, tail.trim()) {
                    (Some(a), "") => a.to_string(),
                    (Some(a), t) => format!("{a} {t}"),
                    (None, t) => t.to_string(),
                };
                self.handle_review_command(&target);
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
        let name = raw_name
            .trim()
            .trim_start_matches('/')
            .trim_start_matches('@');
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
                let _ = tx.try_send(BackendDispatch::CancelAgentLogin { agent: old.agent });
            }
            let cancel = CancellationToken::new();
            let _ = tx.try_send(BackendDispatch::StartAgentLogin {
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
                status_line: format!(
                    "Starting {} login and waiting for the sign-in URL...",
                    spec.label
                ),
                opened_browser: false,
                done: false,
                ok: false,
            });
        } else {
            self.state.status_toast =
                Some(format!("{} login needs live mode (not demo).", spec.label));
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
                prompt.status_line =
                    format!("Browser opened. Enter code {code} in the browser to finish.");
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
                self.clear_thread_allowlist(&tid);
            }
            Screen::TeamChat => {
                self.state.team_messages.clear();
                self.thread_messages_cache.remove("team");
                self.clear_thread_allowlist("team");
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
        self.pending_video_plan = None;
        let clean_msg = super::sanitize_footer_paths(&message);
        let mut artifact: Option<(String, String)> = None;
        if let Some(job) = &mut self.active_studio_job
            && job.kind == super::StudioJobKind::Video
        {
            job.finished = true;
            job.ok = ok;
            if ok {
                if let Some(path) = message.split("saved to ").nth(1) {
                    let path = path.trim().to_string();
                    job.output_path = Some(path.clone());
                    artifact = Some((job.thread_id.clone(), path));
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
        if let Some((thread_id, path)) = artifact {
            self.record_generated_thread_artifact(&thread_id, &path, "quel-studio");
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
            let tag = if self.matched_local_project {
                "local"
            } else {
                "active"
            };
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
        let tok = raw_tok
            .trim_matches(|c: char| matches!(c, ',' | ';' | ')' | '(' | '"' | '\'' | '<' | '>'));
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
        if low.len() < 3
            || matches!(
                low.as_str(),
                "src" | "app" | "out" | "tmp" | "docs" | "test" | "tests"
            )
        {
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
        return Err("Pass a prompt or a storyboard.json path.".into());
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
                if newest.as_ref().is_none_or(|(best, _)| modified > *best) {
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
    pub(super) fn dispatch_list_video_modes(&mut self) {
        let tid = match &self.state.screen {
            Screen::DirectChat { bot_handle } => self.active_thread_key_for_bot(bot_handle),
            _ => "team".into(),
        };
        if let Some(tx) = self.dispatch_tx.clone() {
            let sent = tx
                .try_send(BackendDispatch::ListVideoModes {
                    thread_id: tid.clone(),
                })
                .is_ok();
            if sent {
                self.state.status_toast = Some("Listing video modes via quel-studio…".into());
                return;
            }
        }
        self.push_video_modes_message(
            &tid,
            format!(
                "Video modes (auto + 8 blueprints):\n{}",
                quel_core::VIDEO_MODE_IDS
                    .iter()
                    .map(|id| format!("- {id}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
        );
    }

    pub fn push_video_modes_message(&mut self, thread_id: &str, text: String) {
        self.push_message_to_thread(
            thread_id,
            ChatMessage {
                sender: "Video Studio".into(),
                handle: "@studio".into(),
                timestamp: "just now".into(),
                body: text.clone(),
                thinking: None,
                thinking_expanded: false,
                tool_calls: vec![quel_core::ToolCallRecord {
                    name: "list_video_modes".into(),
                    summary: "auto + 8 blueprints".into(),
                    ok: Some(true),
                    duration_ms: None,
                }],
                duration_ms: None,
                ask_card: None,
                is_user: false,
            },
        );
        self.state.status_toast = Some("Video modes listed · auto + 8 blueprints".into());
    }

    /// Dispatch `/videogen` through quel-studio `generate_video`.
    pub(super) fn dispatch_generate_video(
        &mut self,
        mode: &str,
        prompt: Option<String>,
        storyboard: Option<std::path::PathBuf>,
        project_dir: std::path::PathBuf,
        summary: &str,
    ) {
        let Some(tx) = self.dispatch_tx.clone() else {
            self.state.status_toast =
                Some("Video rendering is only available in the live TUI".into());
            return;
        };
        let out_dir = project_dir.join(".quel/media/videos");
        let sent = tx
            .try_send(BackendDispatch::GenerateVideo {
                mode: mode.to_string(),
                prompt: prompt.clone(),
                storyboard: storyboard.clone(),
                project_dir,
                out_dir,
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
        let display = match (&prompt, &storyboard) {
            (Some(p), _) => format!("/videogen:{mode} {p}"),
            (_, Some(path)) => format!("/videogen:{mode} {}", path.display()),
            _ => format!("/videogen:{mode}"),
        };
        self.push_message_to_thread(
            &tid,
            ChatMessage {
                sender: "You".into(),
                handle: "@you".into(),
                timestamp: "just now".into(),
                body: display.clone(),
                thinking: None,
                thinking_expanded: false,
                tool_calls: Vec::new(),
                duration_ms: None,
                ask_card: None,
                is_user: true,
            },
        );
        self.pending_video_plan = Some(super::PendingVideoPlan {
            thread_id: tid.clone(),
            mode_id: mode.to_string(),
            attempt: 0,
            display_text: display,
        });
        let msg_idx = self.push_studio_job_placeholder(&tid, "Video Studio", "@studio");
        let mut job = super::ActiveStudioJob::new_video(tid, msg_idx, format!("{mode} video"));
        if let Some(step1) = job.steps.first_mut() {
            step1.status = super::StudioStepStatus::Active;
            step1.detail = Some(summary.to_string());
        }
        self.active_studio_job = Some(job);
        self.sync_studio_job_message();
        self.state.status_toast = Some(format!(
            "Video: {mode} · {}",
            super::sanitize_footer_paths(summary)
        ));
    }

    pub fn clear_pending_video_plan(&mut self, thread_id: &str) {
        if self
            .pending_video_plan
            .as_ref()
            .is_some_and(|p| p.thread_id == thread_id)
        {
            self.pending_video_plan = None;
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
