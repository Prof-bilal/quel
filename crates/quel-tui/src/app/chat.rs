use super::*;

pub fn parse_all_mentions(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for raw_tok in text.split_whitespace() {
        let cleaned = raw_tok
            .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '@' && c != '-' && c != '_')
            .to_lowercase();
        if !cleaned.starts_with('@') || cleaned.len() < 2 {
            continue;
        }
        if matches!(
            cleaned.as_str(),
            "@provider" | "@model" | "@effort" | "@you"
        ) {
            continue;
        }
        if !found.iter().any(|existing: &String| existing == &cleaned) {
            found.push(cleaned);
        }
    }
    found
}

pub fn has_sequential_cues(text: &str) -> bool {
    let low = format!(" {} ", text.to_lowercase());
    low.contains(" then ")
        || low.contains(", then ")
        || low.contains(" after ")
        || low.contains(" -> ")
        || low.contains(" followed by ")
        || low.contains(" and review")
        || low.contains(" and audit")
        || low.contains(" and check")
}

pub fn find_unknown_mention(text: &str, bots: &[Bot]) -> Option<String> {
    parse_all_mentions(text)
        .into_iter()
        .find(|mention| !bots.iter().any(|b| b.handle.eq_ignore_ascii_case(mention)))
}

fn is_supported_reference_image(path: &std::path::Path) -> bool {
    if !path.is_file() {
        return false;
    }
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .is_some_and(|ext| matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp"))
}

fn prompt_requests_reference_image(prompt: &str) -> bool {
    let low = prompt.to_lowercase();
    [
        "this pic",
        "this photo",
        "this image",
        "my pic",
        "my photo",
        "my image",
        "add this",
        "use that image",
        "use this image",
        "with my pic",
        "from above",
        "that pic",
        "that photo",
        "above image",
        "shown above",
        "attached image",
        "reference image",
        "make the text bigger",
        "darker background",
        "change background",
        "change the background",
        "remove background",
        "remove the background",
        "edit this image",
        "edit the photo",
    ]
    .iter()
    .any(|needle| low.contains(needle))
}

impl App {
    pub fn quick_spawn_specialist_bot(
        &mut self,
        role_hint: &str,
        explicit_handle: Option<&str>,
    ) -> Bot {
        let handle = explicit_handle
            .map(str::to_string)
            .unwrap_or_else(|| format!("@{}", role_hint.trim().trim_start_matches('@')));
        let name = handle.trim_start_matches('@').to_string();
        let spec = CreateBotActionSpec {
            name,
            handle,
            role: role_hint.to_string(),
            instructions: String::new(),
            avatar: String::new(),
            powers: None,
            provider: Some(self.active_provider.clone()),
            model: Some(self.active_model.clone()),
        };
        let worktree = self.active_project_dir().to_string_lossy().into_owned();
        let (bot, policy) = build_validated_bot_from_spec(
            &spec,
            &self.state.bots,
            &worktree,
            &self.active_provider,
            &self.active_model,
        );
        if let Some(store) = &self.store {
            let _ = store.save_bot(&bot, &policy.to_yaml());
        }
        self.state.bots.push(bot.clone());
        self.first_run_setup = false;
        if let Some(proj) = self.state.projects.get_mut(self.active_project_idx) {
            proj.active_bots = self.state.bots.len();
        }
        bot
    }
    /// Append a message to a thread (updating visible buffer if focused, in-memory cache, and SQLite).
    pub fn push_message_to_thread(&mut self, thread_id: &str, msg: ChatMessage) {
        let is_visible = self.thread_matches_active_direct(thread_id);
        if thread_id == "team" {
            self.state.team_messages.push(msg.clone());
        } else {
            self.thread_messages_cache
                .entry(thread_id.to_string())
                .or_default()
                .push(msg.clone());
            if is_visible {
                self.state.direct_messages.push(msg.clone());
            }
        }
        if let Some(store) = &self.store {
            let kind = if thread_id == "team" {
                "team"
            } else {
                "direct"
            };
            let _ = store.append_message(thread_id, kind, &msg, None);
        }
    }

    pub fn allocate_turn_token(&mut self) -> (u64, CancellationToken) {
        self.turn_seq = self.turn_seq.wrapping_add(1);
        let id = self.turn_seq;
        let token = CancellationToken::new();
        self.active_turn_ids.insert(id);
        self.active_turn_tokens.push(token.clone());
        (id, token)
    }

    pub fn is_turn_active(&self, turn_id: u64) -> bool {
        self.active_turn_ids.contains(&turn_id)
    }

    pub fn complete_turn_id(&mut self, turn_id: u64) {
        self.active_turn_ids.remove(&turn_id);
        if self.active_turn_ids.is_empty() {
            self.active_turn_tokens.clear();
        }
    }

    /// Mutate the specific streaming/placeholder message of a turn (matched by `placeholder_idx`
    /// and/or `bot_handle`, never blindly clobbering `.last_mut()` when parallel bots share a thread).
    pub(super) fn with_turn_message(
        &mut self,
        thread_id: &str,
        bot_handle: &str,
        placeholder_idx: Option<usize>,
        mut f: impl FnMut(&mut ChatMessage),
    ) -> Option<ChatMessage> {
        let is_vis = self.thread_matches_active_direct(thread_id);
        let mut out = None;
        if thread_id == "team" {
            if let Some(target) = find_turn_placeholder_mut(
                &mut self.state.team_messages,
                bot_handle,
                placeholder_idx,
            ) {
                f(target);
                out = Some(target.clone());
            }
        } else {
            if let Some(cache) = self.thread_messages_cache.get_mut(thread_id)
                && let Some(target) = find_turn_placeholder_mut(cache, bot_handle, placeholder_idx)
            {
                f(target);
                out = Some(target.clone());
            }
            if is_vis
                && let Some(target) = find_turn_placeholder_mut(
                    &mut self.state.direct_messages,
                    bot_handle,
                    placeholder_idx,
                )
            {
                f(target);
                if out.is_none() {
                    out = Some(target.clone());
                }
            }
        }
        out
    }

    /// Mutate the last non-user (streaming/placeholder) message of `thread_id` everywhere it lives:
    /// team list, per-thread cache and (when focused) the visible `direct_messages`.
    pub(super) fn with_thread_tail(
        &mut self,
        thread_id: &str,
        f: impl FnMut(&mut ChatMessage),
    ) -> Option<ChatMessage> {
        self.with_turn_message(thread_id, "", None, f)
    }

    pub(super) fn persist_thread_message(&self, thread_id: &str, msg: &ChatMessage) {
        if let Some(store) = &self.store {
            let kind = if thread_id == "team" {
                "team"
            } else {
                "direct"
            };
            let _ = store.append_message(thread_id, kind, msg, None);
        }
    }

    /// Cancel ALL running turns in `thread_id`: aborts their backend jobs, keeps partial replies
    /// with `⏹ Cancelled by user`, persists them, and removes them from `thread_runs`.
    pub fn cancel_thread_turn(&mut self, thread_id: &str) -> bool {
        let matching_ids: Vec<u64> = self
            .thread_runs
            .iter()
            .filter_map(|(id, run)| (run.thread_id == thread_id).then_some(*id))
            .collect();
        if matching_ids.is_empty() {
            return false;
        }
        for turn_id in matching_ids {
            if let Some(run) = self.thread_runs.remove(&turn_id) {
                if let Some(tok) = &run.cancel {
                    tok.cancel();
                }
                if run.turn_id != 0 {
                    self.complete_turn_id(run.turn_id);
                }
                self.finalize_cancelled_tail(thread_id, &run);
            }
        }
        self.sequential_bot_queue
            .retain(|(tid, _, _)| tid != thread_id);
        if self.pending_action_approval.as_ref().is_some_and(|c| {
            c.thread_id == thread_id
                && !matches!(c.kind, PendingActionKind::WardenEgressBlocked { .. })
        }) {
            self.pending_action_approval = None;
        }
        self.pending_action_queue.retain(|c| {
            c.thread_id != thread_id
                || matches!(c.kind, PendingActionKind::WardenEgressBlocked { .. })
        });
        self.promote_next_action_approval();
        if let Some(tx) = &self.dispatch_tx {
            let _ = tx.try_send(BackendDispatch::CancelTurn {
                thread_id: thread_id.to_string(),
            });
        }
        if !self.is_busy() {
            self.emit_osc(Osc7501State::Idle);
        }
        self.set_timed_toast(
            "⏹ Cancelled running agent",
            std::time::Duration::from_secs(2),
        );
        true
    }

    pub(super) fn finalize_cancelled_tail(&mut self, thread_id: &str, run: &ThreadRunState) {
        let elapsed_ms = run.started_at.elapsed().as_millis() as u64;
        let mut tools = run.tool_calls.clone();
        for tc in &mut tools {
            if tc.ok.is_none() {
                tc.ok = Some(false);
                if tc.summary.is_empty() {
                    tc.summary = "cancelled".into();
                } else {
                    tc.summary.push_str(" [cancelled]");
                }
            }
        }
        let thinking = run.thinking_buffer.trim().to_string();
        let persisted =
            self.with_turn_message(thread_id, &run.bot_handle, run.placeholder_idx, |last| {
                if !thinking.is_empty() {
                    last.thinking = Some(thinking.clone());
                }
                if !tools.is_empty() {
                    last.tool_calls = tools.clone();
                }
                last.duration_ms = Some(elapsed_ms);
                tag_cancelled(last);
            });
        if let Some(msg) = persisted {
            self.persist_thread_message(thread_id, &msg);
        }
    }

    /// Backend confirmed an abort (`CoreEvent::TurnCancelled`). Idempotent: a no-op when the UI
    /// already cleared the run (Esc path); only cleans up runs whose token was cancelled.
    pub fn handle_turn_cancelled(&mut self, thread_id: &str) {
        let stale = self.thread_runs.values().any(|r| {
            r.thread_id == thread_id && r.cancel.as_ref().is_some_and(|c| c.is_cancelled())
        });
        if stale {
            self.cancel_thread_turn(thread_id);
        }
    }

    /// A turn failed in the backend (`TurnEvent::Error`, spawn failure, fail-closed Warden, ...).
    /// Always clears the spinner state for `turn_id` and appends a clean error block to that turn's message.
    #[cfg(test)]
    pub fn fail_thread_turn(&mut self, thread_id: &str, error: &str) {
        let turn_id = self.latest_turn_id_for_thread(thread_id).unwrap_or(0);
        self.fail_thread_turn_for_turn(turn_id, thread_id, error);
    }

    pub fn fail_thread_turn_for_turn(&mut self, turn_id: u64, thread_id: &str, error: &str) {
        let removed_run = self.thread_runs.remove(&turn_id).or_else(|| {
            let fallback_id = self.latest_turn_id_for_thread(thread_id)?;
            self.thread_runs.remove(&fallback_id)
        });
        let (bot_handle, placeholder_idx) = if let Some(run) = removed_run {
            if let Some(tok) = &run.cancel {
                tok.cancel();
            }
            if run.turn_id != 0 {
                self.complete_turn_id(run.turn_id);
            }
            (run.bot_handle, run.placeholder_idx)
        } else {
            (String::new(), None)
        };
        self.sequential_bot_queue
            .retain(|(tid, _, _)| tid != thread_id);
        if self.pending_action_approval.as_ref().is_some_and(|c| {
            c.thread_id == thread_id
                && !matches!(c.kind, PendingActionKind::WardenEgressBlocked { .. })
        }) {
            self.pending_action_approval = None;
        }
        self.pending_action_queue.retain(|c| {
            c.thread_id != thread_id
                || matches!(c.kind, PendingActionKind::WardenEgressBlocked { .. })
        });
        self.promote_next_action_approval();
        let block = format!("⚠ Turn failed: {}", error.trim());
        let persisted = self.with_turn_message(thread_id, &bot_handle, placeholder_idx, |last| {
            if last.body.trim().is_empty()
                || (last.body.starts_with("(running ") && last.body.ends_with("...)"))
            {
                last.body = block.clone();
            } else if !last.body.contains(&block) {
                last.body.push_str("\n\n");
                last.body.push_str(&block);
            }
            last.thinking_expanded = false;
        });
        match persisted {
            Some(msg) => self.persist_thread_message(thread_id, &msg),
            None => {
                let handle = if !bot_handle.is_empty() {
                    bot_handle
                } else {
                    thread_id
                        .strip_prefix("direct:")
                        .unwrap_or("@bot")
                        .to_string()
                };
                self.push_message_to_thread(
                    thread_id,
                    ChatMessage {
                        sender: handle.trim_start_matches('@').to_string(),
                        handle,
                        timestamp: "now".into(),
                        body: block,
                        thinking: None,
                        thinking_expanded: false,
                        tool_calls: Vec::new(),
                        duration_ms: None,
                        ask_card: None,
                        is_user: false,
                    },
                );
            }
        }
        if thread_id != "team" && !self.thread_matches_active_direct(thread_id) {
            self.unread_threads.insert(thread_id.to_string());
        }
        let fail_status = if error.to_ascii_lowercase().contains("oom") || error.contains("137") {
            "failed"
        } else {
            "needs_you"
        };
        self.mark_mission_task_for_thread(thread_id, fail_status);
        self.sync_needs_you_osc();
        if !self.is_busy() && self.needs_you_count() == 0 {
            self.emit_osc(Osc7501State::Idle);
        }
        self.set_timed_toast(
            format!("Turn failed: {}", error.lines().next().unwrap_or("")),
            std::time::Duration::from_secs(4),
        );
    }

    /// Image result for `thread_id`. Only touches the visible `direct_messages` when that thread is
    /// focused; always persists under `thread_id` and flags the bot unread when it is not focused.
    #[cfg(test)]
    pub fn complete_image_turn(&mut self, thread_id: &str, msg: ChatMessage) {
        let turn_id = self.latest_turn_id_for_thread(thread_id).unwrap_or(0);
        self.complete_image_turn_for_turn(turn_id, thread_id, msg);
    }

    pub fn complete_image_turn_for_turn(
        &mut self,
        turn_id: u64,
        thread_id: &str,
        msg: ChatMessage,
    ) {
        let focused = self.thread_matches_active_direct(thread_id);
        self.push_message_to_thread(thread_id, msg);
        if self.thread_runs.remove(&turn_id).is_none()
            && let Some(fallback_id) = self.latest_turn_id_for_thread(thread_id)
        {
            self.thread_runs.remove(&fallback_id);
        }
        if thread_id != "team" && !focused {
            self.unread_threads.insert(thread_id.to_string());
        }
        self.auto_follow = true;
        if !self.is_busy() {
            self.emit_osc(Osc7501State::Idle);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_thread_artifact(
        &mut self,
        thread_id: &str,
        path: &str,
        kind: &str,
        prompt: &str,
        style_type: &str,
        provider: &str,
        parent_artifact_id: Option<String>,
    ) -> ThreadArtifact {
        let seq = self.turn_seq.wrapping_add(1);
        self.turn_seq = seq;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let art = ThreadArtifact {
            id: format!("art-{now}-{seq}"),
            thread_id: thread_id.to_string(),
            path: path.to_string(),
            kind: kind.to_string(),
            prompt: prompt.to_string(),
            style_type: style_type.to_string(),
            provider: provider.to_string(),
            parent_artifact_id,
            created_at: now,
        };
        let entry = self
            .thread_artifacts_cache
            .entry(thread_id.to_string())
            .or_default();
        entry.insert(0, art.clone());
        if let Some(store) = &self.store {
            let _ = store.save_thread_artifact(&art);
        }
        art
    }

    pub fn record_generated_thread_artifact(&mut self, thread_id: &str, path: &str, model: &str) {
        let (prompt, style_type, provider) = self
            .last_dispatched_image_meta
            .remove(thread_id)
            .unwrap_or_else(|| (String::new(), "generated".into(), model.to_string()));
        self.record_thread_artifact(
            thread_id,
            path,
            "generated_image",
            &prompt,
            &style_type,
            &provider,
            None,
        );
    }

    /// Collect existing image files from composer attachments, or recent thread image artifacts
    /// when the prompt refers back to an earlier image / edit request (max 3 auto artifacts).
    pub(super) fn reference_images_for_prompt(
        &self,
        thread_id: &str,
        prompt: &str,
    ) -> Vec<std::path::PathBuf> {
        let mut from_attachments: Vec<std::path::PathBuf> = Vec::new();
        for att in &self.composer_attachments {
            if is_supported_reference_image(&att.path) && !from_attachments.contains(&att.path) {
                from_attachments.push(att.path.clone());
            }
            if from_attachments.len() >= 4 {
                break;
            }
        }
        if !from_attachments.is_empty() {
            return from_attachments;
        }
        let recent = self.latest_thread_artifacts(thread_id, 20);
        let latest_is_pasted = recent.first().is_some_and(|a| a.kind == "pasted_image");
        if !prompt_requests_reference_image(prompt) && !latest_is_pasted {
            return Vec::new();
        }
        let mut out: Vec<std::path::PathBuf> = Vec::new();
        for art in recent {
            let path = std::path::PathBuf::from(&art.path);
            if is_supported_reference_image(&path) && !out.contains(&path) {
                out.push(path);
            }
            if out.len() >= 3 {
                break;
            }
        }
        out
    }

    /// Persist composer image attachments as thread artifacts so later tweaks reuse the same photo.
    pub(super) fn record_composer_attachments_as_artifacts(
        &mut self,
        thread_id: &str,
        prompt: &str,
    ) {
        let paths: Vec<std::path::PathBuf> = self
            .composer_attachments
            .iter()
            .map(|a| a.path.clone())
            .filter(|p| is_supported_reference_image(p))
            .collect();
        for path in paths {
            let p_str = path.to_string_lossy().into_owned();
            let already = self
                .latest_thread_artifacts(thread_id, 5)
                .iter()
                .any(|a| a.path == p_str);
            if !already {
                self.record_thread_artifact(
                    thread_id,
                    &p_str,
                    "pasted_image",
                    prompt,
                    "attachment",
                    "clipboard",
                    None,
                );
            }
        }
    }

    pub fn latest_thread_artifacts(&self, thread_id: &str, limit: usize) -> Vec<ThreadArtifact> {
        if let Some(cached) = self.thread_artifacts_cache.get(thread_id)
            && !cached.is_empty()
        {
            return cached.iter().take(limit).cloned().collect();
        }
        if let Some(store) = &self.store {
            return store
                .list_latest_thread_artifacts(thread_id, limit)
                .unwrap_or_default();
        }
        Vec::new()
    }

    /// Immediately hard-cancel ALL running turns / subprocesses (Ctrl+C while busy, or orphaned tokens),
    /// preserving partial replies with `⏹ Cancelled by user`.
    pub fn cancel_active_turns(&mut self) -> bool {
        if !self.is_busy() && self.active_turn_tokens.is_empty() {
            return false;
        }
        let mut seen = std::collections::HashSet::new();
        let tids: Vec<String> = self
            .thread_runs
            .values()
            .filter(|r| seen.insert(r.thread_id.clone()))
            .map(|r| r.thread_id.clone())
            .collect();
        for tid in &tids {
            self.cancel_thread_turn(tid);
        }
        for tok in self.active_turn_tokens.drain(..) {
            tok.cancel();
        }
        self.active_turn_ids.clear();

        if tids.is_empty() {
            // Orphaned tokens (no per-thread run): tag the focused thread's tail so the user sees it stopped.
            if let Some(tid) = self.focused_thread_id() {
                let persisted = self.with_thread_tail(&tid, tag_cancelled);
                if let Some(msg) = persisted {
                    self.persist_thread_message(&tid, &msg);
                }
            }
        }

        self.emit_osc(Osc7501State::Idle);
        self.set_timed_toast(
            "⏹ Cancelled running agent",
            std::time::Duration::from_secs(2),
        );
        true
    }

    pub(super) fn load_direct_history(&mut self, handle: &str) {
        let tid = self.active_thread_key_for_bot(handle);
        if let Some(cached) = self.thread_messages_cache.get(&tid)
            && (!cached.is_empty() || self.active_thread_idx > 0)
        {
            self.state.direct_messages = cached.clone();
            return;
        }
        if let Some(store) = &self.store {
            let mut msgs = store.list_messages(&tid, 100).unwrap_or_default();
            if msgs.is_empty() && self.active_thread_idx == 0 {
                let legacy_tid = format!("dm:{handle}");
                msgs = store.list_messages(&legacy_tid, 100).unwrap_or_default();
            }
            self.thread_messages_cache.insert(tid, msgs.clone());
            self.state.direct_messages = msgs;
        } else {
            self.state.direct_messages.clear();
        }
    }

    pub(super) fn update_active_abilities_for_turn(&mut self, prompt: &str, command: Option<&str>) {
        let mut engine =
            quel_core::abilities::AbilityEngine::for_project(Some(self.active_project_dir()));
        let noop = quel_core::abilities::NoopTieBreaker;
        let decision = engine.route(prompt, command, &[], &noop);
        let mut badges = Vec::new();
        for name in decision
            .always_loaded
            .iter()
            .chain(decision.turn_loaded.iter())
        {
            if let Some(bundle) = engine.get(name) {
                badges.push(crate::ui::subagents::ActiveAbilityBadge {
                    name: bundle.manifest.name.clone(),
                    lesson_count: bundle.lesson_count() as u16,
                    scope: bundle.manifest.scope.as_str().to_string(),
                });
            }
        }
        self.active_abilities = badges;
    }

    pub(super) fn send_chat_message(&mut self, text: String) {
        self.rotate_tip();
        self.update_active_abilities_for_turn(&text, None);
        if !text.trim_start().starts_with('/')
            && let Some(intent) =
                quel_core::orchestrator::detect_natural_language_split_intent(&text)
        {
            self.open_split_preflight_roster(&intent);
            return;
        }
        let attachments = std::mem::take(&mut self.composer_attachments);
        let full_text = if attachments.is_empty() {
            text
        } else {
            let mut out = text.trim_end().to_string();
            if !out.is_empty() {
                out.push_str("\n\n");
            }
            out.push_str("[Attached images]");
            for att in &attachments {
                out.push_str(&format!("\n- {}", att.path.display()));
            }
            out
        };
        let text = full_text;
        if self.mission_clarify_id.is_some() && !text.trim_start().starts_with('/') {
            let _ = self.clarify_active_mission(&text);
            return;
        }
        let user_msg = ChatMessage {
            sender: "You".into(),
            handle: "@you".into(),
            timestamp: "now".into(),
            body: self
                .pending_video_plan
                .as_ref()
                .map(|p| p.display_text.clone())
                .unwrap_or_else(|| text.clone()),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: true,
        };

        let (caller_thread_id, caller_bot_handle) = match self.state.screen.clone() {
            Screen::DirectChat { bot_handle } => {
                (self.active_thread_key_for_bot(&bot_handle), bot_handle)
            }
            Screen::Entry if self.active_bot.is_some() => {
                let bh = self.active_bot.clone().unwrap();
                self.open_direct_chat(&bh);
                (self.active_thread_key_for_bot(&bh), bh)
            }
            _ => {
                self.state.screen = Screen::TeamChat;
                (
                    "team".to_string(),
                    self.resolved_active_bot()
                        .unwrap_or_else(|| "@builder".to_string()),
                )
            }
        };

        self.push_message_to_thread(&caller_thread_id, user_msg);

        // Record any pasted image attachments as thread artifacts so follow-ups can reference/edit them
        for att in &attachments {
            let p_str = att.path.to_string_lossy().into_owned();
            self.record_thread_artifact(
                &caller_thread_id,
                &p_str,
                "pasted_image",
                &text,
                "attachment",
                "clipboard",
                None,
            );
        }

        // Unknown-@handle quick-spawn check
        // Director planning prompts can contain example @handles in the contract
        // text. Never hijack an in-flight video plan into quick-spawn confirm.
        if self.pending_video_plan.is_none()
            && let Some(unknown) = find_unknown_mention(&text, &self.state.bots)
        {
            self.pending_quick_spawn = Some(PendingQuickSpawn {
                handle: unknown.clone(),
                prompt: text,
                thread_id: caller_thread_id,
            });
            self.state.status_toast = Some(format!("Create & run {unknown}? [Enter / Esc]"));
            return;
        }

        let all_mentions = extract_mentioned_bots(&text, &self.state.bots, None);
        let is_shared_thread = caller_thread_id == "team"
            || caller_thread_id.starts_with("thread:")
            || all_mentions.len() >= 2;

        if is_shared_thread && !all_mentions.is_empty() {
            if all_mentions.len() >= 2 && has_sequential_cues(&text) {
                let first_bot = all_mentions[0].clone();
                for next_bot in all_mentions.iter().skip(1) {
                    self.sequential_bot_queue.push_back((
                        caller_thread_id.clone(),
                        next_bot.clone(),
                        text.clone(),
                    ));
                }
                self.dispatch_bot_in_shared_thread(&caller_thread_id, &first_bot, &text);
                return;
            }
            for target_bot in &all_mentions {
                self.dispatch_bot_in_shared_thread(&caller_thread_id, target_bot, &text);
            }
            return;
        }

        // Split-Thread `@botname` Delegation (1-on-1 DM on default thread):
        let mentioned_targets =
            extract_mentioned_bots(&text, &self.state.bots, Some(&caller_bot_handle));
        let mut target_thread_id = caller_thread_id.clone();
        let mut active_target_handle = caller_bot_handle.clone();
        let mut effective_user_prompt = text.clone();
        let mut delegation_origin: Option<DelegationOrigin> = None;

        if let Some(target_handle) = mentioned_targets.first() {
            match build_delegation_handoff(
                &caller_bot_handle,
                target_handle,
                &text,
                &[],
                &self.state.bots,
            ) {
                Ok(handoff) => {
                    self.state.kanban_tasks.push(KanbanTask {
                        id: handoff.id.clone(),
                        title: format!(
                            "{} -> {}: {}",
                            handoff.from_handle, handoff.to_handle, handoff.task_brief
                        ),
                        owner: handoff.to_handle.clone(),
                        lane: KanbanLane::InProgress,
                        wip_lease: Some("delegated".into()),
                    });
                    // 1. Compact Delegation Handoff Card in caller chat (`direct:@bot1` or `team`)
                    let handoff_card = ChatMessage {
                        sender: format!("Delegation {}", handoff.id),
                        handle: handoff.from_handle.clone(),
                        timestamp: "now".into(),
                        body: format!(
                            "↳ **Delegated to {}** (`{}`) · ⠋ Working...\n\
                             Task: {}\n\
                             Chain: `{}` · Press **`[g]`** to jump to {}",
                            handoff.to_handle,
                            handoff.id,
                            handoff.task_brief,
                            handoff.chain.join(" -> "),
                            handoff.to_handle,
                        ),
                        thinking: None,
                        thinking_expanded: false,
                        tool_calls: Vec::new(),
                        duration_ms: None,
                        ask_card: None,
                        is_user: false,
                    };
                    self.push_message_to_thread(&caller_thread_id, handoff_card);
                    self.last_delegation_target = Some(handoff.to_handle.clone());

                    // 2. Incoming task message in target bot's own thread (`direct:@bot2`)
                    let target_tid = format!("direct:{}", handoff.to_handle);
                    let incoming_msg = ChatMessage {
                        sender: format!("Delegated from {}", handoff.from_handle),
                        handle: handoff.from_handle.clone(),
                        timestamp: "now".into(),
                        body: format!(
                            "← Delegated from {} ({}): {}",
                            handoff.from_handle, handoff.id, handoff.task_brief
                        ),
                        thinking: None,
                        thinking_expanded: false,
                        tool_calls: Vec::new(),
                        duration_ms: None,
                        ask_card: None,
                        is_user: true,
                    };
                    self.push_message_to_thread(&target_tid, incoming_msg);

                    delegation_origin = Some(DelegationOrigin {
                        from_thread_id: caller_thread_id.clone(),
                        delegation_id: handoff.id,
                        from_handle: handoff.from_handle,
                        to_handle: handoff.to_handle.clone(),
                    });
                    target_thread_id = target_tid;
                    active_target_handle = handoff.to_handle;
                    effective_user_prompt = handoff.capsule_prompt;
                }
                Err(err) => {
                    self.state.status_toast = Some(format!("Delegation blocked: {err}"));
                }
            }
        }

        // If wired to live backend, dispatch real async CLI or Tier-1 Ollama turn
        if self.dispatch_tx.is_some() {
            let bot_opt = self
                .state
                .bots
                .iter()
                .find(|b| b.handle == active_target_handle)
                .cloned();
            let mut system_prompt = bot_opt
                .as_ref()
                .map(|b| {
                    let mut sp = build_charter_status_context(
                        b,
                        &self.state.bots,
                        &self.state.kanban_tasks,
                        &self.state.approvals,
                    );
                    // Layer 3: Inject explicit enforced role & Warden boundary reminder (intent-gated)
                    sp.push_str("\n\n");
                    sp.push_str(&quel_core::build_role_boundary_prompt_for_turn(
                        b,
                        &effective_user_prompt,
                    ));
                    sp
                })
                .unwrap_or_else(|| "You are a helpful, concise Quel engineering assistant.".into());

            if let Some(store) = self.store.clone()
                && let Ok(prelude) = store.compile_thread_prelude_text(&target_thread_id)
                && !prelude.trim().is_empty()
            {
                system_prompt.push_str("\n\n");
                system_prompt.push_str(&prelude);
            }

            // Active context prefers store pins + uncompacted tail; UI cache is the fallback.
            let active_owned: Vec<ChatMessage> = if target_thread_id != "team" {
                self.store
                    .as_ref()
                    .and_then(|store| {
                        store
                            .list_active_context_messages(&target_thread_id, 32)
                            .ok()
                    })
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            let history_slice: &[ChatMessage] = if !active_owned.is_empty() {
                active_owned.as_slice()
            } else if target_thread_id == "team" {
                &self.state.team_messages
            } else if let Some(cached) = self.thread_messages_cache.get(&target_thread_id) {
                cached.as_slice()
            } else if self.thread_matches_active_direct(&target_thread_id) {
                &self.state.direct_messages
            } else {
                &[]
            };
            let prev_len = if !active_owned.is_empty() {
                history_slice.len()
            } else {
                history_slice.len().saturating_sub(1)
            };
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
                    let clean = skill_name
                        .trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_');
                    if let Some(skill_md) = load_local_skill_content(clean) {
                        system_prompt.push_str(&format!("\n\n[SKILL: ${clean}]\n{skill_md}"));
                    }
                }
            }

            // Use the target bot's own saved provider/model/effort (especially for delegated @bot2!)
            let (runtime, model, effort) = if let Some(ref bot) = bot_opt {
                if delegation_origin.is_some() {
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
                    (prov, mdl, eff)
                } else {
                    let prov = if !self.active_provider.is_empty() {
                        self.active_provider.clone()
                    } else if !bot.provider.is_empty() {
                        bot.provider.clone()
                    } else {
                        bot.runtime.clone()
                    };
                    let mdl = if !self.active_model.is_empty() {
                        self.active_model.clone()
                    } else {
                        bot.model.clone()
                    };
                    let eff = if !self.active_effort.is_empty() {
                        self.active_effort.clone()
                    } else {
                        bot.effort.clone()
                    };
                    (prov, mdl, eff)
                }
            } else {
                (
                    if !self.active_provider.is_empty() {
                        self.active_provider.clone()
                    } else {
                        "ollama/native".into()
                    },
                    self.active_model.clone(),
                    self.active_effort.clone(),
                )
            };
            let (runtime, model) = self.route_non_coding_native(bot_opt.as_ref(), runtime, model);

            // Phase 7: Small-Model Frontier Scaffolding + AgentTube .qlesson injection
            system_prompt = boost_prompt_for_model(
                &runtime,
                &model,
                &system_prompt,
                &effective_user_prompt,
                &self.lessons,
                None,
            );

            // Interactive full-screen TUI agent handoff (e.g. `freebuff`)
            if runtime.eq_ignore_ascii_case("freebuff") {
                self.spawn_playground("freebuff", "freebuff", vec![]);
                self.state.status_toast = Some(
                    "Handing off interactive terminal to freebuff (exit freebuff to return to Quel)"
                        .into(),
                );
                return;
            }

            // Append streaming placeholder strictly inside target_thread_id (never leaks @bot2 into @bot1!)
            let placeholder = ChatMessage {
                sender: active_target_handle.trim_start_matches('@').to_string(),
                handle: active_target_handle.clone(),
                timestamp: "now".into(),
                body: String::new(),
                thinking: None,
                thinking_expanded: false,
                tool_calls: Vec::new(),
                duration_ms: None,
                ask_card: None,
                is_user: false,
            };
            if target_thread_id == "team" {
                self.state.team_messages.push(placeholder);
            } else {
                self.thread_messages_cache
                    .entry(target_thread_id.clone())
                    .or_default()
                    .push(placeholder.clone());
                if self.thread_matches_active_direct(&target_thread_id) {
                    self.state.direct_messages.push(placeholder);
                }
            }

            let active_dir = self.active_project_dir();
            let project_dir = bot_opt
                .as_ref()
                .map(|b| std::path::PathBuf::from(&b.worktree))
                .filter(|p| p.is_dir() && p != std::path::Path::new("."))
                .unwrap_or_else(|| active_dir.clone());
            let active_proj_name = if project_dir == active_dir {
                self.active_project()
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| "workspace".into())
            } else {
                project_dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "workspace".into())
            };
            let scan = self.cached_project_scan(&project_dir);
            let files_preview = if scan.top_entries.is_empty() {
                "(empty)".to_string()
            } else {
                scan.top_entries.join(", ")
            };
            let readme_snip = scan
                .readme_excerpt
                .as_deref()
                .unwrap_or("(no README excerpt)");
            system_prompt.push_str(&format!(
                "\n\n=== ACTIVE WORKSPACE PROJECT (MANDATORY SCOPE) ===\n\
                 Project Name: {active_proj_name}\n\
                 Project Root: {}\n\
                 Top-Level Files: {files_preview}\n\
                 README Excerpt: {readme_snip}\n\
                 CRITICAL: You are operating inside `{active_proj_name}` at `{}`. \
                 Inspect, reference, and generate all code/media/videos strictly for THIS project, NOT for `quel` or any other repo.\n\
                 INTERACTIVE QUESTIONS: You are running inside Quel's headless chat UI (no interactive TTY). \
                 Do NOT call interactive CLI `question` / `AskUserQuestion` tools — they fail without a TTY. \
                 Instead, ask clarifying questions directly in your text reply and optionally end with 2–4 numbered options (`1. ...`, `2. ...`) so Quel renders an interactive quick-select card.\n\
                 DEV SERVER / PREVIEW URLS: Warden isolates sandbox loopback (`localhost`) and cleans up background processes when a turn ends. \
                 Do NOT leave `npm run dev` / `next dev` running in the background expecting the user to open `localhost:3000`. \
                 Instead, verify the build (`npm run build` / `tsc`), and tell the user to run `/preview` (or `/preview <cmd>`) in Quel to launch a persistent host-reachable `http://127.0.0.1:<port>` server.\n",
                project_dir.display(),
                project_dir.display(),
            ));

            let recent_artifacts = self.latest_thread_artifacts(&target_thread_id, 3);
            if !recent_artifacts.is_empty() {
                system_prompt.push_str("\n=== THREAD ARTIFACTS (LATEST 3) ===\n");
                for art in &recent_artifacts {
                    system_prompt.push_str(&format!(
                        "- [{}] path={} | style={} | provider={} | prompt=\"{}\"\n",
                        art.kind, art.path, art.style_type, art.provider, art.prompt
                    ));
                }
            }

            // Enforce role-based read-only permission mode when bot cannot edit worktree
            let effective_perm = if let Some(ref bot) = bot_opt {
                let policy = WardenPolicySpec::for_bot(Vec::new(), bot);
                if !bot.powers.edit_worktree && !policy.run_shell {
                    PermissionMode::Plan
                } else {
                    self.permission_mode
                }
            } else {
                self.permission_mode
            };

            let prepared = PendingExecutionApproval {
                thread_id: target_thread_id,
                bot_handle: active_target_handle,
                runtime,
                model,
                effort,
                cwd: project_dir,
                system_prompt,
                user_prompt: effective_user_prompt,
                original_text: text,
                delegation_origin,
                is_kickoff: false,
            };

            self.maybe_enqueue_plainchunks_manual_approval(
                &prepared.thread_id,
                &prepared.bot_handle,
                &prepared.runtime,
                &prepared.user_prompt,
            );
            self.dispatch_prepared_turn(prepared, effective_perm);
            return;
        }

        // Demo mode response (supports split-thread delegation cleanly too!)
        self.auto_follow = true;
        let reply = ChatMessage {
            sender: active_target_handle.trim_start_matches('@').to_string(),
            handle: active_target_handle.clone(),
            timestamp: "now".into(),
            body: format!("Acknowledged (demo): \"{text}\". Running inside Warden sandbox."),
            thinking: Some(format!("Demo mode reply for {active_target_handle}.")),
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: Some(120),
            ask_card: None,
            is_user: false,
        };
        if let Some(origin) = delegation_origin {
            self.push_message_to_thread(&target_thread_id, reply.clone());
            self.unread_threads.insert(target_thread_id);
            self.post_delegation_completion_card(&origin, &reply.body, &reply.tool_calls, 120);
        } else {
            self.push_message_to_thread(&target_thread_id, reply);
        }
        self.emit_osc(Osc7501State::Running {
            bot: active_target_handle,
            task: text,
        });
    }

    /// Dispatch a BTW question against `btw_thread_id` without touching the parent chat pane.
    pub fn dispatch_btw_question(&mut self, btw_thread_id: &str, bot_handle: &str, question: &str) {
        if let Some(store) = &self.store {
            let user_msg = ChatMessage {
                sender: "You".into(),
                handle: "@you".into(),
                timestamp: "now".into(),
                body: question.to_string(),
                thinking: None,
                thinking_expanded: false,
                tool_calls: Vec::new(),
                duration_ms: None,
                ask_card: None,
                is_user: true,
            };
            let _ = store.append_message(btw_thread_id, "direct", &user_msg, None);
        }

        let bot_opt = self
            .state
            .bots
            .iter()
            .find(|b| b.handle == bot_handle)
            .cloned();
        if self.dispatch_tx.is_some() {
            let mut system_prompt = bot_opt
                .as_ref()
                .map(|b| {
                    build_charter_status_context(
                        b,
                        &self.state.bots,
                        &self.state.kanban_tasks,
                        &self.state.approvals,
                    )
                })
                .unwrap_or_else(|| "You are a helpful, concise Quel engineering assistant.".into());
            if let Some(store) = self.store.clone()
                && let Ok(prelude) = store.compile_thread_prelude_text(btw_thread_id)
                && !prelude.trim().is_empty()
            {
                system_prompt.push_str("\n\n");
                system_prompt.push_str(&prelude);
            }
            let (runtime, model, effort) = if let Some(ref bot) = bot_opt {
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
                (prov, mdl, eff)
            } else {
                (
                    self.active_provider.clone(),
                    self.active_model.clone(),
                    self.active_effort.clone(),
                )
            };
            let (runtime, model) = self.route_non_coding_native(bot_opt.as_ref(), runtime, model);
            let project_dir = self.active_project_dir();
            let prepared = PendingExecutionApproval {
                thread_id: btw_thread_id.to_string(),
                bot_handle: bot_handle.to_string(),
                runtime,
                model,
                effort,
                cwd: project_dir,
                system_prompt,
                user_prompt: question.to_string(),
                original_text: question.to_string(),
                delegation_origin: None,
                is_kickoff: false,
            };
            self.dispatch_prepared_turn(prepared, self.permission_mode);
            return;
        }

        if let Some(card) = &mut self.btw_card
            && card.btw_thread_id == btw_thread_id
        {
            card.answer = format!("BTW (demo): {question}");
        }
    }

    /// Dispatch a real ChatTurn for a `/split` or `/split race` worker task inside its isolated worktree.
    pub fn dispatch_mission_task_turn(
        &mut self,
        task: &quel_core::MissionTask,
        mission: &quel_core::Mission,
    ) {
        let prompt = if task.race_group.is_empty() {
            format!(
                "Mission ({}) goal: {}\nAssigned track: {}\nAllowed file scope: {}\nWorktree: {}\nComplete this track cleanly and concisely, respecting all pinned constraints and non-goals.",
                mission.mode,
                mission.goal,
                task.title,
                if task.file_scope.is_empty() {
                    "repository"
                } else {
                    task.file_scope.as_str()
                },
                task.worktree_path
            )
        } else {
            format!(
                "Mission race ({}) goal: {}\nTrack: {}\nIsolated worktree: {}\nSolve the mission goal cleanly in this worktree and verify with tests.",
                mission.mode, mission.goal, task.title, task.worktree_path
            )
        };

        let user_msg = ChatMessage {
            sender: "Mission".into(),
            handle: "@mission".into(),
            timestamp: "now".into(),
            body: prompt.clone(),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: true,
        };
        if let Some(store) = &self.store {
            let _ = store.append_message(&task.thread_id, "direct", &user_msg, None);
            let _ = store.update_mission_task_status(&task.id, "running");
        }
        self.thread_messages_cache
            .entry(task.thread_id.clone())
            .or_default()
            .push(user_msg);

        let bot_opt = self
            .state
            .bots
            .iter()
            .find(|b| b.handle.eq_ignore_ascii_case(&task.bot_handle))
            .cloned();
        let active_target_handle = bot_opt
            .as_ref()
            .map(|b| b.handle.clone())
            .unwrap_or_else(|| task.bot_handle.clone());
        let (runtime, model, effort) = if let Some(ref bot) = bot_opt {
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
            (prov, mdl, eff)
        } else {
            (
                self.active_provider.clone(),
                self.active_model.clone(),
                self.active_effort.clone(),
            )
        };
        let (runtime, model) = self.route_non_coding_native(bot_opt.as_ref(), runtime, model);
        let mut system_prompt = bot_opt
            .as_ref()
            .map(|b| {
                build_charter_status_context(
                    b,
                    &self.state.bots,
                    &self.state.kanban_tasks,
                    &self.state.approvals,
                )
            })
            .unwrap_or_else(|| "You are a helpful, concise Quel engineering worker.".into());
        if !mission.brief.trim().is_empty() {
            system_prompt.push_str("\n\n");
            system_prompt.push_str(&mission.brief);
        }
        if let Some(store) = self.store.clone()
            && let Ok(prelude) = store.compile_thread_prelude_text(&task.thread_id)
            && !prelude.trim().is_empty()
        {
            system_prompt.push_str("\n\n");
            system_prompt.push_str(&prelude);
        }
        let cwd = if task.worktree_path.trim().is_empty() {
            self.active_project_dir()
        } else {
            std::path::PathBuf::from(&task.worktree_path)
        };
        let placeholder = ChatMessage {
            sender: bot_opt
                .as_ref()
                .map(|b| b.name.clone())
                .unwrap_or_else(|| active_target_handle.clone()),
            handle: active_target_handle.clone(),
            timestamp: "now".into(),
            body: String::new(),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: false,
        };
        self.thread_messages_cache
            .entry(task.thread_id.clone())
            .or_default()
            .push(placeholder.clone());
        if self.thread_matches_active_direct(&task.thread_id) {
            self.state.direct_messages.push(placeholder);
        }
        let prepared = PendingExecutionApproval {
            thread_id: task.thread_id.clone(),
            bot_handle: active_target_handle,
            runtime,
            model,
            effort,
            cwd,
            system_prompt,
            user_prompt: prompt.clone(),
            original_text: prompt,
            delegation_origin: None,
            is_kickoff: false,
        };
        self.dispatch_prepared_turn(prepared, self.permission_mode);
    }

    /// Dispatch a native Mission Ability turn directly on the active thread (no blind /split).
    pub fn dispatch_mission_ability_turn(
        &mut self,
        mission: &quel_core::Mission,
        dossier: &quel_core::abilities::PreflightDossier,
    ) {
        let ability = quel_core::abilities::AbilityKind::from_mode_str(&mission.mode);
        let Some(thread_id) = self.active_engine_thread_id() else {
            self.state.status_toast = Some("Open a thread to run a mission".into());
            return;
        };
        let bot_handle = self
            .resolved_active_bot()
            .unwrap_or_else(|| "@builder".to_string());
        let bot_opt = self
            .state
            .bots
            .iter()
            .find(|b| b.handle.eq_ignore_ascii_case(&bot_handle))
            .cloned();
        let active_target_handle = bot_opt
            .as_ref()
            .map(|b| b.handle.clone())
            .unwrap_or_else(|| bot_handle.clone());

        let visible_prompt = format!(
            "[Mission · {}] {}",
            ability.badge(),
            if mission.goal.trim().is_empty() {
                "Inspect workspace"
            } else {
                mission.goal.trim()
            }
        );
        let user_msg = ChatMessage {
            sender: "You".into(),
            handle: "@you".into(),
            timestamp: "now".into(),
            body: visible_prompt.clone(),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: true,
        };
        if let Some(store) = &self.store {
            let _ = store.append_message(&thread_id, "direct", &user_msg, None);
        }
        self.thread_messages_cache
            .entry(thread_id.clone())
            .or_default()
            .push(user_msg.clone());
        if self.thread_matches_active_direct(&thread_id) {
            self.state.direct_messages.push(user_msg);
        }

        let (runtime, model, effort) = if let Some(ref bot) = bot_opt {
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
            (prov, mdl, eff)
        } else {
            (
                self.active_provider.clone(),
                self.active_model.clone(),
                self.active_effort.clone(),
            )
        };
        let (runtime, model) = self.route_non_coding_native(bot_opt.as_ref(), runtime, model);
        let mut system_prompt = bot_opt
            .as_ref()
            .map(|b| {
                build_charter_status_context(
                    b,
                    &self.state.bots,
                    &self.state.kanban_tasks,
                    &self.state.approvals,
                )
            })
            .unwrap_or_else(|| "You are a helpful, concise Quel engineering assistant.".into());
        if let Some(store) = self.store.clone()
            && let Ok(prelude) = store.compile_thread_prelude_text(&thread_id)
            && !prelude.trim().is_empty()
        {
            system_prompt.push_str("\n\n");
            system_prompt.push_str(&prelude);
        }
        let compiled_ability = quel_core::abilities::compile_ability_prompt(mission, dossier);
        system_prompt.push_str("\n\n");
        system_prompt.push_str(&compiled_ability);

        let placeholder = ChatMessage {
            sender: bot_opt
                .as_ref()
                .map(|b| b.name.clone())
                .unwrap_or_else(|| active_target_handle.clone()),
            handle: active_target_handle.clone(),
            timestamp: "now".into(),
            body: String::new(),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: false,
        };
        self.thread_messages_cache
            .entry(thread_id.clone())
            .or_default()
            .push(placeholder.clone());
        if self.thread_matches_active_direct(&thread_id) {
            self.state.direct_messages.push(placeholder);
        }

        let effective_mode = if ability.is_read_only() {
            PermissionMode::Plan
        } else {
            self.permission_mode
        };
        let prepared = PendingExecutionApproval {
            thread_id,
            bot_handle: active_target_handle,
            runtime,
            model,
            effort,
            cwd: self.active_project_dir(),
            system_prompt,
            user_prompt: compiled_ability,
            original_text: visible_prompt,
            delegation_origin: None,
            is_kickoff: false,
        };
        self.dispatch_prepared_turn(prepared, effective_mode);
    }

    pub fn dispatch_bot_in_shared_thread(
        &mut self,
        thread_id: &str,
        bot_handle: &str,
        prompt: &str,
    ) {
        let bot_opt = self
            .state
            .bots
            .iter()
            .find(|b| b.handle.eq_ignore_ascii_case(bot_handle))
            .cloned();
        let active_target_handle = bot_opt
            .as_ref()
            .map(|b| b.handle.clone())
            .unwrap_or_else(|| bot_handle.to_string());
        let (runtime, model, effort) = if let Some(ref bot) = bot_opt {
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
            (prov, mdl, eff)
        } else {
            (
                self.active_provider.clone(),
                self.active_model.clone(),
                self.active_effort.clone(),
            )
        };
        let (runtime, model) = self.route_non_coding_native(bot_opt.as_ref(), runtime, model);

        if self.dispatch_tx.is_some() {
            let mut system_prompt = if let Some(ref bot) = bot_opt {
                let mut sp = build_charter_status_context(
                    bot,
                    &self.state.bots,
                    &self.state.kanban_tasks,
                    &self.state.approvals,
                );
                sp.push_str("\n\n");
                sp.push_str(&quel_core::build_role_boundary_prompt_for_turn(bot, prompt));
                sp
            } else {
                "You are a Quel AI agent.".into()
            };
            let active_dir = self.active_project_dir();
            let project_dir = bot_opt
                .as_ref()
                .map(|b| std::path::PathBuf::from(&b.worktree))
                .filter(|p| p.is_dir() && p != std::path::Path::new("."))
                .unwrap_or_else(|| active_dir.clone());
            let recent_artifacts = self.latest_thread_artifacts(thread_id, 3);
            if !recent_artifacts.is_empty() {
                system_prompt.push_str("\n\n=== THREAD ARTIFACTS (LATEST 3) ===\n");
                for art in &recent_artifacts {
                    system_prompt.push_str(&format!(
                        "- [{}] path={} | style={} | provider={} | prompt=\"{}\"\n",
                        art.kind, art.path, art.style_type, art.provider, art.prompt
                    ));
                }
            }

            let placeholder = ChatMessage {
                sender: active_target_handle.trim_start_matches('@').to_string(),
                handle: active_target_handle.clone(),
                timestamp: "now".into(),
                body: String::new(),
                thinking: None,
                thinking_expanded: false,
                tool_calls: Vec::new(),
                duration_ms: None,
                ask_card: None,
                is_user: false,
            };
            if thread_id == "team" {
                self.state.team_messages.push(placeholder);
            } else {
                self.thread_messages_cache
                    .entry(thread_id.to_string())
                    .or_default()
                    .push(placeholder.clone());
                if self.thread_matches_active_direct(thread_id) {
                    self.state.direct_messages.push(placeholder);
                }
            }

            let effective_perm = if let Some(ref bot) = bot_opt {
                let policy = WardenPolicySpec::for_bot(Vec::new(), bot);
                if !bot.powers.edit_worktree && !policy.run_shell {
                    PermissionMode::Plan
                } else {
                    self.permission_mode
                }
            } else {
                self.permission_mode
            };

            let prepared = PendingExecutionApproval {
                thread_id: thread_id.to_string(),
                bot_handle: active_target_handle,
                runtime,
                model,
                effort,
                cwd: project_dir,
                system_prompt,
                user_prompt: prompt.to_string(),
                original_text: prompt.to_string(),
                delegation_origin: None,
                is_kickoff: false,
            };
            self.dispatch_prepared_turn(prepared, effective_perm);
        } else {
            let reply = ChatMessage {
                sender: active_target_handle.trim_start_matches('@').to_string(),
                handle: active_target_handle,
                timestamp: "now".into(),
                body: format!("Acknowledged (demo) in shared thread: \"{prompt}\""),
                thinking: None,
                thinking_expanded: false,
                tool_calls: Vec::new(),
                duration_ms: Some(40),
                ask_card: None,
                is_user: false,
            };
            self.push_message_to_thread(thread_id, reply);
        }
    }

    /// Auto-dispatch a real read-only / draft-only kickoff turn immediately after spawning a bot.
    pub fn dispatch_kickoff_turn(&mut self, bot: &Bot) {
        let thread_id = format!("direct:{}", bot.handle);
        let scan = scan_project_readonly(&bot.worktree);
        let kickoff_prompt =
            build_kickoff_prompt(bot, &scan, &self.state.bots, &self.state.kanban_tasks);

        if self.dispatch_tx.is_none() {
            // Demo / offline fallback: keep proactive greeting message
            let proactive_msg =
                build_proactive_first_message(bot, &self.state.bots, &self.state.kanban_tasks);
            self.push_message_to_thread(&thread_id, proactive_msg);
            return;
        }

        let mut system_prompt = build_charter_status_context(
            bot,
            &self.state.bots,
            &self.state.kanban_tasks,
            &self.state.approvals,
        );
        system_prompt.push_str("\n\n");
        system_prompt.push_str(&build_role_boundary_prompt(bot));

        let provider = if !bot.provider.trim().is_empty() {
            bot.provider.clone()
        } else {
            bot.runtime.clone()
        };
        let model = if !bot.model.trim().is_empty() {
            bot.model.clone()
        } else {
            default_model_for_provider(&provider).to_string()
        };
        let effort = if !bot.effort.trim().is_empty() {
            bot.effort.clone()
        } else {
            "high".to_string()
        };
        let (provider, model) = self.route_non_coding_native(Some(bot), provider, model);

        let placeholder = ChatMessage {
            sender: bot.name.clone(),
            handle: bot.handle.clone(),
            timestamp: "now".into(),
            body: String::new(),
            thinking: Some(format!(
                "Auto-kickoff: scanning `{}` ({} entries) in read-only mode...",
                scan.project_name,
                scan.top_entries.len()
            )),
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: false,
        };
        self.thread_messages_cache
            .entry(thread_id.clone())
            .or_default()
            .push(placeholder.clone());
        if self.thread_matches_active_direct(&thread_id) {
            self.state.direct_messages.push(placeholder);
        }

        let cwd = std::path::PathBuf::from(&bot.worktree);
        let cwd = if cwd.is_dir() {
            cwd
        } else {
            self.active_project_dir()
        };

        let prepared = PendingExecutionApproval {
            thread_id,
            bot_handle: bot.handle.clone(),
            runtime: provider,
            model,
            effort,
            cwd,
            system_prompt,
            user_prompt: kickoff_prompt,
            original_text: format!("Auto-kickoff onboarding for {}", bot.handle),
            delegation_origin: None,
            is_kickoff: true,
        };
        // Strictly read-only / draft-only mode (no code writes or external actions before confirmation)
        self.dispatch_prepared_turn(prepared, PermissionMode::Plan);
    }

    /// Worktree + least-privilege Warden policy for a bot's turn. `Plan` mode is strictly read-only.
    /// Merges any workspace-scoped host overrides persisted in SQLite `kv_settings`
    /// (`warden_allow_hosts:<project>:<runtime>`) and one-shot `extra_allow_hosts`.
    pub(super) fn sandbox_inputs_for(
        &self,
        bot_handle: &str,
        cwd: &std::path::Path,
        runtime: &str,
        mode: PermissionMode,
        extra_allow_hosts: &[String],
    ) -> (std::path::PathBuf, WardenPolicySpec) {
        let mut policy = match self.state.bots.iter().find(|b| b.handle == bot_handle) {
            Some(bot) => {
                let mut scoped = bot.clone();
                scoped.worktree = cwd.to_string_lossy().into_owned();
                WardenPolicySpec::for_bot(Vec::new(), &scoped)
            }
            None => {
                // Unknown bot: read-only worktree, no shell.
                let mut p = WardenPolicySpec::for_worktree(Vec::new(), cwd.to_path_buf());
                p.write_paths.clear();
                p.run_shell = false;
                p
            }
        };
        if mode == PermissionMode::Plan {
            policy.write_paths.clear();
            policy.run_shell = false;
        }
        let proj_key = cwd.to_string_lossy().into_owned();
        if let Some(store) = &self.store {
            for h in load_workspace_warden_allow_hosts(store, &proj_key, runtime) {
                if !policy.allow_hosts.iter().any(|x| x == &h) {
                    policy.allow_hosts.push(h);
                }
            }
        }
        let rt_key = canonical_provider_key(runtime);
        if let Some(mem_hosts) = self.workspace_warden_allow_hosts.get(&(proj_key, rt_key)) {
            for h in mem_hosts {
                if !policy.allow_hosts.iter().any(|x| x == h) {
                    policy.allow_hosts.push(h.clone());
                }
            }
        }
        for h in extra_allow_hosts {
            let trimmed = h.trim();
            if !trimmed.is_empty() && !policy.allow_hosts.iter().any(|x| x == trimmed) {
                policy.allow_hosts.push(trimmed.to_string());
            }
        }
        (cwd.to_path_buf(), policy)
    }

    pub(super) fn append_retry_placeholder(&mut self, thread_id: &str, bot_handle: &str) {
        let placeholder = ChatMessage {
            sender: bot_handle.trim_start_matches('@').to_string(),
            handle: bot_handle.to_string(),
            timestamp: "now".into(),
            body: String::new(),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: false,
        };
        if thread_id == "team" {
            self.state.team_messages.push(placeholder);
        } else {
            self.thread_messages_cache
                .entry(thread_id.to_string())
                .or_default()
                .push(placeholder.clone());
            if self.thread_matches_active_direct(thread_id) {
                self.state.direct_messages.push(placeholder);
            }
        }
    }

    pub(super) fn dispatch_prepared_turn(
        &mut self,
        req: PendingExecutionApproval,
        effective_mode: PermissionMode,
    ) {
        self.dispatch_prepared_turn_with_extra_hosts(req, effective_mode, &[]);
    }

    pub(super) fn dispatch_prepared_turn_with_extra_hosts(
        &mut self,
        req: PendingExecutionApproval,
        effective_mode: PermissionMode,
        extra_allow_hosts: &[String],
    ) {
        if self.thread_runs.len() >= quel_core::max_parallel_bots()
            && !self.has_running_turn_in_thread(&req.thread_id)
        {
            self.state.status_toast = Some(format!(
                "8 GB safety: max {} concurrent worker bots",
                quel_core::max_parallel_bots()
            ));
            return;
        }
        let (turn_id, cancel) = self.allocate_turn_token();
        let (worktree, warden_policy) = self.sandbox_inputs_for(
            &req.bot_handle,
            &req.cwd,
            &req.runtime,
            effective_mode,
            extra_allow_hosts,
        );
        let allow_unsandboxed = self.allow_unsandboxed;
        let sandbox_network_mode = self.sandbox_network_mode;
        let retry_req = req.clone();
        let resume_session = self
            .cli_session_ids
            .get(&(req.thread_id.clone(), req.bot_handle.clone()))
            .cloned();
        let sent = self.dispatch_tx.as_ref().is_some_and(|tx| {
            tx.try_send(BackendDispatch::ChatTurn {
                turn_id,
                cancel: cancel.clone(),
                thread_id: req.thread_id.clone(),
                bot_handle: req.bot_handle.clone(),
                runtime: req.runtime.clone(),
                model: req.model.clone(),
                effort: req.effort.clone(),
                worktree,
                warden_policy,
                allow_unsandboxed,
                sandbox_network_mode,
                permission_mode: effective_mode,
                system_prompt: req.system_prompt,
                user_prompt: req.user_prompt,
                resume_session,
            })
            .is_ok()
        });
        if sent {
            self.auto_follow = true;
            let runtime_label = format!(
                "{} · {} [{}]",
                req.bot_handle,
                quel_core::format_runtime_model(&req.runtime, &req.model),
                effective_mode.label()
            );
            let placeholder_idx = if req.thread_id == "team" {
                self.state.team_messages.len().checked_sub(1)
            } else {
                self.thread_messages_cache
                    .get(&req.thread_id)
                    .and_then(|v| v.len().checked_sub(1))
                    .or_else(|| {
                        self.thread_matches_active_direct(&req.thread_id)
                            .then(|| self.state.direct_messages.len().checked_sub(1))
                            .flatten()
                    })
            };
            let start_phase = if allow_unsandboxed {
                LiveRunPhase::Starting
            } else {
                LiveRunPhase::LaunchingWarden
            };
            // Capture invisible pre-turn WIP snapshot (`refs/quel/snapshots/...`) for deterministic
            // end-of-turn Files Changed card & 1-key `[u]` undo.
            if let Some(snap_ref) =
                quel_core::capture_pre_turn_snapshot(&req.cwd, &req.thread_id, turn_id)
            {
                self.turn_snapshots_in_flight
                    .insert(turn_id, (req.cwd.clone(), snap_ref));
            }
            self.thread_runs.insert(
                turn_id,
                ThreadRunState::new(runtime_label, req.delegation_origin, req.is_kickoff)
                    .with_target(
                        req.thread_id.clone(),
                        req.bot_handle.clone(),
                        placeholder_idx,
                    )
                    .with_phase(start_phase)
                    .bind_turn(turn_id, cancel)
                    .with_retry(retry_req, effective_mode),
            );
            self.state.status_toast = Some(format!(
                "Running {} ({} · {}) [{}] in {}...",
                req.runtime,
                req.model,
                req.effort,
                effective_mode.label(),
                req.cwd.display()
            ));
            self.emit_osc(Osc7501State::Running {
                bot: req.bot_handle,
                task: req.original_text,
            });
        } else {
            self.state.status_toast = Some("Backend worker channel closed — restart Quel".into());
        }
    }

    pub fn thread_matches_active_direct(&self, thread_id: &str) -> bool {
        if thread_id == "team" {
            return matches!(self.state.screen, Screen::TeamChat);
        }
        match &self.state.screen {
            Screen::DirectChat { bot_handle } => {
                self.active_thread_key_for_bot(bot_handle) == thread_id
            }
            _ => false,
        }
    }

    #[cfg(test)]
    pub fn append_thinking_delta(&mut self, thread_id: &str, text: &str) {
        let turn_id = self.latest_turn_id_for_thread(thread_id).unwrap_or(0);
        self.append_thinking_delta_for_turn(turn_id, thread_id, text);
    }

    pub fn append_thinking_delta_for_turn(&mut self, turn_id: u64, thread_id: &str, text: &str) {
        let (bot_handle, placeholder_idx) = if let Some(run) = self.thread_runs.get_mut(&turn_id) {
            if !run.thinking_buffer.is_empty() && !run.thinking_buffer.ends_with('\n') {
                run.thinking_buffer.push('\n');
            }
            run.thinking_buffer.push_str(text);
            run.set_activity_phase(LiveRunPhase::Reasoning);
            (run.bot_handle.clone(), run.placeholder_idx)
        } else {
            (String::new(), None)
        };

        self.with_turn_message(thread_id, &bot_handle, placeholder_idx, |target| {
            let entry = target.thinking.get_or_insert_with(String::new);
            if !entry.is_empty() && !entry.ends_with('\n') {
                entry.push('\n');
            }
            entry.push_str(text);
        });
    }

    #[cfg(test)]
    pub fn record_tool_started(&mut self, thread_id: &str, name: String, summary: String) {
        let turn_id = self.latest_turn_id_for_thread(thread_id).unwrap_or(0);
        self.record_tool_started_for_turn(turn_id, thread_id, name, summary);
    }

    pub fn record_tool_started_for_turn(
        &mut self,
        turn_id: u64,
        thread_id: &str,
        name: String,
        summary: String,
    ) {
        let lower_name = name.to_lowercase();
        let maybe_action = if [
            "edit",
            "write",
            "edit_file",
            "write_file",
            "patch",
            "str_replace",
            "notebook_edit",
            "apply_patch",
            "file_edit",
        ]
        .iter()
        .any(|n| lower_name.contains(n))
        {
            if summary.trim().is_empty() {
                None
            } else {
                Some(PendingActionKind::FileEdit {
                    path: summary.clone(),
                    diff_preview: format!("~ {name} {summary}"),
                })
            }
        } else if [
            "bash",
            "shell",
            "run_command",
            "exec",
            "terminal",
            "execute",
            "run_shell",
            "shell_exec",
            "bash_tool",
            "command",
        ]
        .iter()
        .any(|n| lower_name.contains(n))
        {
            if summary.trim().is_empty() {
                None
            } else {
                Some(PendingActionKind::ShellCommand {
                    command: summary.clone(),
                })
            }
        } else {
            None
        };
        if let Some(action) = maybe_action {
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
                .or_else(|| self.resolved_active_bot())
                .unwrap_or_else(|| "@bot".into());
            // F1: External CLIs emit `ToolStarted` *after* starting the tool inside Warden;
            // the UI card is observational (clearly labeled "running in Warden · Esc stops")
            // while Warden enforces the OS sandbox boundary and Reject sends a pivot instruction.
            let _ = self.request_action_approval(thread_id.to_string(), bot_handle, action);
        }

        let summary =
            quel_core::truncate_utf8_bytes(&summary, quel_core::MAX_CAPTURED_OUTPUT_BYTES);
        let run = self.thread_runs.entry(turn_id).or_insert_with(|| {
            ThreadRunState::new("agent".into(), None, false).with_target(thread_id, "", None)
        });
        run.tool_calls.push(ToolCallRecord {
            name,
            summary,
            ok: None,
            duration_ms: None,
        });
        run.tool_started_at.push(std::time::Instant::now());
        run.set_activity_phase(LiveRunPhase::Tool);
        if run.tool_calls.len() > 24 {
            run.tool_calls.remove(0);
            run.tool_started_at.remove(0);
        }
    }

    #[cfg(test)]
    pub fn record_tool_finished(
        &mut self,
        thread_id: &str,
        name: String,
        ok: bool,
        summary: String,
    ) {
        let turn_id = self.latest_turn_id_for_thread(thread_id).unwrap_or(0);
        self.record_tool_finished_for_turn(turn_id, thread_id, name, ok, summary);
    }

    pub fn record_tool_finished_for_turn(
        &mut self,
        turn_id: u64,
        thread_id: &str,
        name: String,
        ok: bool,
        summary: String,
    ) {
        let summary =
            quel_core::truncate_utf8_bytes(&summary, quel_core::MAX_CAPTURED_OUTPUT_BYTES);
        let run = self.thread_runs.entry(turn_id).or_insert_with(|| {
            ThreadRunState::new("agent".into(), None, false).with_target(thread_id, "", None)
        });
        if let Some(pos) = run
            .tool_calls
            .iter()
            .rposition(|tc| tc.name == name && tc.ok.is_none())
        {
            let elapsed_ms = run
                .tool_started_at
                .get(pos)
                .map(|t| t.elapsed().as_millis() as u64);
            let tc = &mut run.tool_calls[pos];
            tc.ok = Some(ok);
            tc.duration_ms = elapsed_ms;
            if !summary.is_empty() {
                tc.summary = summary;
            }
        } else {
            run.tool_calls.push(ToolCallRecord {
                name,
                summary,
                ok: Some(ok),
                duration_ms: Some(0),
            });
            run.tool_started_at.push(std::time::Instant::now());
            if run.tool_calls.len() > 24 {
                run.tool_calls.remove(0);
                run.tool_started_at.remove(0);
            }
        }
        run.refresh_phase();
    }

    #[cfg(test)]
    pub fn append_stream_delta(&mut self, thread_id: &str, delta: &str) {
        let turn_id = self.latest_turn_id_for_thread(thread_id).unwrap_or(0);
        self.append_stream_delta_for_turn(turn_id, thread_id, delta);
    }

    pub fn append_stream_delta_for_turn(&mut self, turn_id: u64, thread_id: &str, delta: &str) {
        let (bot_handle, placeholder_idx) = if let Some(run) = self.thread_runs.get_mut(&turn_id) {
            run.stream_buffer.push_str(delta);
            run.set_activity_phase(LiveRunPhase::Writing);
            (run.bot_handle.clone(), run.placeholder_idx)
        } else {
            (String::new(), None)
        };
        if let Some(card) = &mut self.btw_card
            && card.btw_thread_id == thread_id
        {
            card.answer.push_str(delta);
            return;
        }
        self.with_turn_message(thread_id, &bot_handle, placeholder_idx, |target| {
            if target.body.starts_with("(running ") && target.body.ends_with("...)") {
                target.body.clear();
            }
            target.body.push_str(delta);
        });
    }

    #[cfg(test)]
    pub fn finish_stream_turn(&mut self, thread_id: &str, full_text: String, model: &str) {
        let turn_id = self.latest_turn_id_for_thread(thread_id).unwrap_or(0);
        self.finish_stream_turn_for_turn(turn_id, thread_id, full_text, model);
    }

    pub fn finish_stream_turn_for_turn(
        &mut self,
        turn_id: u64,
        thread_id: &str,
        full_text: String,
        model: &str,
    ) {
        let finished_run = self.thread_runs.remove(&turn_id).or_else(|| {
            let fallback_id = self.latest_turn_id_for_thread(thread_id)?;
            self.thread_runs.remove(&fallback_id)
        });
        let run_bot_handle = finished_run
            .as_ref()
            .map(|r| r.bot_handle.clone())
            .unwrap_or_default();
        let run_placeholder_idx = finished_run.as_ref().and_then(|r| r.placeholder_idx);
        let elapsed_ms = finished_run
            .as_ref()
            .map(|r| r.started_at.elapsed().as_millis() as u64);
        let run_thinking = finished_run
            .as_ref()
            .map(|r| r.thinking_buffer.trim().to_string())
            .filter(|s| !s.is_empty());
        let mut run_tools = finished_run
            .as_ref()
            .map(|r| r.tool_calls.clone())
            .unwrap_or_default();
        for tc in &mut run_tools {
            if tc.ok.is_none() {
                tc.ok = Some(true);
            }
        }
        let delegation_origin = finished_run
            .as_ref()
            .and_then(|r| r.delegation_origin.clone());
        let is_kickoff = finished_run.as_ref().is_some_and(|r| r.is_kickoff);
        let captured_ask_card = finished_run
            .as_ref()
            .and_then(|r| r.captured_ask_card.clone());
        let is_visible_thread = self.thread_matches_active_direct(thread_id);
        let handle_fallback = thread_id
            .strip_prefix("direct:")
            .or_else(|| thread_id.strip_prefix("dm:"))
            .unwrap_or("@bot")
            .to_string();

        // Drop auto-approved tool cards when the turn ends; keep manual approvals until [y]/[a]/[n].
        if let Some(card) = self.pending_action_approval.as_ref()
            && card.thread_id == thread_id
            && !matches!(card.kind, PendingActionKind::WardenEgressBlocked { .. })
            && self.is_action_auto_allowed_for_thread(thread_id, &card.kind)
        {
            self.pending_action_approval = None;
            self.promote_next_action_approval();
        }

        let extracted_bots = extract_quel_create_bot_actions(&full_text);
        let extracted_images =
            quel_core::extract_quel_image_gen_blocks(&extracted_bots.cleaned_text);
        let image_requests = extracted_images.requests;
        let cleaned_reply_text = extracted_images.cleaned_text;

        if let Some(card) = &mut self.btw_card
            && card.btw_thread_id == thread_id
        {
            card.answer = cleaned_reply_text.clone();
            if let Some(store) = &self.store {
                let msg = ChatMessage {
                    sender: if !run_bot_handle.is_empty() {
                        run_bot_handle.trim_start_matches('@').to_string()
                    } else {
                        "bot".into()
                    },
                    handle: if !run_bot_handle.is_empty() {
                        run_bot_handle.clone()
                    } else {
                        "@bot".into()
                    },
                    timestamp: "now".into(),
                    body: cleaned_reply_text,
                    thinking: run_thinking.clone(),
                    thinking_expanded: false,
                    tool_calls: run_tools.clone(),
                    duration_ms: elapsed_ms,
                    ask_card: None,
                    is_user: false,
                };
                let _ = store.append_message(thread_id, "direct", &msg, None);
            }
            self.thread_runs.remove(&turn_id);
            self.state.status_toast = Some(format!("Completed BTW ({model})"));
            return;
        }

        let mut created_bot_cards: Vec<String> = Vec::new();
        let creator_handle = if !run_bot_handle.is_empty() {
            run_bot_handle.as_str()
        } else {
            handle_fallback.as_str()
        };
        let creator_bot = self
            .state
            .bots
            .iter()
            .find(|b| b.handle == creator_handle)
            .cloned();
        let creator_is_readonly = creator_bot
            .as_ref()
            .is_some_and(|b| !b.powers.edit_worktree && !b.powers.run_shell);

        if !extracted_bots.specs.is_empty() && !creator_is_readonly {
            let worktree = self.active_project_dir().to_string_lossy().into_owned();
            let def_prov = self.active_provider.clone();
            let def_mod = self.active_model.clone();
            for spec in &extracted_bots.specs {
                let (bot, policy) = quel_core::build_attenuated_bot_from_spec(
                    spec,
                    creator_bot.as_ref(),
                    &self.state.bots,
                    &worktree,
                    &def_prov,
                    &def_mod,
                );
                let warden_yaml = policy.to_yaml();
                let is_privileged = bot.powers.edit_worktree || policy.run_shell;
                let access_tag = if !bot.powers.edit_worktree && !policy.run_shell {
                    "read-only"
                } else if bot.powers.edit_worktree && !policy.run_shell {
                    "edits"
                } else {
                    "edits + shell"
                };

                if is_privileged {
                    // Require explicit inline user confirmation before persisting any bot with write/shell powers.
                    let handle = bot.handle.clone();
                    let role_lbl = bot.role.label().to_string();
                    let avatar = bot.resolved_avatar().to_string();
                    self.request_action_approval(
                        thread_id.to_string(),
                        creator_handle.to_string(),
                        PendingActionKind::CreatePrivilegedBot {
                            bot: Box::new(bot),
                            warden_yaml,
                            access_tag: access_tag.to_string(),
                        },
                    );
                    created_bot_cards.push(format!(
                        "⚠ Pending approval to create {avatar} {handle} ({role_lbl} · {access_tag}) — press [1] Approve, [2] Read-only, [3] Reject"
                    ));
                    run_tools.push(ToolCallRecord {
                        name: "create_bot".into(),
                        summary: format!("{handle} ({access_tag}, awaiting approval)"),
                        ok: None,
                        duration_ms: None,
                    });
                } else {
                    if let Some(store) = &self.store {
                        let _ = store.save_bot(&bot, &warden_yaml);
                    }
                    let card_line = format!(
                        "✨ Created {} {} ({} · {}) — ready to use",
                        bot.resolved_avatar(),
                        bot.handle,
                        bot.role.label(),
                        access_tag
                    );
                    run_tools.push(ToolCallRecord {
                        name: "create_bot".into(),
                        summary: format!("{} ({})", bot.handle, access_tag),
                        ok: Some(true),
                        duration_ms: None,
                    });
                    created_bot_cards.push(card_line);
                    self.state.bots.push(bot);
                    self.first_run_setup = false;
                }
            }
            if let Some(proj) = self.state.projects.get_mut(self.active_project_idx) {
                proj.active_bots = self.state.bots.len();
            }
        }

        // Separate leading short narration lines into collapsible `thinking` only if no explicit thinking arrived
        let paragraphs: Vec<&str> = cleaned_reply_text
            .split("\n\n")
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
            .collect();
        let (final_thinking_from_body, mut final_body) = if run_thinking.is_none()
            && paragraphs.len() >= 3
            && paragraphs[0].len() < 160
            && (paragraphs[0].starts_with("I'll ")
                || paragraphs[0].starts_with("Let me ")
                || paragraphs[0].starts_with("Checking "))
        {
            let split_at = paragraphs.len() - 1;
            (
                Some(paragraphs[..split_at].join("\n")),
                paragraphs[split_at].to_string(),
            )
        } else {
            (None, cleaned_reply_text)
        };

        if !created_bot_cards.is_empty() {
            if !final_body.is_empty() {
                final_body.push_str("\n\n");
            }
            final_body.push_str(&created_bot_cards.join("\n"));
        }

        let ask_card = captured_ask_card.or_else(|| {
            if is_kickoff
                || final_body.contains('?')
                || final_body.contains("\n1. ")
                || final_body.contains("\n1) ")
            {
                parse_ask_card_from_reply(&handle_fallback, &final_body)
            } else {
                None
            }
        });
        if self.preview_server.is_none()
            && (final_body.contains("http://localhost:")
                || final_body.contains("http://127.0.0.1:"))
        {
            self.state.status_toast = Some(
                "Tip: Run `/preview` to launch a host-reachable dev server (Warden isolates sandbox localhost)".into(),
            );
        }

        let finalize_msg = |msg: &mut ChatMessage| {
            msg.body = final_body.clone();
            if let Some(ref th) = run_thinking {
                msg.thinking = Some(th.clone());
            } else if let Some(ref th) = final_thinking_from_body {
                msg.thinking = Some(th.clone());
            }
            msg.thinking_expanded = false;
            msg.tool_calls = run_tools.clone();
            msg.duration_ms = elapsed_ms;
            if ask_card.is_some() {
                msg.ask_card = ask_card.clone();
            }
        };

        let mut persisted_msg = self.with_turn_message(
            thread_id,
            &run_bot_handle,
            run_placeholder_idx,
            finalize_msg,
        );
        // Compute deterministic end-of-turn `Files Changed` summary against the pre-turn WIP snapshot.
        if let Some((snap_wt, snap_ref)) = self.turn_snapshots_in_flight.remove(&turn_id) {
            let summary = quel_core::compute_files_changed_since(&snap_wt, &snap_ref);
            if !summary.files.is_empty() {
                let target_idx = run_placeholder_idx.unwrap_or_else(|| {
                    if thread_id == "team" {
                        self.state.team_messages.len().saturating_sub(1)
                    } else {
                        self.direct_messages_for_thread(thread_id)
                            .len()
                            .saturating_sub(1)
                    }
                });
                self.turn_files_by_msg
                    .insert((thread_id.to_string(), target_idx), summary);
            }
        }
        if thread_id != "team" {
            if persisted_msg.is_none() {
                let effective_handle = if !run_bot_handle.is_empty() {
                    run_bot_handle.clone()
                } else {
                    handle_fallback.clone()
                };
                let mut msg = ChatMessage {
                    sender: effective_handle.trim_start_matches('@').to_string(),
                    handle: effective_handle,
                    timestamp: "now".into(),
                    body: String::new(),
                    thinking: None,
                    thinking_expanded: false,
                    tool_calls: Vec::new(),
                    duration_ms: None,
                    ask_card: None,
                    is_user: false,
                };
                finalize_msg(&mut msg);
                self.thread_messages_cache
                    .entry(thread_id.to_string())
                    .or_default()
                    .push(msg.clone());
                if is_visible_thread {
                    self.state.direct_messages.push(msg.clone());
                }
                persisted_msg = Some(msg);
            }
            if !is_visible_thread {
                self.unread_threads.insert(thread_id.to_string());
            }
        }

        if let Some(store) = &self.store
            && let Some(ref msg) = persisted_msg
        {
            let kind = if thread_id == "team" {
                "team"
            } else {
                "direct"
            };
            let _ = store.append_message(thread_id, kind, msg, None);
        }

        // If this turn was a split-thread delegation from another chat, update the caller's
        // handoff card and post a concise Completion Summary Card back into the caller thread!
        if let Some(origin) = delegation_origin {
            self.post_delegation_completion_card(
                &origin,
                &final_body,
                &run_tools,
                elapsed_ms.unwrap_or(0),
            );
        }

        // Execute structured `<quel_image_gen>` directives emitted by Creative Director bots.
        if !image_requests.is_empty()
            && let Some(tx) = self.dispatch_tx.clone()
        {
            let project_dir = self.active_project_dir();
            let out_dir = project_dir.join(".quel/media/images");
            let mut seen_requests = std::collections::HashSet::new();
            for req in image_requests.iter().take(2) {
                let prompt = req.prompt.trim().to_string();
                if prompt.is_empty() {
                    continue;
                }
                let aspect_ratio = if !req.aspect_ratio.trim().is_empty() {
                    Some(req.aspect_ratio.trim().to_string())
                } else {
                    let low = prompt.to_ascii_lowercase();
                    ["16:9", "9:16", "4:5", "1:1", "2:1", "3:2"]
                        .iter()
                        .find(|tok| low.contains(**tok))
                        .map(|tok| (*tok).to_string())
                };
                let dedupe_key = format!("{prompt}|{}", aspect_ratio.as_deref().unwrap_or(""));
                if !seen_requests.insert(dedupe_key) {
                    continue;
                }
                let provider = if quel_core::prompt_prefers_vector_template(&prompt) {
                    ImageGenProvider::LocalSvg
                } else {
                    self.studio_image_provider
                };
                let reference_images = self.reference_images_for_prompt(thread_id, &prompt);
                self.record_composer_attachments_as_artifacts(thread_id, &prompt);
                let (image_turn_id, cancel) = self.allocate_turn_token();
                let cancel_for_run = cancel.clone();
                let sent = tx
                    .try_send(BackendDispatch::GenerateImage {
                        turn_id: image_turn_id,
                        cancel,
                        thread_id: thread_id.to_string(),
                        prompt: prompt.clone(),
                        provider,
                        out_dir: out_dir.clone(),
                        project_dir: project_dir.clone(),
                        reference_images,
                        aspect_ratio,
                    })
                    .is_ok();
                if !sent {
                    continue;
                }
                self.last_dispatched_image_meta.insert(
                    thread_id.to_string(),
                    (
                        prompt,
                        if req.image_type.trim().is_empty() {
                            "generated".to_string()
                        } else {
                            req.image_type.trim().to_string()
                        },
                        provider.label().to_string(),
                    ),
                );
                self.thread_runs.insert(
                    image_turn_id,
                    ThreadRunState::new(format!("imagegen · {}", provider.label()), None, false)
                        .with_target(thread_id.to_string(), "@studio", None)
                        .bind_turn(image_turn_id, cancel_for_run),
                );
                self.record_tool_started_for_turn(
                    image_turn_id,
                    thread_id,
                    "generate_image".into(),
                    format!("imagegen · {}", provider.label()),
                );
            }
        }

        if let Some(pos) = self
            .sequential_bot_queue
            .iter()
            .position(|(tid, _, _)| tid == thread_id)
            && let Some((tid, next_bot, orig_task)) = self.sequential_bot_queue.remove(pos)
        {
            let chained_prompt = format!("{orig_task}\n\n[Previous bot output]\n{final_body}");
            self.dispatch_bot_in_shared_thread(&tid, &next_bot, &chained_prompt);
            return;
        }

        self.complete_mission_task_for_thread(thread_id, "review", &final_body);
        self.state.status_toast = Some(format!("Completed turn ({model})"));
        self.sync_needs_you_osc();
        if !self.is_busy() && self.needs_you_count() == 0 {
            self.emit_osc(Osc7501State::Idle);
        }
    }
}

/// Locate the specific placeholder `ChatMessage` belonging to a turn, preferring its exact
/// `placeholder_idx`, then the latest non-user message with matching `bot_handle`, and finally
/// falling back to the last non-user message.
fn find_turn_placeholder_mut<'a>(
    msgs: &'a mut [ChatMessage],
    bot_handle: &str,
    placeholder_idx: Option<usize>,
) -> Option<&'a mut ChatMessage> {
    if let Some(idx) = placeholder_idx
        && let Some(m) = msgs.get(idx)
        && !m.is_user
        && (bot_handle.is_empty() || m.handle == bot_handle)
    {
        return msgs.get_mut(idx);
    }
    if !bot_handle.is_empty()
        && let Some(pos) = msgs
            .iter()
            .rposition(|m| !m.is_user && m.handle == bot_handle)
    {
        return msgs.get_mut(pos);
    }
    msgs.last_mut().filter(|m| !m.is_user)
}
