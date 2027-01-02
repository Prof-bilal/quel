use super::*;

impl App {
    pub(super) fn handle_agent_login_key(&mut self, key: KeyEvent) {
        let Some(mut prompt) = self.agent_login_prompt.take() else {
            return;
        };
        match key.code {
            KeyCode::Esc => {
                if !prompt.done
                    && let Some(tx) = &self.dispatch_tx
                {
                    let _ = tx.try_send(BackendDispatch::CancelAgentLogin {
                        agent: prompt.agent.clone(),
                    });
                }
                self.state.status_toast = Some("Closed agent login".into());
                return;
            }
            KeyCode::Char('o') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                if let Some(url) = &prompt.auth_url
                    && quel_core::open_agent_login_url(url).is_ok()
                {
                    prompt.opened_browser = true;
                    prompt.status_line = format!("Re-opened {url} in browser");
                }
                self.agent_login_prompt = Some(prompt);
                return;
            }
            KeyCode::Enter => {
                if prompt.done {
                    self.agent_login_prompt = None;
                    return;
                }
                let input = prompt.input.trim().to_string();
                if input.is_empty() {
                    if let Some(url) = &prompt.auth_url
                        && quel_core::open_agent_login_url(url).is_ok()
                    {
                        prompt.opened_browser = true;
                        prompt.status_line =
                            "Opened browser again. Finish sign-in there or paste the code below."
                                .into();
                    }
                    self.agent_login_prompt = Some(prompt);
                    return;
                }
                if let Some(tx) = &self.dispatch_tx {
                    let _ = tx.try_send(BackendDispatch::SubmitAgentLogin {
                        agent: prompt.agent.clone(),
                        input,
                    });
                }
                prompt.input.clear();
                prompt.status_line = "Sent code. Waiting for login to finish...".into();
                self.agent_login_prompt = Some(prompt);
                return;
            }
            KeyCode::Backspace => {
                prompt.input.pop();
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                prompt.input.push(c);
            }
            _ => {}
        }
        self.agent_login_prompt = Some(prompt);
    }

    pub(super) fn handle_provider_auth_prompt_key(&mut self, key: KeyEvent) {
        let Some(mut prompt) = self.provider_auth_prompt.take() else {
            return;
        };
        let needs_secondary = provider_auth_spec(prompt.provider).auth_kind
            == ProviderAuthKind::DeepLinkApiKeyAndAccountId;
        match key.code {
            KeyCode::Esc => {
                self.state.status_toast = Some("Closed provider auth prompt".into());
                return;
            }
            KeyCode::Char('o') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                let _ = open_provider_key_page(prompt.provider);
                prompt.status_line = format!(
                    "Re-opened {} in browser",
                    provider_auth_spec(prompt.provider).deep_link_url
                );
                self.provider_auth_prompt = Some(prompt);
                return;
            }
            KeyCode::Tab if needs_secondary => {
                prompt.editing_secondary = !prompt.editing_secondary;
            }
            KeyCode::Enter => {
                if let Some(verifier) = prompt.headless_pkce_verifier.take() {
                    let code = prompt.masked_input.trim().to_string();
                    if let Some(tx) = &self.dispatch_tx {
                        let _ = tx.try_send(BackendDispatch::CompleteHeadlessOpenRouter {
                            code,
                            verifier,
                        });
                        self.state.status_toast =
                            Some("Exchanging OpenRouter PKCE code for sk-or-... key...".into());
                    }
                    return;
                }
                let secret = prompt.masked_input.trim().to_string();
                let secondary = if needs_secondary {
                    Some(prompt.secondary_input.trim().to_string())
                } else {
                    None
                };
                if secret.is_empty() {
                    prompt.status_line = "Key cannot be empty — paste key or press Esc".into();
                    self.provider_auth_prompt = Some(prompt);
                    return;
                }
                if let Some(tx) = self.dispatch_tx.clone() {
                    let cancel = CancellationToken::new();
                    let _ = tx.try_send(BackendDispatch::ValidateAndSaveProviderKey {
                        provider: prompt.provider,
                        secret,
                        secondary,
                        cancel,
                    });
                    self.toast_expires_at = None;
                    self.state.status_toast = Some(format!(
                        "Validating {} with live ping & saving to OS keychain...",
                        provider_auth_spec(prompt.provider).label
                    ));
                } else {
                    self.connected_cloud_providers.insert(prompt.provider);
                    self.toast_expires_at = None;
                    self.state.status_toast = Some(format!(
                        "Saved {} (demo mode)",
                        provider_auth_spec(prompt.provider).label
                    ));
                }
                return;
            }
            KeyCode::Backspace => {
                if prompt.editing_secondary {
                    prompt.secondary_input.pop();
                } else {
                    prompt.masked_input.pop();
                }
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                if prompt.editing_secondary {
                    prompt.secondary_input.push(c);
                } else {
                    prompt.masked_input.push(c);
                }
            }
            _ => {}
        }
        self.provider_auth_prompt = Some(prompt);
    }

    pub fn scroll_chat_up(&mut self, lines: u16) {
        if !matches!(
            self.state.screen,
            Screen::TeamChat | Screen::DirectChat { .. }
        ) {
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
        if !matches!(
            self.state.screen,
            Screen::TeamChat | Screen::DirectChat { .. }
        ) {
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
        if self.focus == FocusPane::Main
            && let Screen::Playground { session_id } = &self.state.screen
        {
            let _ = self.pty_manager.write_bytes(session_id, pasted.as_bytes());
            return;
        }
        if let Some(prompt) = &mut self.agent_login_prompt {
            let clean: String = pasted.chars().filter(|c| !c.is_control()).collect();
            prompt.input.push_str(&clean);
            return;
        }
        if let Some(prompt) = &mut self.provider_auth_prompt {
            let clean: String = pasted.chars().filter(|c| !c.is_control()).collect();
            if prompt.editing_secondary {
                prompt.secondary_input.push_str(&clean);
            } else {
                prompt.masked_input.push_str(&clean);
            }
            return;
        }
        if let Some(m) = &mut self.mcp_connect_modal {
            let clean: String = pasted.chars().filter(|c| !c.is_control()).collect();
            let target = if m.field_focus == 0 {
                &mut m.command_or_url
            } else {
                &mut m.secret_input
            };
            target.push_str(&clean);
            return;
        }
        if self.is_connect_mcp_search_active() {
            let clean: String = pasted.chars().filter(|c| !c.is_control()).collect();
            self.connect.mcp_search.push_str(&clean);
            self.connect.mcp_cursor = 0;
            return;
        }
        if let Some(w) = &mut self.wizard {
            let normalized = pasted.replace("\r\n", "\n").replace('\r', "\n");
            if w.step == 0 {
                // Step 1 (Name): single-line Name / @Handle / Worktree
                let clean: String = normalized
                    .replace('\n', " ")
                    .chars()
                    .filter(|c| !c.is_control())
                    .collect();
                match w.field_focus {
                    0 => w.name.push_str(&clean),
                    1 => w.handle.push_str(&clean),
                    _ => w.worktree.push_str(&clean),
                }
            }
            return;
        }
        if let Some(sw) = &mut self.skill_wizard {
            let clean: String = pasted.chars().filter(|c| !c.is_control()).collect();
            match sw.field_focus {
                0 => sw.name.push_str(&clean),
                1 => sw.description.push_str(&clean),
                _ => sw.triggers.push_str(&clean),
            }
            return;
        }
        if let Some(sch) = &mut self.schedule_wizard {
            let clean: String = pasted.chars().filter(|c| !c.is_control()).collect();
            match sch.field_focus {
                0 => sch.bot_handle.push_str(&clean),
                1 => sch.when_text.push_str(&clean),
                _ => sch.prompt.push_str(&clean),
            }
            return;
        }
        if self.help_open || self.folder_picker.is_some() {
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
                col >= r.x
                    && col < r.x.saturating_add(r.width)
                    && row >= r.y
                    && row < r.y.saturating_add(r.height)
            })
        };

        // 1. Folder Picker clicks (highest modal precedence)
        if self.folder_picker.is_some() {
            if hit(self.btn_folder_choose.get()) {
                self.confirm_folder_picker_selection();
                return true;
            }
            if let Some(list_r) = self.folder_list_rect.get()
                && hit(Some(list_r))
            {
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
            return false;
        }

        // 2. /create-bot Step 1 clickable `[ + Browse ]` button
        if let Some(w) = &mut self.wizard
            && w.step == 0
            && hit(self.btn_wizard_browse.get())
        {
            w.field_focus = 2;
            let start = std::path::PathBuf::from(&w.worktree);
            self.folder_picker = Some(FolderPickerState::open(
                FolderPickerTarget::CreateBotWorktree,
                start,
            ));
            return true;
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

        // 3b. BOTS `[+]` opens the create-bot wizard
        if self.sidebar_open && hit(self.btn_sidebar_add_bot.get()) {
            self.open_wizard(None);
            return true;
        }

        // 3c. Selected bot `[e]` edit / `[x]` delete
        let card_handle_for = |target: Option<ratatui::layout::Rect>| -> Option<String> {
            let t = target?;
            self.bot_card_rects.borrow().iter().find_map(|(r, handle)| {
                if t.y >= r.y
                    && t.y < r.y.saturating_add(r.height)
                    && t.x >= r.x
                    && t.x < r.x.saturating_add(r.width)
                {
                    Some(handle.clone())
                } else {
                    None
                }
            })
        };
        if self.sidebar_open && hit(self.btn_bot_edit.get()) {
            if let Some(handle) =
                card_handle_for(self.btn_bot_edit.get()).or_else(|| self.resolved_active_bot())
            {
                self.open_edit_wizard(&handle);
            }
            return true;
        }
        if self.sidebar_open && hit(self.btn_bot_delete.get()) {
            if let Some(handle) =
                card_handle_for(self.btn_bot_delete.get()).or_else(|| self.resolved_active_bot())
            {
                self.prompt_delete_bot(&handle);
            }
            return true;
        }

        // 3d. Bot card click switches active_bot and the THREADS column
        if self.sidebar_open {
            let clicked_bot = self.bot_card_rects.borrow().iter().find_map(|(r, handle)| {
                if col >= r.x
                    && col < r.x.saturating_add(r.width)
                    && row >= r.y
                    && row < r.y.saturating_add(r.height)
                {
                    Some(handle.clone())
                } else {
                    None
                }
            });
            if let Some(handle) = clicked_bot {
                self.mouse_selection = None;
                self.focus = FocusPane::Sidebar;
                if let Some(idx) = self
                    .sidebar_nodes()
                    .iter()
                    .position(|n| matches!(n, SidebarNode::Bot { handle: h, .. } if h == &handle))
                {
                    self.sidebar_cursor = idx;
                }
                self.select_bot_card(&handle);
                return true;
            }
        }

        // 3e. PTY panel row focuses that live session in the split pane
        if self.sidebar_open {
            let clicked_pty = self.pty_row_rects.borrow().iter().find_map(|(r, id)| {
                if col >= r.x
                    && col < r.x.saturating_add(r.width)
                    && row >= r.y
                    && row < r.y.saturating_add(r.height)
                {
                    Some(id.clone())
                } else {
                    None
                }
            });
            if let Some(session_id) = clicked_pty {
                self.mouse_selection = None;
                self.focus_split_pty_session(&session_id);
                return true;
            }
        }

        // 3f. THREADS `[+]` and thread rows
        if hit(self.btn_threads_add.get()) {
            self.create_workspace_thread(None);
            return true;
        }
        let clicked_thread = self.thread_row_rects.borrow().iter().find_map(|(r, idx)| {
            if col >= r.x
                && col < r.x.saturating_add(r.width)
                && row >= r.y
                && row < r.y.saturating_add(r.height)
            {
                Some(*idx)
            } else {
                None
            }
        });
        if let Some(idx) = clicked_thread {
            self.switch_workspace_thread_by_index(idx);
            return true;
        }

        // 4. Click-to-focus Composer, Sidebar, or Main stage (and removable attachment chips)
        if hit(self.composer_rect.get()) {
            self.mouse_selection = None;
            self.focus = FocusPane::Composer;
            let clicked_chip = self
                .attachment_chip_rects
                .borrow()
                .iter()
                .position(|r| hit(Some(*r)));
            if let Some(idx) = clicked_chip
                && let Some(removed) = self.remove_composer_attachment(idx)
            {
                self.state.status_toast = Some(format!("Removed attachment {}", removed.label));
            }
            return true;
        }
        if self.sidebar_open && hit(self.sidebar_rect.get()) {
            self.mouse_selection = None;
            self.focus = FocusPane::Sidebar;
            return true;
        }
        if let Some(main_r) = self.main_rect.get()
            && hit(Some(main_r))
        {
            self.focus = FocusPane::Main;
            // Click on a `▸ / ▾` tool-call header row toggles expand/collapse.
            let clicked_header = self
                .tool_header_rects
                .borrow()
                .iter()
                .find(|(r, _, _)| hit(Some(*r)))
                .map(|(_, tid, idx)| (tid.clone(), *idx));
            if let Some((tid, idx)) = clicked_header {
                if let Some(msgs) = self.thread_messages_cache.get_mut(&tid)
                    && let Some(msg) = msgs.get_mut(idx)
                {
                    msg.thinking_expanded = !msg.thinking_expanded;
                }
                let list = if tid == "team" {
                    &mut self.state.team_messages
                } else {
                    &mut self.state.direct_messages
                };
                if let Some(msg) = list.get_mut(idx) {
                    msg.thinking_expanded = !msg.thinking_expanded;
                }
                return true;
            }
            // Begin drag selection scoped strictly inside the active main pane
            let cur_scroll = self.last_chat_scroll_y.get();
            self.mouse_selection = Some(MouseTextSelection {
                start_col: col,
                start_row: row,
                end_col: col,
                end_row: row,
                start_scroll: cur_scroll,
                end_scroll: cur_scroll,
                edge_scroll_dir: 0,
                dragging: true,
            });
            return true;
        }

        false
    }

    fn current_effective_scroll_y(&self) -> u16 {
        let max_s = self.last_max_scroll.get();
        if self.auto_follow {
            max_s
        } else {
            self.main_scroll.min(max_s)
        }
    }

    /// True while a mouse drag is actively pinned to the top or bottom edge of the chat pane.
    pub fn drag_edge_scroll_active(&self) -> bool {
        self.mouse_selection
            .is_some_and(|s| s.dragging && s.edge_scroll_dir != 0)
    }

    /// Periodic auto-scroll step while holding the mouse button at the top/bottom edge.
    pub fn tick_drag_auto_scroll(&mut self) -> bool {
        let Some(dir) = self
            .mouse_selection
            .filter(|s| s.dragging && s.edge_scroll_dir != 0)
            .map(|s| s.edge_scroll_dir)
        else {
            return false;
        };
        let before = self.current_effective_scroll_y();
        if dir < 0 {
            self.scroll_chat_up(1);
        } else {
            self.scroll_chat_down(1);
        }
        let after = self.current_effective_scroll_y();
        if let Some(sel) = &mut self.mouse_selection {
            sel.end_scroll = after;
        }
        after != before
    }

    /// Update mouse drag selection strictly clamped to the active main pane,
    /// auto-scrolling chat history when dragging at or beyond the top/bottom edges.
    pub fn handle_mouse_drag(&mut self, col: u16, row: u16) -> bool {
        let Some(main_r) = self.main_rect.get() else {
            return false;
        };
        if !self.mouse_selection.is_some_and(|s| s.dragging) {
            return false;
        }
        let max_col = main_r.x.saturating_add(main_r.width.saturating_sub(1));
        let max_row = main_r.y.saturating_add(main_r.height.saturating_sub(1));
        let edge_dir: i8 = if row <= main_r.y {
            let lines = if row < main_r.y { 2 } else { 1 };
            self.scroll_chat_up(lines);
            -1
        } else if row >= max_row {
            let lines = if row > max_row { 2 } else { 1 };
            self.scroll_chat_down(lines);
            1
        } else {
            0
        };
        let cur_scroll = self.current_effective_scroll_y();
        let Some(sel) = &mut self.mouse_selection else {
            return false;
        };
        sel.end_col = col.clamp(main_r.x, max_col);
        sel.end_row = row.clamp(main_r.y, max_row);
        sel.end_scroll = cur_scroll;
        sel.edge_scroll_dir = edge_dir;
        true
    }

    /// Finalize mouse drag selection on mouse-up: copy clean selected text (no sidebar borders)
    /// and show a 2-second `"Copied to clipboard"` toast.
    pub fn handle_mouse_up(&mut self, col: u16, row: u16) -> bool {
        let Some(main_r) = self.main_rect.get() else {
            self.mouse_selection = None;
            return false;
        };
        let Some(mut sel) = self.mouse_selection.take() else {
            return false;
        };
        if !sel.dragging {
            return false;
        }
        let max_col = main_r.x.saturating_add(main_r.width.saturating_sub(1));
        let max_row = main_r.y.saturating_add(main_r.height.saturating_sub(1));
        sel.end_col = col.clamp(main_r.x, max_col);
        sel.end_row = row.clamp(main_r.y, max_row);
        sel.end_scroll = self.current_effective_scroll_y();
        sel.edge_scroll_dir = 0;
        sel.dragging = false;

        if !sel.is_non_empty() {
            self.chat_wrapped_plain_lines.borrow_mut().clear();
            return false;
        }

        let extracted = self.extract_selected_main_text(sel, main_r);
        self.chat_wrapped_plain_lines.borrow_mut().clear();
        if !extracted.trim().is_empty() {
            self.queue_clipboard_copy(extracted);
            return true;
        }
        true
    }

    pub fn extract_selected_main_text(
        &self,
        sel: MouseTextSelection,
        main_r: ratatui::layout::Rect,
    ) -> String {
        // When the drag scrolled across chat pages, extract from full wrapped document lines
        // so scrolled-off lines are preserved cleanly.
        let doc_lines = self.chat_wrapped_plain_lines.borrow();
        if sel.start_scroll != sel.end_scroll && !doc_lines.is_empty() {
            let ((doc_r0, c0), (doc_r1, c1)) = sel.normalized_doc(main_r.y);
            let r0 = doc_r0.min(doc_lines.len().saturating_sub(1));
            let r1 = doc_r1.min(doc_lines.len().saturating_sub(1));
            let rel_c0 = c0.saturating_sub(main_r.x) as usize;
            let rel_c1 = c1.saturating_sub(main_r.x) as usize;
            let mut out = Vec::new();
            for (idx, line) in doc_lines.iter().enumerate().take(r1 + 1).skip(r0) {
                let chars: Vec<char> = line.chars().collect();
                let start = if idx == r0 {
                    rel_c0.min(chars.len())
                } else {
                    0
                };
                let end = if idx == r1 {
                    (rel_c1 + 1).min(chars.len())
                } else {
                    chars.len()
                };
                if start < end {
                    let slice: String = chars[start..end].iter().collect();
                    out.push(slice.trim_end().to_string());
                } else {
                    out.push(String::new());
                }
            }
            return clipboard::strip_box_borders(&out.join("\n"))
                .trim()
                .to_string();
        }
        drop(doc_lines);

        let lines = self.main_pane_rendered_lines.borrow();
        if lines.is_empty() {
            return String::new();
        }
        let ((r0, c0), (r1, c1)) = sel.normalized();
        let rel_r0 = r0.saturating_sub(main_r.y) as usize;
        let rel_r1 = (r1.saturating_sub(main_r.y) as usize).min(lines.len().saturating_sub(1));
        let rel_c0 = c0.saturating_sub(main_r.x) as usize;
        let rel_c1 = c1.saturating_sub(main_r.x) as usize;

        let mut out = Vec::new();
        for (row_idx, line) in lines.iter().enumerate().take(rel_r1 + 1).skip(rel_r0) {
            let chars: Vec<char> = line.chars().collect();
            let start = if row_idx == rel_r0 {
                rel_c0.min(chars.len())
            } else {
                0
            };
            let end = if row_idx == rel_r1 {
                (rel_c1 + 1).min(chars.len())
            } else {
                chars.len()
            };
            if start < end {
                let slice: String = chars[start..end].iter().collect();
                out.push(slice.trim_end().to_string());
            } else {
                out.push(String::new());
            }
        }
        clipboard::strip_box_borders(&out.join("\n"))
            .trim()
            .to_string()
    }

    pub fn queue_clipboard_copy(&mut self, text: String) {
        let clean = clipboard::strip_box_borders(&text);
        if clean.trim().is_empty() {
            return;
        }
        self.pending_clipboard_copy = Some(clean);
        self.set_timed_toast("Copied to clipboard", std::time::Duration::from_secs(2));
    }

    /// Copy the focused/latest chat message, diff, or log item cleanly (no box borders).
    pub fn copy_focused_item(&mut self) -> bool {
        let text_opt: Option<String> = match &self.state.screen {
            Screen::DirectChat { .. } => self
                .state
                .direct_messages
                .iter()
                .rev()
                .find(|m| !m.is_user && !m.body.trim().is_empty())
                .or_else(|| self.state.direct_messages.last())
                .map(|m| m.body.clone()),
            Screen::TeamChat => self
                .state
                .team_messages
                .iter()
                .rev()
                .find(|m| !m.is_user && !m.body.trim().is_empty())
                .or_else(|| self.state.team_messages.last())
                .map(|m| m.body.clone()),
            Screen::Approve => self
                .state
                .approvals
                .get(self.state.selected_approval)
                .map(|a| {
                    if a.diff_lines.is_empty() {
                        format!("{}: {}", a.title, a.command_or_path)
                    } else {
                        a.diff_lines.join("\n")
                    }
                }),
            Screen::Pty { .. } => self
                .state
                .pty_sessions
                .get(self.active_pty_idx)
                .map(|s| s.lines.join("\n")),
            Screen::Lessons => self
                .lessons
                .get(self.list_cursor)
                .map(|l| l.render_qlesson_file()),
            _ => self
                .state
                .team_messages
                .iter()
                .rev()
                .find(|m| !m.body.trim().is_empty())
                .map(|m| m.body.clone()),
        };

        if let Some(text) = text_opt
            && !text.trim().is_empty()
        {
            self.queue_clipboard_copy(text);
            return true;
        }
        false
    }

    /// Copy the latest fenced code block from the active chat thread (falls back to full reply).
    pub fn copy_latest_code_block(&mut self) -> bool {
        let msgs = match &self.state.screen {
            Screen::DirectChat { .. } => &self.state.direct_messages,
            _ => &self.state.team_messages,
        };
        if let Some(last) = msgs
            .iter()
            .rev()
            .find(|m| !m.is_user && !m.body.trim().is_empty())
        {
            let code = extract_last_code_block(&last.body).unwrap_or_else(|| last.body.clone());
            self.queue_clipboard_copy(code);
            return true;
        }
        false
    }

    /// Copy the entire active thread as clean Markdown (`Y`).
    pub fn copy_full_thread_markdown(&mut self) -> bool {
        let msgs = match &self.state.screen {
            Screen::DirectChat { .. } => &self.state.direct_messages,
            _ => &self.state.team_messages,
        };
        let md = clipboard::format_thread_as_markdown(msgs);
        if !md.trim().is_empty() {
            self.queue_clipboard_copy(md);
            return true;
        }
        false
    }

    pub(super) fn confirm_folder_picker_selection(&mut self) {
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
                if let Some(pos) = self.state.projects.iter().position(|p| p.path == chosen) {
                    self.active_project_idx = pos;
                } else {
                    self.state.projects.push(Project {
                        name: name.clone(),
                        path: chosen.clone(),
                        branch: "main".into(),
                        active_bots: 0,
                    });
                    self.active_project_idx = self.state.projects.len().saturating_sub(1);
                }
                self.reload_workspace_threads_for_active_project();
                self.state.status_toast = Some(format!("Active project -> {name} ({chosen})"));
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

        let modal_open = self.help_open
            || self.pending_destructive_command.is_some()
            || self.pending_quick_spawn.is_some()
            || self.thread_switcher_open
            || self.mission_picker_open
            || self.folder_picker.is_some()
            || self.mcp_connect_modal.is_some()
            || self.provider_auth_prompt.is_some()
            || self.agent_login_prompt.is_some()
            || self.skill_wizard.is_some()
            || self.schedule_wizard.is_some()
            || self.wizard.is_some();

        // When Playground PTY has Main focus (and no modal is open), forward Ctrl+C, Ctrl+I, and Alt+V
        // directly to the active PTY session instead of letting global TUI bindings intercept them.
        if !modal_open
            && self.focus == FocusPane::Main
            && let Screen::Playground { session_id } = &self.state.screen
        {
            let is_pty_passthrough = (key.modifiers.contains(KeyModifiers::CONTROL)
                && matches!(
                    key.code,
                    KeyCode::Char('c') | KeyCode::Char('i') | KeyCode::Char('I')
                ))
                || (key.modifiers.contains(KeyModifiers::ALT)
                    && matches!(key.code, KeyCode::Char('v') | KeyCode::Char('V')));
            if is_pty_passthrough {
                let sid = session_id.clone();
                let _ = self.pty_manager.write_key(&sid, key);
                return;
            }
        }

        // Global quit
        // Ctrl+C: first press hard-cancels running agents (zero zombies); when idle it quits.
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            if self.is_busy() && self.cancel_active_turns() {
                self.set_timed_toast(
                    "⏹ Cancelled running agents — Ctrl+C again to quit",
                    std::time::Duration::from_secs(3),
                );
            } else {
                self.should_quit = true;
            }
            return;
        }

        // Global Ctrl+K toggles the Command Palette above every screen.
        if key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('k') | KeyCode::Char('K'))
        {
            self.command_palette_open = !self.command_palette_open;
            self.command_palette_query.clear();
            self.command_palette_selected = 0;
            return;
        }
        if self.command_palette_open {
            self.handle_command_palette_key(key);
            return;
        }

        // Global Ctrl+V / Alt+V paste (works in all modals, masked key prompts, and composer even if terminal doesn't emit Event::Paste)
        let is_paste_key = (key.modifiers.contains(KeyModifiers::CONTROL)
            || key.modifiers.contains(KeyModifiers::ALT))
            && matches!(key.code, KeyCode::Char('v') | KeyCode::Char('V'));
        if is_paste_key {
            let try_image = !modal_open && self.focus == FocusPane::Composer;
            let attach_dir = self.active_project_dir().join(".quel/attachments");
            if let Some(tx) = &self.dispatch_tx {
                let _ = tx.try_send(BackendDispatch::ReadClipboard {
                    attach_dir,
                    try_image,
                });
                return;
            }
            if try_image && let Some(path) = clipboard::save_clipboard_image_to(&attach_dir) {
                let label = self.attach_composer_image(path);
                self.state.status_toast = Some(format!("Attached image {label}"));
                return;
            }
            if let Some(text) = clipboard::read_clipboard_text() {
                self.handle_paste(&text);
            }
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

        // Destructive slash command [y/N] confirmation modal
        if self.pending_destructive_command.is_some() {
            self.handle_destructive_confirm_key(key);
            return;
        }

        // Unknown-@handle Quick-Spawn confirmation (Create & run @handle? [Enter / Esc])
        if self.pending_quick_spawn.is_some() {
            self.handle_quick_spawn_key(key);
            return;
        }

        // Quick Thread Switcher overlay (/thread list)
        if self.thread_switcher_open {
            self.handle_thread_switcher_key(key);
            return;
        }

        if self.mission_picker_open {
            self.handle_mission_picker_key(key);
            return;
        }

        if self.btw_card.is_some() && key.code == KeyCode::Esc {
            self.close_btw_card();
            return;
        }
        if let Some(dock) = self.subagent_dock.as_mut()
            && dock.peek_open
            && matches!(key.code, KeyCode::Esc | KeyCode::Char('v'))
        {
            dock.peek_open = false;
            return;
        }

        if self.mission_brief_open {
            match key.code {
                KeyCode::Esc => {
                    self.mission_brief_open = false;
                    return;
                }
                KeyCode::Enter if self.composer_text().trim().is_empty() => {
                    self.confirm_mission_brief_split();
                    return;
                }
                _ => {}
            }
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
        if self.provider_auth_prompt.is_some() {
            self.handle_provider_auth_prompt_key(key);
            return;
        }
        if self.agent_login_prompt.is_some() {
            self.handle_agent_login_key(key);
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

        // Inline MCP Marketplace search mode in /connect Tab 3:
        // Must intercept Esc, q, 1/2/3, /, ?, Tab BEFORE global hotkeys so search never gets stuck or quits the app!
        if self.is_connect_mcp_search_active() {
            self.handle_connect_mcp_search_key(key);
            return;
        }

        // Right Side Panel (Diff / MCP Inspector) captures navigation when open & not typing in composer.
        if self.side_panel.is_some()
            && self.focus != FocusPane::Composer
            && self.handle_side_panel_key(key)
        {
            return;
        }

        // Utility screens are floating modals over the chat canvas.
        // Esc closes the modal instantly and returns focus to the composer.
        if self.active_modal.is_some() {
            if matches!(self.active_modal, Some(Screen::Board)) {
                self.handle_board_key(key);
                return;
            }
            if key.code == KeyCode::Esc {
                self.close_modal();
                return;
            }
            self.handle_main_key(key);
            return;
        }

        // Embedded Playground PTY focus routing:
        // - Ctrl+G or F2 detaches focus between embedded PTY and Quel sidebar/chat without killing it
        // - Ctrl+Shift+W cleanly closes the active playground session
        // - Alt+1..9 switches playground tabs; Alt+N spawns a new shell playground
        // - All other keys forward directly to the embedded PTY when Main is focused
        if let Screen::Playground { session_id } = self.state.screen.clone()
            && self.focus == FocusPane::Main
        {
            let is_detach = (key.modifiers.contains(KeyModifiers::CONTROL)
                && matches!(key.code, KeyCode::Char('g') | KeyCode::Char('G')))
                || key.code == KeyCode::F(2);
            if is_detach {
                self.focus = if self.sidebar_open {
                    FocusPane::Sidebar
                } else {
                    FocusPane::Composer
                };
                self.sync_pty_focus();
                self.state.status_toast = Some(
                    "Detached from playground (still running in background · Ctrl+G / F2 to re-enter)"
                        .into(),
                );
                return;
            }
            if key.modifiers.contains(KeyModifiers::CONTROL)
                && key.modifiers.contains(KeyModifiers::SHIFT)
                && matches!(key.code, KeyCode::Char('w') | KeyCode::Char('W'))
            {
                self.close_playground(&session_id);
                return;
            }
            if key.modifiers.contains(KeyModifiers::ALT) {
                match key.code {
                    KeyCode::Char(c @ '1'..='9') => {
                        let idx = (c as u8 - b'1') as usize;
                        if let Some(target) =
                            self.pty_manager.session_by_index(idx).map(str::to_string)
                        {
                            self.focus_playground(&target);
                        }
                        return;
                    }
                    KeyCode::Char('n') | KeyCode::Char('N') => {
                        let sh = crate::pty_manager::PtyManager::default_shell();
                        self.spawn_playground("shell", &sh, vec![]);
                        return;
                    }
                    _ => {}
                }
            }
            let _ = self.pty_manager.write_key(&session_id, key);
            return;
        }

        // Global Ctrl+G: jump back into active (or latest) playground from Sidebar/Composer/other screens
        if key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('g') | KeyCode::Char('G'))
        {
            if let Some(sid) = self.active_playground_id().map(str::to_string) {
                self.focus = FocusPane::Main;
                self.sync_pty_focus();
                self.state.status_toast = Some(format!(
                    "Focused playground `{sid}` (Ctrl+G / F2 to detach)"
                ));
            } else if let Some(first) = self.pty_manager.session_by_index(0).map(str::to_string) {
                self.focus_playground(&first);
            } else {
                let sh = crate::pty_manager::PtyManager::default_shell();
                self.spawn_playground("shell", &sh, vec![]);
            }
            return;
        }

        // F2 re-enters Playground when on Screen::Playground and detached
        if key.code == KeyCode::F(2) && matches!(self.state.screen, Screen::Playground { .. }) {
            self.focus = FocusPane::Main;
            self.sync_pty_focus();
            self.state.status_toast = Some("Focused playground (Ctrl+G / F2 to detach)".into());
            return;
        }

        if self.approval_reject_reason.is_some() {
            self.handle_approval_reject_reason_key(key);
            return;
        }

        // Inline per-action approval card: keyboard-first selector from Main OR Composer.
        // Only genuinely blocking pre-execution gates bind Approve/Reject keys.
        let card_on_focused_thread = self.pending_action_approval.as_ref().is_some_and(|card| {
            card.state.is_blocking_gate()
                && self.focused_thread_id().as_deref() == Some(card.thread_id.as_str())
        });
        if card_on_focused_thread && !self.slash_popup_open {
            let composer_empty = self.composer_text().trim().is_empty();
            let plain_char = !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
            match key.code {
                KeyCode::Up => {
                    if let Some(card) = &mut self.pending_action_approval {
                        card.selected = card.selected.saturating_sub(1);
                    }
                    return;
                }
                KeyCode::Down => {
                    if let Some(card) = &mut self.pending_action_approval {
                        card.selected = (card.selected + 1) % 3;
                    }
                    return;
                }
                KeyCode::Enter if composer_empty => {
                    let choice = self
                        .pending_action_approval
                        .as_ref()
                        .map(|c| (c.selected.min(2) + 1) as u8)
                        .unwrap_or(1);
                    self.resolve_inline_action_approval(choice);
                    return;
                }
                KeyCode::Char(c @ '1'..='3') if composer_empty && plain_char => {
                    self.resolve_inline_action_approval((c as u8) - b'0');
                    return;
                }
                KeyCode::Char('y') if composer_empty && plain_char => {
                    self.resolve_inline_action_approval(1);
                    return;
                }
                KeyCode::Char('a') if composer_empty && plain_char => {
                    self.resolve_inline_action_approval(2);
                    return;
                }
                KeyCode::Char('n') if composer_empty && plain_char => {
                    self.begin_reject_with_reason();
                    return;
                }
                KeyCode::Char('d') if composer_empty && plain_char => {
                    self.toggle_approval_diff();
                    return;
                }
                KeyCode::Esc => {
                    self.resolve_inline_action_approval(3);
                    return;
                }
                _ => {}
            }
        }

        // Deterministic Esc Priority:
        // 1. Modals (already handled above)
        // 2. Inline composer popup (slash / @ / $)
        // 3. Running / streaming / tool-executing AI agent -> immediate hard-cancel
        // 4. Clear mouse selection / return focus cleanly
        if key.code == KeyCode::Esc {
            if self.slash_popup_open {
                self.slash_popup_open = false;
                self.slash_selected = 0;
                self.slash_explicitly_selected = false;
                return;
            }
            if let Some(tid) = self.focused_thread_id()
                && self.has_running_turn_in_thread(&tid)
            {
                self.cancel_thread_turn(&tid);
                return;
            }
            // Orphaned tokens / non-thread work only (never kills OTHER bots' background threads)
            if self.thread_runs.is_empty()
                && (self.is_busy() || !self.active_turn_tokens.is_empty())
            {
                self.cancel_active_turns();
                return;
            }
            if self.mouse_selection.take().is_some() {
                return;
            }
            if self.focus == FocusPane::Composer {
                self.focus = FocusPane::Main;
            }
            return;
        }

        // Global Alt+P: cycle agent permission level
        if key.modifiers.contains(KeyModifiers::ALT) && key.code == KeyCode::Char('p') {
            let next = self.permission_mode.next();
            self.set_permission_mode(next);
            self.state.status_toast = Some(format!(
                "Permission mode -> {} (Shift+Tab / Alt+P to cycle)",
                self.permission_mode.badge_label()
            ));
            return;
        }

        // Global Ctrl+Y: 1-keystroke clean copy of focused message / diff / log from ANY pane
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('y') {
            self.copy_focused_item();
            return;
        }

        if key.code == KeyCode::F(2)
            || (key.modifiers.contains(KeyModifiers::ALT) && key.code == KeyCode::Char('m'))
        {
            self.mouse_capture_enabled = !self.mouse_capture_enabled;
            self.pending_mouse_capture_toggle = Some(self.mouse_capture_enabled);
            self.mouse_selection = None;
            self.state.status_toast = Some(if self.mouse_capture_enabled {
                "Mouse Capture ON (drag main pane to copy · Alt+M / F2 for raw terminal select)"
                    .into()
            } else {
                "Raw Terminal Select Mode ON — drag & Ctrl+Shift+C (Alt+M / F2 to restore clicks)"
                    .into()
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
        let ctrl_shift = key.modifiers.contains(KeyModifiers::CONTROL)
            && key.modifiers.contains(KeyModifiers::SHIFT);
        if (ctrl_shift && matches!(key.code, KeyCode::Char('t') | KeyCode::Char('T')))
            || (key.modifiers.contains(KeyModifiers::CONTROL)
                && !key.modifiers.contains(KeyModifiers::SHIFT)
                && matches!(key.code, KeyCode::Char('r') | KeyCode::Char('R')))
        {
            self.toggle_threads_sidebar();
            return;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::SHIFT)
            && matches!(key.code, KeyCode::Char('s') | KeyCode::Char('S'))
        {
            self.toggle_subagent_dock();
            return;
        }
        // Pending reflector.rs [Heal] confirmation ([y/n]).
        if self.pending_heal_patch.is_some() && key.modifiers.is_empty() {
            match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => {
                    self.resolve_pending_heal_confirmation(true);
                    return;
                }
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                    self.resolve_pending_heal_confirmation(false);
                    return;
                }
                _ => {}
            }
        }
        // Inline 1/2/3/4 Quick-Pick card (when active and not typing a custom answer).
        if let Some(qp) = self.quick_pick.as_mut()
            && !qp.typing_other
            && key.modifiers.is_empty()
        {
            match key.code {
                KeyCode::Char('1') | KeyCode::Char('2') | KeyCode::Char('3') => {
                    let idx = match key.code {
                        KeyCode::Char('1') => 0,
                        KeyCode::Char('2') => 1,
                        _ => 2,
                    };
                    if let Some(opt) = qp.options.get(idx) {
                        let label = opt.label.clone();
                        let sel = crate::ui::subagents::QuickPickSelection::Option {
                            index: idx,
                            label: label.clone(),
                        };
                        self.last_quick_pick_event = Some(sel.clone());
                        self.quick_pick = None;
                        self.state.status_toast = Some(format!("Selected: {label}"));
                        self.advance_mission_interview(&sel);
                        return;
                    }
                }
                KeyCode::Enter => {
                    if let Some((idx, opt)) = qp.recommended_option() {
                        let label = opt.label.clone();
                        let sel = crate::ui::subagents::QuickPickSelection::Option {
                            index: idx,
                            label: label.clone(),
                        };
                        self.last_quick_pick_event = Some(sel.clone());
                        self.quick_pick = None;
                        self.state.status_toast = Some(format!("Selected: {label}"));
                        self.advance_mission_interview(&sel);
                        return;
                    }
                }
                KeyCode::Char('4') if qp.allow_other => {
                    qp.typing_other = true;
                    self.focus = FocusPane::Composer;
                    self.state.status_toast = Some("Type your custom answer below".into());
                    return;
                }
                KeyCode::Char('s') => {
                    let sel = crate::ui::subagents::QuickPickSelection::UseRecommendedForRest;
                    self.last_quick_pick_event = Some(sel.clone());
                    self.quick_pick = None;
                    self.state.status_toast =
                        Some("Using recommended options for remaining steps".into());
                    self.advance_mission_interview(&sel);
                    return;
                }
                _ => {}
            }
        }
        // Focused SUB-AGENTS dock navigation & PreFlightRoster controls.
        if self.subagent_dock_focused
            && key.modifiers.is_empty()
            && self.subagent_dock.as_ref().is_some_and(|d| {
                d.mode == crate::ui::subagents::SubAgentDockMode::Expanded && !d.rows.is_empty()
            })
        {
            let bot_handles: Vec<String> =
                self.state.bots.iter().map(|b| b.handle.clone()).collect();
            let phase = self.subagent_dock.as_ref().map(|d| d.phase);
            match key.code {
                KeyCode::Up => {
                    if let Some(dock) = self.subagent_dock.as_mut() {
                        dock.move_selection(-1);
                    }
                    return;
                }
                KeyCode::Down => {
                    if let Some(dock) = self.subagent_dock.as_mut() {
                        dock.move_selection(1);
                    }
                    return;
                }
                KeyCode::Enter
                    if phase == Some(crate::ui::subagents::SubAgentDockPhase::PreFlightRoster) =>
                {
                    self.launch_subagent_dock();
                    return;
                }
                KeyCode::Char('v') => {
                    if let Some(dock) = self.subagent_dock.as_mut() {
                        dock.toggle_peek();
                    }
                    return;
                }
                KeyCode::Char('s')
                    if phase == Some(crate::ui::subagents::SubAgentDockPhase::PreFlightRoster) =>
                {
                    if let Some(dock) = self.subagent_dock.as_mut()
                        && let Some(next_bot) = dock.cycle_selected_bot(&bot_handles)
                    {
                        self.state.status_toast = Some(format!("Assigned sub-agent to {next_bot}"));
                    }
                    return;
                }
                KeyCode::Char('w')
                    if phase == Some(crate::ui::subagents::SubAgentDockPhase::PreFlightRoster) =>
                {
                    if let Some(dock) = self.subagent_dock.as_mut() {
                        match dock.toggle_selected_isolation() {
                            Ok(iso) => {
                                self.state.status_toast =
                                    Some(format!("Sub-agent isolation: {}", iso.tag()));
                            }
                            Err(msg) => {
                                self.state.status_toast = Some(msg.into());
                            }
                        }
                    }
                    return;
                }
                KeyCode::Char('d')
                    if phase == Some(crate::ui::subagents::SubAgentDockPhase::PreFlightRoster) =>
                {
                    if let Some(dock) = self.subagent_dock.as_mut()
                        && let Some(removed) = dock.drop_selected()
                    {
                        if dock.mode == crate::ui::subagents::SubAgentDockMode::Hidden {
                            self.subagent_dock_focused = false;
                        }
                        self.state.status_toast = Some(format!("Dropped step: {}", removed.title));
                    }
                    return;
                }
                KeyCode::Char('f')
                    if phase == Some(crate::ui::subagents::SubAgentDockPhase::Receipts) =>
                {
                    if let Some(dock) = self.subagent_dock.as_ref()
                        && let Some(row) = dock.rows.get(dock.selected_idx)
                    {
                        let repro: String = row
                            .receipt_lines
                            .iter()
                            .take(4)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join("\n");
                        let bot = row.bot_name.clone();
                        let title = row.title.clone();
                        self.state.status_toast = Some(format!(
                            "Queued fix for {bot}: {title} (re-run /review after)"
                        ));
                        self.push_system_chat_note(format!(
                            "[Fix Failed] Routing compact repro to {bot} for `{title}`:\n{repro}\nRe-run `/review` once patched."
                        ));
                    }
                    return;
                }
                KeyCode::Esc => {
                    if let Some(dock) = self.subagent_dock.as_mut() {
                        dock.hide();
                    }
                    self.subagent_dock_focused = false;
                    return;
                }
                _ => {}
            }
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

        // Global PageUp/PageDown scroll chat from ANY pane (unless an inline popup is open)
        if key.code == KeyCode::PageUp && !self.slash_popup_open {
            self.scroll_chat_up(8);
            return;
        }
        if key.code == KeyCode::PageDown && !self.slash_popup_open {
            self.scroll_chat_down(8);
            return;
        }

        // Global Shift+Tab (BackTab or Tab+SHIFT across all Linux terminals) cycles PermissionMode
        let is_shift_tab = key.code == KeyCode::BackTab
            || (key.code == KeyCode::Tab && key.modifiers.contains(KeyModifiers::SHIFT));
        if is_shift_tab && !self.slash_popup_open {
            let next = self.permission_mode.next();
            self.set_permission_mode(next);
            self.state.status_toast = Some(format!(
                "Permission mode -> {} (Shift+Tab to cycle)",
                self.permission_mode.badge_label()
            ));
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

    pub(super) fn handle_custom_add_form_key(&mut self, key: KeyEvent) {
        let Some(mut form) = self.custom_add_form.take() else {
            return;
        };
        let mut save = false;
        match key.code {
            KeyCode::Esc => {
                self.state.status_toast = Some("Cancelled Add Custom Provider / CLI".into());
                return;
            }
            KeyCode::Backspace => match form.step {
                CustomAddStep::Id => {
                    form.id.pop();
                }
                CustomAddStep::Target => {
                    form.target.pop();
                }
                CustomAddStep::Key => {
                    form.key.pop();
                }
                CustomAddStep::Kind => {}
            },
            KeyCode::Tab
                if form.step == CustomAddStep::Target
                    && form.kind == CustomAddKind::ApiProvider =>
            {
                form.format = match form.format {
                    quel_core::CustomApiFormat::OpenAiCompat => {
                        quel_core::CustomApiFormat::Anthropic
                    }
                    quel_core::CustomApiFormat::Anthropic => quel_core::CustomApiFormat::Gemini,
                    quel_core::CustomApiFormat::Gemini => quel_core::CustomApiFormat::OpenAiCompat,
                };
                form.error = None;
            }
            KeyCode::Enter => match form.step {
                CustomAddStep::Kind => {
                    form.step = CustomAddStep::Id;
                    form.error = None;
                }
                CustomAddStep::Id => {
                    let id = form.id.trim().to_ascii_lowercase();
                    let safe = !id.is_empty()
                        && id != "."
                        && id != ".."
                        && !id.contains("..")
                        && id
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
                    if !safe {
                        form.error = Some("ID must use letters, digits, . _ - (no spaces)".into());
                    } else {
                        form.id = id;
                        form.step = CustomAddStep::Target;
                        form.error = None;
                    }
                }
                CustomAddStep::Target => {
                    let target = form.target.trim().to_string();
                    if target.is_empty() {
                        form.error = Some(if form.kind == CustomAddKind::ApiProvider {
                            "Base URL is required".into()
                        } else {
                            "Binary name or path is required".into()
                        });
                    } else if form.kind == CustomAddKind::ApiProvider {
                        if !quel_core::validate_http_url(&target) {
                            form.error =
                                Some("Base URL must start with http:// or https://".into());
                        } else {
                            form.target = target;
                            form.format = quel_core::infer_api_format(&form.target);
                            form.step = CustomAddStep::Key;
                            form.error = None;
                        }
                    } else {
                        form.target = target;
                        save = true;
                    }
                }
                CustomAddStep::Key => {
                    save = true;
                }
            },
            KeyCode::Char('1') if form.step == CustomAddStep::Kind => {
                form.kind = CustomAddKind::ApiProvider;
                form.step = CustomAddStep::Id;
                form.error = None;
            }
            KeyCode::Char('2') if form.step == CustomAddStep::Kind => {
                form.kind = CustomAddKind::AgentCli;
                form.step = CustomAddStep::Id;
                form.error = None;
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                match form.step {
                    CustomAddStep::Kind => {}
                    CustomAddStep::Id => {
                        if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                            form.id.push(c.to_ascii_lowercase());
                        }
                    }
                    CustomAddStep::Target => form.target.push(c),
                    CustomAddStep::Key => form.key.push(c),
                }
            }
            _ => {}
        }
        if save {
            self.finish_custom_add_form(form);
        } else {
            self.custom_add_form = Some(form);
        }
    }

    fn finish_custom_add_form(&mut self, form: CustomAddForm) {
        let id = form.id.trim().to_ascii_lowercase();
        let save_result = if form.kind == CustomAddKind::ApiProvider {
            let env_slug: String = id
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_ascii_uppercase()
                    } else {
                        '_'
                    }
                })
                .collect();
            let cfg = quel_core::CustomProviderConfig {
                id: id.clone(),
                name: id.clone(),
                api_format: form.format,
                base_url: form.target.trim().trim_end_matches('/').to_string(),
                api_key_env: if form.key.trim().is_empty()
                    && form.target.to_ascii_lowercase().contains("127.0.0.1")
                {
                    None
                } else {
                    Some(format!("{env_slug}_API_KEY"))
                },
                default_model: None,
                models: Vec::new(),
                models_endpoint: None,
            };
            quel_core::upsert_custom_provider(&cfg).map(|_| "provider")
        } else {
            let cfg = quel_core::CustomAgentConfig {
                id: id.clone(),
                name: id.clone(),
                binary: form.target.trim().to_string(),
                args: vec!["{{prompt}}".into()],
                resume_args: Vec::new(),
                models_cmd: Vec::new(),
                output_mode: quel_core::CustomOutputMode::Text,
                allow_hosts: Vec::new(),
                config_dirs: Vec::new(),
            };
            quel_core::upsert_custom_agent(&cfg).map(|_| "agent")
        };
        match save_result {
            Ok(kind) => {
                quel_core::refresh_custom_registry_cache();
                self.state.runtimes = probe_local_runtimes();
                self.state.providers = build_live_providers(&self.state.runtimes);
                let key = canonical_provider_key(&id);
                self.active_provider = id.clone();
                self.active_model = self
                    .synced_models
                    .get(&key)
                    .and_then(|v| v.first().cloned())
                    .unwrap_or_else(|| default_model_for_provider(&id).to_string());
                self.persist_active_brain_to_bot();
                if let Some(idx) = self
                    .state
                    .providers
                    .iter()
                    .position(|p| canonical_provider_key(&p.name) == key)
                {
                    self.list_cursor = idx;
                }
                if !form.key.trim().is_empty()
                    && form.kind == CustomAddKind::ApiProvider
                    && let Some(tx) = &self.dispatch_tx
                {
                    let _ = tx.try_send(BackendDispatch::SaveSecret {
                        alias: format!("custom_provider:{id}"),
                        value: form.key.trim().to_string(),
                    });
                }
                self.sync_all_detected_providers();
                let warnings = quel_core::load_custom_registry().warnings;
                self.state.status_toast = Some(if warnings.is_empty() {
                    format!("Saved custom {kind} `{id}` · syncing live models...")
                } else {
                    format!(
                        "Saved custom {kind} `{id}` · config warning: {}",
                        warnings.join("; ")
                    )
                });
            }
            Err(e) => {
                let mut form = form;
                form.error = Some(format!("Save failed: {e}"));
                self.custom_add_form = Some(form);
            }
        }
    }

    pub(super) fn handle_sidebar_key(&mut self, key: KeyEvent) {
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
            KeyCode::Char('+') => match nodes.get(self.sidebar_cursor) {
                Some(SidebarNode::Section { id, .. }) if *id == "bots" => {
                    self.open_wizard(None);
                }
                Some(SidebarNode::Bot { .. }) => {
                    self.open_wizard(None);
                }
                _ => {
                    let start = std::env::var_os("HOME")
                        .map(std::path::PathBuf::from)
                        .unwrap_or_else(|| std::path::PathBuf::from("."));
                    self.folder_picker = Some(FolderPickerState::open(
                        FolderPickerTarget::AddProject,
                        start,
                    ));
                }
            },
            KeyCode::Char('e') => {
                if let Some(SidebarNode::Bot { handle, .. }) =
                    nodes.get(self.sidebar_cursor).cloned()
                {
                    self.open_edit_wizard(&handle);
                }
            }
            KeyCode::Char('x') | KeyCode::Delete => match nodes.get(self.sidebar_cursor).cloned() {
                Some(SidebarNode::Bot { handle, .. }) => {
                    self.prompt_delete_bot(&handle);
                }
                Some(SidebarNode::Playground { session_id, .. }) => {
                    self.close_playground(&session_id);
                }
                _ => {}
            },
            KeyCode::Enter | KeyCode::Char(' ') => {
                if let Some(node) = nodes.get(self.sidebar_cursor).cloned() {
                    match node {
                        SidebarNode::Section { id, .. } => {
                            if let Some(pos) = self.collapsed_sections.iter().position(|s| *s == id)
                            {
                                self.collapsed_sections.remove(pos);
                            } else {
                                self.collapsed_sections.push(id);
                            }
                        }
                        SidebarNode::Project { name } => {
                            self.select_project_by_name(&name);
                            let dir_display = self.active_project_dir().display().to_string();
                            self.state.screen = Screen::TeamChat;
                            self.focus = FocusPane::Composer;
                            self.auto_follow = true;
                            self.main_scroll = 0;
                            self.state.status_toast =
                                Some(format!("Active project -> {name} ({dir_display})"));
                        }
                        SidebarNode::Bot { handle, .. } => {
                            self.open_direct_chat(&handle);
                            self.state.status_toast = Some(format!(
                                "Chatting with {handle} ({}/{})",
                                self.active_provider, self.active_model
                            ));
                        }
                        SidebarNode::Playground { session_id, .. } => {
                            self.focus_playground(&session_id);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn handle_main_key(&mut self, key: KeyEvent) {
        if self.active_modal.is_none() && key.code == KeyCode::Char('q') {
            self.should_quit = true;
            return;
        }
        if self.active_modal.is_none() && matches!(key.code, KeyCode::Char('G') | KeyCode::End) {
            self.auto_follow = true;
        }

        // Screen-aware Up/Down/j/k navigation (no global double-mutation or unbounded cursor!)
        let is_up = matches!(key.code, KeyCode::Up | KeyCode::Char('k'));
        let is_down = matches!(key.code, KeyCode::Down | KeyCode::Char('j'));
        let active_screen = self.active_screen();
        if is_up || is_down {
            match &active_screen {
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
                Screen::DevStudio => {
                    let max_i = self.filtered_studio_images().len().saturating_sub(1);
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
                Screen::Connect => {
                    // Handled exclusively by handle_connect_key below
                }
                _ => {}
            }
        }

        match active_screen {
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
                    self.state.status_toast =
                        Some("Skipped first-run setup · Press / for commands".into());
                }
                _ => {}
            },
            Screen::TeamChat | Screen::Approve => match key.code {
                KeyCode::Char('t') => {
                    for msg in &mut self.state.team_messages {
                        if msg.thinking.is_some() || !msg.tool_calls.is_empty() {
                            msg.thinking_expanded = !msg.thinking_expanded;
                        }
                    }
                }
                KeyCode::Char('g') => {
                    if let Some(target) = self.last_delegation_target.clone() {
                        self.open_direct_chat(&target);
                        self.state.status_toast =
                            Some(format!("Jumped to delegated thread {target}"));
                    }
                }
                KeyCode::Char('y') => {
                    if self
                        .pending_action_approval
                        .as_ref()
                        .is_some_and(|c| c.state.is_blocking_gate())
                    {
                        self.resolve_inline_action_approval(1);
                    } else {
                        let has_pending = self
                            .state
                            .approvals
                            .get(self.state.selected_approval)
                            .is_some_and(|a| a.status == ApprovalStatus::Pending);
                        if matches!(self.state.screen, Screen::Approve) || has_pending {
                            self.resolve_selected_approval(ApprovalStatus::Approved);
                        } else {
                            self.copy_focused_item();
                        }
                    }
                }
                KeyCode::Char('a') if matches!(self.state.screen, Screen::Approve) => {
                    if self
                        .pending_action_approval
                        .as_ref()
                        .is_some_and(|c| c.state.is_blocking_gate())
                    {
                        self.resolve_inline_action_approval(2);
                    }
                }
                KeyCode::Char('c') => {
                    self.copy_latest_code_block();
                }
                KeyCode::Char('Y') => {
                    self.copy_full_thread_markdown();
                }
                KeyCode::Char('n') => {
                    if self
                        .pending_action_approval
                        .as_ref()
                        .is_some_and(|c| c.state.is_blocking_gate())
                    {
                        self.begin_reject_with_reason();
                    } else {
                        self.resolve_selected_approval(ApprovalStatus::Rejected);
                    }
                }
                KeyCode::Char('d') => {
                    if matches!(self.state.screen, Screen::Approve)
                        || !self.state.approvals.is_empty()
                    {
                        self.toggle_approval_diff();
                        self.state.screen = Screen::Approve;
                        self.state.status_toast = Some("Toggled unified diff inspector".into());
                    } else {
                        self.open_diff_side_panel();
                    }
                }
                KeyCode::Char('i') => {
                    self.open_mcp_inspector_panel();
                }
                KeyCode::Char('u') => {
                    self.undo_latest_turn_snapshot();
                }
                KeyCode::Right | KeyCode::Char('l') => {
                    if !self.state.approvals.is_empty() {
                        self.state.selected_approval =
                            (self.state.selected_approval + 1) % self.state.approvals.len();
                    }
                }
                KeyCode::Left | KeyCode::Char('h') if !self.state.approvals.is_empty() => {
                    self.state.selected_approval = if self.state.selected_approval == 0 {
                        self.state.approvals.len() - 1
                    } else {
                        self.state.selected_approval - 1
                    };
                }
                KeyCode::Char('1')
                | KeyCode::Char('2')
                | KeyCode::Char('3')
                | KeyCode::Char('4') => {
                    let idx = match key.code {
                        KeyCode::Char('1') => 0,
                        KeyCode::Char('2') => 1,
                        KeyCode::Char('3') => 2,
                        _ => 3,
                    };
                    let mut chosen_task: Option<String> = None;
                    for msg in self.state.team_messages.iter_mut().rev() {
                        if let Some(card) = &mut msg.ask_card
                            && card.answered.is_none()
                            && idx < card.options.len()
                        {
                            card.selected = idx;
                            card.answered = Some(idx);
                            chosen_task = Some(card.options[idx].clone());
                            break;
                        }
                    }
                    if let Some(task_text) = chosen_task {
                        self.state.status_toast =
                            Some(format!("Answered [{}]: {task_text}", idx + 1));
                        self.send_chat_message(task_text);
                    }
                }
                _ => {}
            },
            Screen::DirectChat { ref bot_handle } => {
                let active_tid = self.active_thread_key_for_bot(bot_handle);
                match key.code {
                    KeyCode::Char('t') => {
                        if let Some(msgs) = self.thread_messages_cache.get_mut(&active_tid) {
                            for msg in msgs.iter_mut() {
                                if msg.thinking.is_some() || !msg.tool_calls.is_empty() {
                                    msg.thinking_expanded = !msg.thinking_expanded;
                                }
                            }
                        }
                        for msg in &mut self.state.direct_messages {
                            if msg.thinking.is_some() || !msg.tool_calls.is_empty() {
                                msg.thinking_expanded = !msg.thinking_expanded;
                            }
                        }
                    }
                    KeyCode::Char('g') => {
                        if let Some(target) = self.last_delegation_target.clone() {
                            self.open_direct_chat(&target);
                            self.state.status_toast =
                                Some(format!("Jumped to delegated thread {target}"));
                        }
                    }
                    KeyCode::Char('y') => {
                        self.copy_focused_item();
                    }
                    KeyCode::Char('c') => {
                        self.copy_latest_code_block();
                    }
                    KeyCode::Char('Y') => {
                        self.copy_full_thread_markdown();
                    }
                    KeyCode::Char('d') => {
                        self.open_diff_side_panel();
                    }
                    KeyCode::Char('i') => {
                        self.open_mcp_inspector_panel();
                    }
                    KeyCode::Char('u') => {
                        self.undo_latest_turn_snapshot();
                    }
                    KeyCode::Char('1')
                    | KeyCode::Char('2')
                    | KeyCode::Char('3')
                    | KeyCode::Char('4') => {
                        let idx = match key.code {
                            KeyCode::Char('1') => 0,
                            KeyCode::Char('2') => 1,
                            KeyCode::Char('3') => 2,
                            _ => 3,
                        };
                        let mut chosen_task: Option<String> = None;
                        if let Some(msgs) = self.thread_messages_cache.get_mut(&active_tid) {
                            for msg in msgs.iter_mut().rev() {
                                if let Some(card) = &mut msg.ask_card
                                    && card.answered.is_none()
                                    && idx < card.options.len()
                                {
                                    card.selected = idx;
                                    card.answered = Some(idx);
                                    chosen_task = Some(card.options[idx].clone());
                                    break;
                                }
                            }
                        }
                        if chosen_task.is_none() {
                            for msg in self.state.direct_messages.iter_mut().rev() {
                                if let Some(card) = &mut msg.ask_card
                                    && card.answered.is_none()
                                    && idx < card.options.len()
                                {
                                    card.selected = idx;
                                    card.answered = Some(idx);
                                    chosen_task = Some(card.options[idx].clone());
                                    break;
                                }
                            }
                        }
                        if let Some(task_text) = chosen_task {
                            self.handle_ask_card_choice(idx, task_text);
                        }
                    }
                    _ => {}
                }
            }
            Screen::Pty { .. } => match key.code {
                KeyCode::Char('y') => {
                    self.copy_focused_item();
                }
                KeyCode::Left | KeyCode::Right | KeyCode::Char(' ')
                    if !self.state.pty_sessions.is_empty() =>
                {
                    self.active_pty_idx = (self.active_pty_idx + 1) % self.state.pty_sessions.len();
                }
                _ => {}
            },
            Screen::Plugins => match key.code {
                KeyCode::Char('m') => {
                    self.connect.tab = ConnectTab::McpMarketplace;
                    self.open_modal(Screen::Connect);
                    self.state.status_toast =
                        Some("Opened Curated MCP Marketplace (/connect mcp)".into());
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
                            if self.state.skills[idx].enabled {
                                "checked"
                            } else {
                                "unchecked"
                            },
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
            Screen::Providers => {
                if self.custom_add_form.is_some() {
                    self.handle_custom_add_form_key(key);
                    return;
                }
                match key.code {
                    KeyCode::Char('1') => {
                        self.start_cloud_provider_auth(CloudProviderId::OpenRouter)
                    }
                    KeyCode::Char('2') => {
                        self.start_cloud_provider_auth(CloudProviderId::GoogleAiStudio)
                    }
                    KeyCode::Char('3') => self.start_cloud_provider_auth(CloudProviderId::AgnesAi),
                    KeyCode::Char('4') => {
                        self.start_cloud_provider_auth(CloudProviderId::HuggingFace)
                    }
                    KeyCode::Char('5') => {
                        self.start_cloud_provider_auth(CloudProviderId::CloudflareWorkersAi)
                    }
                    KeyCode::Char('6') => self.start_cloud_provider_auth(CloudProviderId::FalAi),
                    KeyCode::Char('7') => {
                        self.start_cloud_provider_auth(CloudProviderId::Replicate)
                    }
                    KeyCode::Char('8') => {
                        self.start_cloud_provider_auth(CloudProviderId::GoogleColabGpu)
                    }
                    KeyCode::Char('9') => {
                        self.start_cloud_provider_auth(CloudProviderId::Higgsfield)
                    }
                    KeyCode::Char('b') => {
                        self.state.execution_backend = self.state.execution_backend.next();
                        self.state.status_toast = Some(format!(
                            "ExecutionBackend -> {}",
                            self.state.execution_backend.label()
                        ));
                    }
                    KeyCode::Char('r') => {
                        quel_core::refresh_custom_registry_cache();
                        self.state.runtimes = probe_local_runtimes();
                        self.state.providers = build_live_providers(&self.state.runtimes);
                        self.sync_all_detected_providers();
                        let warnings = quel_core::load_custom_registry().warnings;
                        if warnings.is_empty() {
                            self.state.status_toast = Some(format!(
                                "Syncing all models for {} providers in parallel...",
                                self.state.providers.len()
                            ));
                        } else {
                            self.state.status_toast = Some(format!(
                                "Config warning: {} · syncing {} providers...",
                                warnings.join("; "),
                                self.state.providers.len()
                            ));
                        }
                    }
                    KeyCode::Char('a') => {
                        self.custom_add_form = Some(CustomAddForm::new());
                        self.state.status_toast = Some(
                        "Add Custom Provider / CLI: [1] API Provider or [2] Agent CLI · Esc cancels"
                            .into(),
                    );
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
                            self.persist_active_brain_to_bot();
                            self.request_model_sync(&p.name);
                            self.state.status_toast = Some(format!(
                                "Active provider -> {} ({})",
                                self.active_provider, self.active_model
                            ));
                        }
                    }
                    _ => {}
                }
            }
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
                    self.state.status_toast =
                        Some(format!("Added starter workflow: {}", next_tpl.name));
                }
                KeyCode::Char('s') => {
                    self.schedule_wizard = Some(ScheduleWizard::new(None, None));
                    self.state.status_toast = Some("Opened /schedule timer wizard".into());
                }
                _ => {}
            },
            Screen::DevStudio => {
                if self.capture_abort.is_some()
                    && matches!(
                        key.code,
                        KeyCode::Esc | KeyCode::Char('x') | KeyCode::Char('X')
                    )
                {
                    if let Some(abort) = &self.capture_abort {
                        abort.trigger();
                    }
                    self.state.status_toast = Some(
                        "⏹ Capture abort requested (kill switch): stopping input automation and finalizing recorder".into(),
                    );
                    return;
                }
                if let Some(job) = &mut self.active_studio_job
                    && !job.finished
                    && matches!(key.code, KeyCode::Char('x') | KeyCode::Char('X'))
                {
                    job.finished = true;
                    job.ok = false;
                    self.video_render_active = false;
                    self.sync_studio_job_message();
                    self.state.status_toast = Some("⏹ Studio job cancelled.".into());
                    return;
                }
                if let Some(plan) = self.capture_plan.clone() {
                    match key.code {
                        KeyCode::Char('y')
                        | KeyCode::Char('Y')
                        | KeyCode::Char('m')
                        | KeyCode::Char('M') => {
                            let manual =
                                matches!(key.code, KeyCode::Char('m') | KeyCode::Char('M'));
                            let mut plan = plan;
                            if manual {
                                plan.manual_guided = true;
                            }
                            if let Some(tx) = &self.dispatch_tx {
                                let approval = quel_core::CaptureApproval::grant(&plan);
                                let abort = quel_core::AbortFlag::new();
                                let _ = tx.try_send(BackendDispatch::RunCapture {
                                    plan: plan.clone(),
                                    approval,
                                    abort: abort.clone(),
                                });
                                self.capture_abort = Some(abort);
                                self.capture_plan = None;
                                self.state.status_toast = Some(format!(
                                    "▶ Capture approved{} · running… Esc/x = immediate kill switch",
                                    if manual { " (manual-guided)" } else { "" }
                                ));
                            } else {
                                self.state.status_toast =
                                    Some("Capture needs live mode (not demo).".into());
                            }
                            return;
                        }
                        KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                            self.capture_plan = None;
                            self.state.status_toast = Some(
                                "Capture plan rejected. Nothing was launched, clicked, typed, or recorded.".into(),
                            );
                            return;
                        }
                        _ => {}
                    }
                }
                match key.code {
                    KeyCode::Char('i') | KeyCode::Char('I') => {
                        let next = self.studio_image_provider.next();
                        self.set_studio_image_provider(next);
                        self.state.status_toast = Some(format!("Image model -> {}", next.label()));
                    }
                    KeyCode::Char('f') | KeyCode::Char('F') => {
                        self.cycle_studio_media_filter();
                        self.state.status_toast = Some(format!(
                            "Dev Studio filter -> {}",
                            self.studio_media_filter.label()
                        ));
                    }
                    KeyCode::Char('r') | KeyCode::Char('R') => {
                        self.refresh_studio_images();
                        self.state.status_toast = Some(format!(
                            "Dev Studio refreshed · {} images in .quel/media/images",
                            self.studio_images.len()
                        ));
                    }
                    KeyCode::Char('d') | KeyCode::Char('D') => {
                        let dir = self.active_project_dir().join(".quel/media/images");
                        match std::fs::create_dir_all(&dir) {
                            Ok(()) => match clipboard::open_path_detached(&dir.to_string_lossy()) {
                                Ok(()) => {
                                    self.state.status_toast =
                                        Some(format!("Opened images folder `{}`", dir.display()));
                                }
                                Err(e) => {
                                    self.state.status_toast =
                                        Some(format!("Could not open images folder: {e}"));
                                }
                            },
                            Err(e) => {
                                self.state.status_toast =
                                    Some(format!("Could not create images folder: {e}"));
                            }
                        }
                    }
                    KeyCode::Char('o') | KeyCode::Enter => {
                        if key.code == KeyCode::Char('o')
                            && self.studio_images.is_empty()
                            && self
                                .active_studio_job
                                .as_ref()
                                .is_some_and(|j| j.output_path.is_some())
                        {
                            let _ = self.open_active_studio_output();
                            return;
                        }
                        let selected = self.selected_studio_image().cloned();
                        match selected {
                            Some(img) => {
                                let path = img.path.to_string_lossy().to_string();
                                match clipboard::open_media_detached(&path) {
                                    Ok(opener) => {
                                        self.state.status_toast =
                                            Some(format!("Opened `{}` with {opener}", img.name));
                                    }
                                    Err(e) => {
                                        self.state.status_toast =
                                            Some(format!("Could not open `{}`: {e}", img.name));
                                    }
                                }
                            }
                            None => {
                                if self
                                    .active_studio_job
                                    .as_ref()
                                    .is_some_and(|j| j.output_path.is_some())
                                {
                                    let _ = self.open_active_studio_output();
                                } else {
                                    self.state.status_toast = Some(
                                        "No generated images yet. Run /imggen <prompt> first."
                                            .into(),
                                    );
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Screen::Connect => self.handle_connect_key(key),
            Screen::Lessons => self.handle_lessons_key(key),
            _ => {}
        }
    }

    pub(super) fn handle_composer_key(&mut self, key: KeyEvent) {
        if self.slash_popup_open {
            let options = self.active_popup_options();
            match key.code {
                KeyCode::Esc => {
                    self.slash_popup_open = false;
                    self.slash_explicitly_selected = false;
                    return;
                }
                KeyCode::Up => {
                    self.slash_selected = self.slash_selected.saturating_sub(1);
                    self.slash_explicitly_selected = true;
                    return;
                }
                KeyCode::Down => {
                    if !options.is_empty() && self.slash_selected + 1 < options.len() {
                        self.slash_selected += 1;
                    }
                    self.slash_explicitly_selected = true;
                    return;
                }
                KeyCode::PageUp => {
                    self.slash_selected = self.slash_selected.saturating_sub(10);
                    self.slash_explicitly_selected = true;
                    return;
                }
                KeyCode::PageDown => {
                    if !options.is_empty() {
                        self.slash_selected = (self.slash_selected + 10).min(options.len() - 1);
                    }
                    self.slash_explicitly_selected = true;
                    return;
                }
                KeyCode::Enter | KeyCode::Tab
                    if !(key.code == KeyCode::Tab
                        && key.modifiers.contains(KeyModifiers::SHIFT)) =>
                {
                    if self.popup_kind == ComposerPopupKind::Slash {
                        let raw = self.composer_text();
                        if key.code == KeyCode::Enter && (raw.contains(' ') || options.is_empty()) {
                            self.slash_popup_open = false;
                            self.slash_explicitly_selected = false;
                            if !self.execute_slash_command(&raw) {
                                self.clear_composer();
                            }
                        } else if let Some(opt) = options.get(self.slash_selected) {
                            if key.code == KeyCode::Tab
                                || matches!(opt.value.as_str(), "/imggen" | "/rawimage")
                            {
                                self.slash_popup_open = false;
                                self.slash_explicitly_selected = false;
                                self.composer_lines = vec![format!("{} ", opt.value)];
                                self.composer_row = 0;
                                if matches!(opt.value.as_str(), "/imggen" | "/rawimage") {
                                    self.state.status_toast = Some(format!(
                                        "Type your idea after `{} ` and press Enter (Research -> Plan -> Generate)",
                                        opt.value
                                    ));
                                }
                            } else {
                                let matched_cmd = quel_core::find_command_exact(&opt.value);
                                let query_tok = raw.split_whitespace().next().unwrap_or("");
                                let rank = matched_cmd
                                    .and_then(|c| quel_core::command_match_rank(c, query_tok));
                                let is_exact = rank.is_some_and(|r| r <= 1);
                                let is_name_or_alias = rank.is_some_and(|r| r <= 5);
                                let is_destructive = matched_cmd.is_some_and(|c| c.destructive);

                                if !self.slash_explicitly_selected && !is_name_or_alias {
                                    // Never let a description-text match become the primary Enter target
                                    self.slash_popup_open = false;
                                    self.slash_explicitly_selected = false;
                                    if !self.execute_slash_command(&raw) {
                                        self.clear_composer();
                                    }
                                } else if is_destructive
                                    && !is_exact
                                    && !self.slash_explicitly_selected
                                {
                                    // Destructive commands must never auto-select from a fuzzy match
                                    self.state.status_toast = Some(format!(
                                        "Destructive command `{}` requires exact name or ↑/↓/Tab selection",
                                        opt.value
                                    ));
                                } else {
                                    self.slash_popup_open = false;
                                    self.slash_explicitly_selected = false;
                                    let chosen = opt.value.clone();
                                    // `/videogen:mode` is one palette entry; keep the typed mode token.
                                    let to_run = if query_tok.starts_with(&chosen)
                                        && query_tok.len() > chosen.len()
                                    {
                                        raw
                                    } else {
                                        chosen
                                    };
                                    if !self.execute_slash_command(&to_run) {
                                        self.clear_composer();
                                    }
                                }
                            }
                        }
                        return;
                    }
                    // Non-slash inline popups (@bot, $skill, @provider, @model, @effort):
                    // If empty or Enter pressed when active line's last token already matches an option, close & submit!
                    let active_line = self
                        .composer_lines
                        .get(self.composer_row)
                        .map(|s| s.as_str())
                        .unwrap_or("");
                    let last_tok = active_line.split_whitespace().last().unwrap_or("");
                    let exact_match = options
                        .iter()
                        .any(|o| o.value.eq_ignore_ascii_case(last_tok));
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
            KeyCode::Enter
                if key
                    .modifiers
                    .intersects(KeyModifiers::SHIFT | KeyModifiers::ALT) =>
            {
                self.composer_lines.push(String::new());
                self.composer_row += 1;
            }
            KeyCode::Enter => {
                let text = self.composer_text().trim().to_string();
                if !text.is_empty() || !self.composer_attachments.is_empty() {
                    if text.starts_with('/') || text == "?" {
                        if !self.execute_slash_command(&text) {
                            self.clear_composer();
                        }
                    } else {
                        self.send_chat_message(text);
                        self.clear_composer();
                    }
                }
            }
            KeyCode::Backspace => {
                if self.composer_text().is_empty() && !self.composer_attachments.is_empty() {
                    if let Some(removed) =
                        self.remove_composer_attachment(self.composer_attachments.len() - 1)
                    {
                        self.state.status_toast =
                            Some(format!("Removed attachment {}", removed.label));
                    }
                    return;
                }
                if let Some(line) = self.composer_lines.get_mut(self.composer_row)
                    && line.pop().is_none()
                    && self.composer_row > 0
                {
                    self.composer_lines.remove(self.composer_row);
                    self.composer_row -= 1;
                }
                self.sync_slash_popup();
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                if let Some(line) = self.composer_lines.get_mut(self.composer_row) {
                    line.push(c);
                }
                self.sync_slash_popup();
            }
            _ => {}
        }
    }

    pub(super) fn handle_quick_spawn_key(&mut self, key: KeyEvent) {
        let Some(pending) = self.pending_quick_spawn.take() else {
            return;
        };
        match key.code {
            KeyCode::Enter | KeyCode::Char('y') | KeyCode::Char('Y') => {
                let role_hint = pending.handle.trim_start_matches('@');
                let bot = self.quick_spawn_specialist_bot(role_hint, Some(&pending.handle));
                self.state.status_toast = Some(format!(
                    "Spawned {} {} ({}) — running in thread",
                    bot.resolved_avatar(),
                    bot.handle,
                    bot.role.label()
                ));
                self.send_chat_message(pending.prompt);
            }
            KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') => {
                self.state.status_toast = Some(format!("Cancelled creating {}", pending.handle));
            }
            _ => {
                self.pending_quick_spawn = Some(pending);
            }
        }
    }

    pub(super) fn handle_mission_picker_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                self.mission_picker_open = false;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.mission_picker_cursor = self.mission_picker_cursor.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.mission_picker_cursor + 1 < quel_core::MissionMode::ALL.len() {
                    self.mission_picker_cursor += 1;
                }
            }
            KeyCode::Enter => {
                let mode = quel_core::MissionMode::ALL[self.mission_picker_cursor];
                self.start_mission_mode(mode, "");
            }
            KeyCode::Char(c @ '1'..='6') => {
                let idx = (c as u8 - b'1') as usize;
                if let Some(mode) = quel_core::MissionMode::ALL.get(idx).copied() {
                    self.start_mission_mode(mode, "");
                }
            }
            _ => {}
        }
    }

    pub(super) fn handle_thread_switcher_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                self.thread_switcher_open = false;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.thread_switcher_cursor = self.thread_switcher_cursor.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.thread_switcher_cursor + 1 < self.workspace_threads.len() {
                    self.thread_switcher_cursor += 1;
                }
            }
            KeyCode::Enter => {
                let idx = self.thread_switcher_cursor;
                self.thread_switcher_open = false;
                self.switch_workspace_thread_by_index(idx);
            }
            KeyCode::Char(c @ '1'..='9') => {
                let idx = (c as u8 - b'1') as usize;
                if idx < self.workspace_threads.len() {
                    self.thread_switcher_open = false;
                    self.switch_workspace_thread_by_index(idx);
                }
            }
            _ => {}
        }
    }

    pub(super) fn handle_destructive_confirm_key(&mut self, key: KeyEvent) {
        let Some(raw) = self.pending_destructive_command.take() else {
            return;
        };
        match key.code {
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                self.execute_confirmed_slash_command(&raw);
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc | KeyCode::Enter => {
                let cmd = raw.split_whitespace().next().unwrap_or(&raw);
                self.state.status_toast = Some(format!("Cancelled {cmd}"));
            }
            _ => {
                self.pending_destructive_command = Some(raw);
            }
        }
    }

    pub(super) fn handle_approval_reject_reason_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.approval_reject_reason = None;
                self.resolve_inline_action_approval_with_reason(3, "");
            }
            KeyCode::Enter => self.submit_reject_reason(),
            KeyCode::Char('n')
                if self
                    .approval_reject_reason
                    .as_ref()
                    .is_some_and(|s| s.is_empty()) =>
            {
                self.submit_reject_reason();
            }
            KeyCode::Backspace => {
                if let Some(reason) = &mut self.approval_reject_reason {
                    reason.pop();
                }
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                if let Some(reason) = &mut self.approval_reject_reason
                    && reason.len() < 160
                {
                    reason.push(c);
                }
            }
            _ => {}
        }
    }

    pub(super) fn handle_board_key(&mut self, key: KeyEvent) {
        if self.approval_reject_reason.is_some() {
            self.handle_approval_reject_reason_key(key);
            return;
        }
        match key.code {
            KeyCode::Esc => self.close_modal(),
            KeyCode::Tab | KeyCode::Right => {
                self.board_tab = self.board_tab.next();
                self.board_cursor = 0;
                self.board_diff_open = false;
            }
            KeyCode::Left => {
                self.board_tab = self.board_tab.prev();
                self.board_cursor = 0;
                self.board_diff_open = false;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.board_cursor = self.board_cursor.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                let max_i = self
                    .board_items_for_tab(self.board_tab)
                    .len()
                    .saturating_sub(1);
                self.board_cursor = (self.board_cursor + 1).min(max_i);
            }
            KeyCode::Enter => self.jump_to_board_item(),
            KeyCode::Char('y') => self.resolve_board_approval(1),
            KeyCode::Char('a') => self.resolve_board_approval(2),
            KeyCode::Char('n') => self.resolve_board_approval(3),
            KeyCode::Char('m') => self.merge_selected_board_worktree(),
            KeyCode::Char('x') => self.abort_selected_board_worker(),
            KeyCode::Char('d') => {
                self.toggle_board_preview();
                self.board_diff_scroll = 0;
            }
            _ => {}
        }
    }

    pub(super) fn resolve_selected_approval(&mut self, status: ApprovalStatus) {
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

    pub(super) fn handle_lessons_key(&mut self, key: KeyEvent) {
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
                            if lesson.enabled {
                                "enabled"
                            } else {
                                "disabled"
                            }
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

    pub(super) fn open_mcp_connect_modal(&mut self, id_or_name: &str) {
        if let Some(entry) = find_mcp_catalog_entry(id_or_name) {
            let already = self.connect.connected_mcps.iter().any(|id| id == entry.id);
            self.mcp_connect_modal = Some(McpConnectModal::from_entry(entry, already));
            self.state.status_toast = Some(format!("Configure & connect {}", entry.name));
        }
    }

    pub(super) fn handle_mcp_connect_modal_key(&mut self, key: KeyEvent) {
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
            KeyCode::Char('d')
                if key.modifiers.contains(KeyModifiers::CONTROL) && m.already_connected =>
            {
                if let Some(store) = &self.store {
                    let _ = store.upsert_mcp_server(
                        &m.id,
                        &m.name,
                        &m.transport,
                        &m.command_or_url,
                        None,
                        false,
                    );
                }
                self.connect.connected_mcps.retain(|id| id != &m.id);
                if let Some(p) = self.state.plugins.iter_mut().find(|p| p.name == m.name) {
                    p.enabled = false;
                    p.memory_mib = 0.0;
                }
                self.state.status_toast =
                    Some(format!("Disconnected {} (saved in quel.db)", m.name));
                return;
            }
            KeyCode::Char('o') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                if let Some(tx) = &self.dispatch_tx {
                    let _ = tx.try_send(BackendDispatch::StartMcpOAuth {
                        server_id: m.id.clone(),
                        endpoint_url: Some(m.command_or_url.clone()),
                        cancel: CancellationToken::new(),
                    });
                    self.state.status_toast = Some(format!(
                        "Starting 1-click browser auth for {} ({})...",
                        m.name, m.auth_kind_label
                    ));
                } else {
                    let _ = quel_core::open_agent_login_url(&m.oauth_or_token_url);
                    self.state.status_toast = Some(format!("Opened {}", m.oauth_or_token_url));
                }
                self.mcp_connect_modal = Some(m);
                return;
            }
            KeyCode::Enter => {
                // 1-Click Browser OAuth path: pressing Enter with empty token on an OAuth connector
                // launches the browser PKCE / CLI reuse flow automatically!
                if m.requires_secret
                    && m.secret_input.trim().is_empty()
                    && !m.already_connected
                    && m.supports_oauth
                    && let Some(tx) = &self.dispatch_tx
                {
                    let _ = tx.try_send(BackendDispatch::StartMcpOAuth {
                        server_id: m.id.clone(),
                        endpoint_url: Some(m.command_or_url.clone()),
                        cancel: CancellationToken::new(),
                    });
                    self.state.status_toast =
                        Some(format!("Opening 1-click browser OAuth for {}...", m.name));
                    self.mcp_connect_modal = Some(m);
                    return;
                }
                let secret_ref = if !m.secret_input.trim().is_empty() {
                    let alias = format!("quel:mcp:{}", m.id);
                    if let Some(tx) = &self.dispatch_tx {
                        let _ = tx.try_send(BackendDispatch::SaveSecret {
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
                    p.memory_mib = 0.0;
                }
                let count = self.connect.connected_mcps.len();
                self.state.status_toast =
                    Some(check_mcp_bloat_warning(count).unwrap_or_else(|| {
                        format!(
                            "✓ Connected {} {} (saved in quel.db{})",
                            m.name,
                            m.ram_badge,
                            if secret_ref.is_some() {
                                " · token -> OS Keychain"
                            } else {
                                ""
                            }
                        )
                    }));
                return;
            }
            KeyCode::Backspace => {
                let target = if m.field_focus == 0 {
                    &mut m.command_or_url
                } else {
                    &mut m.secret_input
                };
                target.pop();
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                let target = if m.field_focus == 0 {
                    &mut m.command_or_url
                } else {
                    &mut m.secret_input
                };
                target.push(c);
            }
            _ => {}
        }
        self.mcp_connect_modal = Some(m);
    }

    pub(super) fn is_connect_mcp_search_active(&self) -> bool {
        self.focus == FocusPane::Main
            && self.active_screen() == Screen::Connect
            && self.connect.tab == ConnectTab::McpMarketplace
            && self.connect.mcp_search_active
    }

    pub(super) fn handle_command_palette_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.command_palette_open = false;
                self.command_palette_query.clear();
                self.command_palette_selected = 0;
            }
            KeyCode::Up => {
                self.command_palette_selected = self.command_palette_selected.saturating_sub(1);
            }
            KeyCode::Down => {
                let len = self.filtered_command_palette_items().len();
                if len > 0 {
                    self.command_palette_selected =
                        (self.command_palette_selected + 1).min(len - 1);
                }
            }
            KeyCode::Enter => {
                let items = self.filtered_command_palette_items();
                if let Some(item) = items.get(self.command_palette_selected).cloned() {
                    self.command_palette_open = false;
                    self.command_palette_query.clear();
                    self.command_palette_selected = 0;
                    self.execute_command_palette_action(item.action);
                }
            }
            KeyCode::Backspace => {
                self.command_palette_query.pop();
                self.command_palette_selected = 0;
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                self.command_palette_query.push(c);
                self.command_palette_selected = 0;
            }
            _ => {}
        }
    }

    pub(super) fn handle_connect_mcp_search_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.connect.mcp_search.clear();
                self.connect.mcp_search_active = false;
                self.connect.mcp_cursor = 0;
                self.state.status_toast = Some("Cleared MCP search".into());
            }
            KeyCode::Enter => {
                self.connect.mcp_search_active = false;
            }
            KeyCode::Up => {
                self.connect.mcp_search_active = false;
                self.connect.mcp_cursor = self.connect.mcp_cursor.saturating_sub(1);
            }
            KeyCode::Down => {
                self.connect.mcp_search_active = false;
                let items =
                    filter_mcp_catalog(&self.connect.mcp_search, self.connect.mcp_category_filter);
                if self.connect.mcp_cursor + 1 < items.len() {
                    self.connect.mcp_cursor += 1;
                }
            }
            KeyCode::Backspace => {
                self.connect.mcp_search.pop();
                self.connect.mcp_cursor = 0;
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                self.connect.mcp_search.push(c);
                self.connect.mcp_cursor = 0;
            }
            _ => {}
        }
    }

    pub(super) fn handle_connect_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('1') => {
                self.connect.mcp_search_active = false;
                self.connect.tab = ConnectTab::VpsQuelBox;
                self.state.status_toast = Some(
                    "Tab [1]: VPS Boxes (20) · [f] category · [p] copy `quel pair` · [t] test Warden · [a/b/c] setup".into(),
                );
            }
            KeyCode::Char('2') => {
                self.connect.mcp_search_active = false;
                self.connect.tab = ConnectTab::McpMarketplace;
                self.state.status_toast = Some(
                    "Tab [2]: MCP & Plugins (OAuth) · [↑/↓] browse · [Enter/o] 1-click connect · [s] search · [f] filter".into(),
                );
            }
            KeyCode::Char('3') => {
                self.connect.mcp_search_active = false;
                self.connect.tab = ConnectTab::GpuColab;
                self.state.status_toast = Some(
                    "Tab [3]: GPU & Colab (10) · [↑/↓] browse · [f] filter tier · [Enter] 1-click connect / export notebook".into(),
                );
            }
            KeyCode::Char('4') => {
                self.connect.mcp_search_active = false;
                self.connect.tab = ConnectTab::BrainsClis;
                self.state.status_toast = Some(
                    "Tab [4]: Brains & CLIs · [↑/↓] select · [Enter] open /providers or sign in"
                        .into(),
                );
            }
            _ => match self.connect.tab {
                ConnectTab::VpsQuelBox => {
                    let vps_list =
                        quel_core::filter_vps_providers(self.connect.vps_category_filter);
                    match key.code {
                        KeyCode::Char('a') => {
                            self.connect.vps_mode = 0;
                            self.state.status_toast =
                                Some("VPS Path A: Auto-Discover + 20 VPS Catalog".into());
                        }
                        KeyCode::Char('b') => {
                            self.connect.vps_mode = 1;
                            self.state.status_toast =
                                Some("VPS Path B: Fresh VPS (cloud-init)".into());
                        }
                        KeyCode::Char('c') => {
                            self.connect.vps_mode = 2;
                            self.state.status_toast =
                                Some("VPS Path C: Existing VPS / `quel pair`".into());
                        }
                        KeyCode::Right | KeyCode::Char('l') => {
                            self.connect.vps_mode = (self.connect.vps_mode + 1) % 3;
                        }
                        KeyCode::Left | KeyCode::Char('h') => {
                            self.connect.vps_mode = (self.connect.vps_mode + 2) % 3;
                        }
                        KeyCode::Up | KeyCode::Char('k') => {
                            self.connect.vps_catalog_cursor =
                                self.connect.vps_catalog_cursor.saturating_sub(1);
                        }
                        KeyCode::Down | KeyCode::Char('j') => {
                            if self.connect.vps_catalog_cursor + 1 < vps_list.len() {
                                self.connect.vps_catalog_cursor += 1;
                            }
                        }
                        KeyCode::Char('f') => {
                            self.connect.vps_category_filter =
                                quel_core::VpsProviderCategory::next_filter(
                                    self.connect.vps_category_filter,
                                );
                            self.connect.vps_catalog_cursor = 0;
                        }
                        KeyCode::Char('r') => {
                            self.connect.ssh_config_hosts = quel_core::discover_ssh_config_hosts();
                            self.connect.detected_cloud_clis =
                                quel_core::detect_installed_cloud_clis()
                                    .into_iter()
                                    .map(str::to_string)
                                    .collect();
                            if let Some(tx) = &self.dispatch_tx {
                                let _ = tx.try_send(BackendDispatch::DiscoverTailscale);
                                self.state.status_toast = Some(format!(
                                    "Scanning Tailnet · found {} ~/.ssh/config host(s) & {} cloud CLI(s)",
                                    self.connect.ssh_config_hosts.len(),
                                    self.connect.detected_cloud_clis.len()
                                ));
                            } else {
                                self.state.status_toast = Some(format!(
                                    "Found {} ~/.ssh/config host(s) (Tailscale scan requires live mode)",
                                    self.connect.ssh_config_hosts.len()
                                ));
                            }
                        }
                        KeyCode::Char('p') => {
                            let cmd = quel_core::generate_quel_pair_command(
                                &self.connect.vps_hostname,
                                None,
                            );
                            crate::clipboard::copy_to_clipboard(&cmd);
                            self.state.status_toast = Some(
                                "Copied 1-line `quel pair` command (Tailscale + UFW + Warden) — paste in any VPS console!".into(),
                            );
                        }
                        KeyCode::Char('g') => {
                            if let Some(tx) = &self.dispatch_tx {
                                let _ = tx.try_send(BackendDispatch::EnsureQuelSshKey);
                                self.state.status_toast =
                                    Some("Ensuring ~/.config/quel/keys/quel_ed25519...".into());
                            }
                        }
                        KeyCode::Char('t') => {
                            let target = self
                                .connect
                                .remote_boxes
                                .first()
                                .map(|b| {
                                    (
                                        b.id.clone(),
                                        b.ssh_target.clone(),
                                        (!b.ssh_key_path.is_empty())
                                            .then(|| b.ssh_key_path.clone()),
                                    )
                                })
                                .or_else(|| {
                                    self.connect.ssh_config_hosts.first().map(|h| {
                                        (
                                            format!("ssh:{}", h.alias),
                                            h.ssh_target(),
                                            h.identity_file.clone(),
                                        )
                                    })
                                })
                                .unwrap_or_else(|| {
                                    (
                                        "default-box".into(),
                                        self.connect.vps_user_host.clone(),
                                        None,
                                    )
                                });
                            if let Some(tx) = &self.dispatch_tx {
                                let _ = tx.try_send(BackendDispatch::TestRemoteBoxWarden {
                                    box_id: target.0,
                                    ssh_target: target.1.clone(),
                                    key_path: target.2,
                                });
                                self.state.status_toast =
                                    Some(format!("Testing Warden over SSH on {}...", target.1));
                            }
                        }
                        KeyCode::Enter => {
                            if let Some(spec) = vps_list.get(self.connect.vps_catalog_cursor) {
                                let _ = quel_core::open_agent_login_url(spec.console_url);
                                let pair_cmd = quel_core::generate_quel_pair_command(
                                    &self.connect.vps_hostname,
                                    None,
                                );
                                crate::clipboard::copy_to_clipboard(&pair_cmd);
                                self.state.status_toast = Some(format!(
                                    "Opened {} ({}) & copied `quel pair` 1-liner to clipboard",
                                    spec.name,
                                    spec.connect_path.badge()
                                ));
                            }
                        }
                        KeyCode::Char('e') => {
                            let spec = QuelBoxSpec {
                                hostname: self.connect.vps_hostname.clone(),
                                ssh_user: "ubuntu".into(),
                                tailscale_authkey_placeholder: self.connect.vps_authkey.clone(),
                            };
                            let content = if self.connect.vps_mode == 1 {
                                generate_oracle_cloud_init(&spec)
                            } else {
                                generate_ssh_bootstrap_cmd(
                                    &self.connect.vps_user_host,
                                    None,
                                    &self.connect.vps_hostname,
                                )
                            };
                            let out_path = if self.connect.vps_mode == 1 {
                                "/tmp/quel-box-cloud-init.yaml"
                            } else {
                                "/tmp/quel-box-bootstrap.sh"
                            };
                            let content = content.to_string();
                            let path_for_write = out_path.to_string();
                            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                                handle.spawn_blocking(move || {
                                    let _ = std::fs::write(&path_for_write, content);
                                });
                            } else {
                                let _ = std::fs::write(out_path, content);
                            }
                            self.state.status_toast =
                                Some(format!("Exported Quel Box setup to {out_path}"));
                        }
                        KeyCode::Char('s') => {
                            self.state.execution_backend = ExecutionBackend::SshRemote;
                            self.state.status_toast =
                                Some("ExecutionBackend -> VPS / Quel Box (Tailscale SSH)".into());
                        }
                        _ => {}
                    }
                }
                ConnectTab::McpMarketplace => {
                    let items = filter_mcp_catalog(
                        &self.connect.mcp_search,
                        self.connect.mcp_category_filter,
                    );
                    match key.code {
                        KeyCode::Char('s') => {
                            self.connect.mcp_search_active = true;
                            self.state.status_toast = Some(
                                "MCP Search active — type query, Enter to filter, Esc to clear"
                                    .into(),
                            );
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
                        KeyCode::Char('o') => {
                            if let Some(entry) = items.get(self.connect.mcp_cursor) {
                                if !entry.requires_secret {
                                    self.open_mcp_connect_modal(entry.id);
                                } else if let Some(tx) = &self.dispatch_tx {
                                    let _ = tx.try_send(BackendDispatch::StartMcpOAuth {
                                        server_id: entry.id.to_string(),
                                        endpoint_url: Some(entry.command_or_url.to_string()),
                                        cancel: CancellationToken::new(),
                                    });
                                    self.state.status_toast = Some(format!(
                                        "1-click connect for {} ({})...",
                                        entry.name,
                                        entry.auth_kind().label()
                                    ));
                                }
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
                ConnectTab::GpuColab => {
                    let gpus = quel_core::filter_gpu_providers(self.connect.gpu_tier_filter);
                    match key.code {
                        KeyCode::Up | KeyCode::Char('k') => {
                            self.connect.gpu_cursor = self.connect.gpu_cursor.saturating_sub(1);
                        }
                        KeyCode::Down | KeyCode::Char('j') => {
                            if self.connect.gpu_cursor + 1 < gpus.len() {
                                self.connect.gpu_cursor += 1;
                            }
                        }
                        KeyCode::Char('f') => {
                            self.connect.gpu_tier_filter = quel_core::GpuProviderTier::next_filter(
                                self.connect.gpu_tier_filter,
                            );
                            self.connect.gpu_cursor = 0;
                        }
                        KeyCode::Enter => {
                            if let Some(spec) = gpus.get(self.connect.gpu_cursor) {
                                if spec.generates_notebook {
                                    let nb = quel_core::generate_colab_gpu_bridge_notebook(
                                        "qwen2.5-coder:7b",
                                    );
                                    let out = "/tmp/quel-gpu-bridge.ipynb";
                                    let _ = std::fs::write(out, nb);
                                    let _ = quel_core::open_agent_login_url(spec.launch_url);
                                    self.state.status_toast = Some(format!(
                                        "Exported {out} & opened {} — upload & press ▶ Run",
                                        spec.name
                                    ));
                                } else {
                                    let _ = quel_core::open_agent_login_url(spec.launch_url);
                                    self.state.status_toast = Some(format!(
                                        "Opened {} ({}) — {}",
                                        spec.name,
                                        spec.tier.label(),
                                        spec.connect_flow
                                    ));
                                }
                            }
                        }
                        _ => {}
                    }
                }
                ConnectTab::BrainsClis => match key.code {
                    KeyCode::Up | KeyCode::Char('k') => {
                        self.connect.brains_cursor = self.connect.brains_cursor.saturating_sub(1);
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        let total =
                            self.state.runtimes.len() + quel_core::CLOUD_PROVIDER_SPECS.len();
                        if self.connect.brains_cursor + 1 < total {
                            self.connect.brains_cursor += 1;
                        }
                    }
                    KeyCode::Enter => {
                        self.open_modal(Screen::Providers);
                        self.state.status_toast = Some(
                            "Opened /providers — press [Enter] for 1-click Login / OpenRouter PKCE"
                                .into(),
                        );
                    }
                    _ => {}
                },
            },
        }
    }

    pub(super) fn handle_folder_picker_key(&mut self, key: KeyEvent) {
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
                        self.state.status_toast =
                            Some(format!("Added project folder: {name} ({chosen})"));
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
}
