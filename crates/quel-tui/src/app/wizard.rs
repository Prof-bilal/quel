use super::*;

impl App {
    pub(super) fn quick_create_first_bot(&mut self) {
        let runtime = self.preferred_detected_runtime();
        let model = default_model_for_provider(&runtime).to_string();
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
            provider: runtime.clone(),
            model: model.clone(),
            effort: "high".into(),
            worktree: worktree.clone(),
            rss_mib: 0.0,
            status_text: format!("Ready ({runtime}/{model})"),
            instructions: BotRole::CodingBuilder.default_rules().into(),
            powers: BotRole::CodingBuilder.default_powers(),
            avatar: BotRole::CodingBuilder.default_avatar().into(),
        };
        let yaml = WardenPolicySpec::for_bot(Vec::new(), &bot).to_yaml();
        if let Some(store) = &self.store {
            let _ = store.save_bot(&bot, &yaml);
        }
        self.state.bots.push(bot.clone());
        if let Some(proj) = self.state.projects.get_mut(self.active_project_idx) {
            proj.active_bots = self.state.bots.len();
        }
        self.first_run_setup = false;
        self.open_direct_chat("@builder");
        self.dispatch_kickoff_turn(&bot);
        self.state.status_toast = Some(format!(
            "Created @builder ({runtime}/{model}) — auto-kickoff started (read-only)!"
        ));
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
        let mut w = CreateBotWizard::new_with_catalog(prefill, runtimes, skills);
        w.worktree = self.active_project_dir().to_string_lossy().into_owned();
        w.available_models_by_provider = self.synced_models.clone();
        self.wizard = Some(w);
    }

    pub fn open_edit_wizard(&mut self, handle: &str) {
        let Some(bot) = self.state.bots.iter().find(|b| b.handle == handle).cloned() else {
            self.state.status_toast = Some(format!("Bot {handle} not found"));
            return;
        };
        self.open_wizard(Some(&bot.handle));
        let Some(w) = self.wizard.as_mut() else {
            return;
        };
        w.editing_handle = Some(bot.handle.clone());
        w.name = bot.name.clone();
        w.handle = bot.handle.clone();
        w.worktree = bot.worktree.clone();
        w.instructions = bot.instructions.clone();
        w.powers = bot.powers.clone();
        w.avatar = bot.resolved_avatar().to_string();
        w.role_idx = BotRole::ALL
            .iter()
            .position(|r| *r == bot.role)
            .unwrap_or(0);
        let brain_key = if !bot.provider.trim().is_empty() {
            bot.provider.clone()
        } else {
            bot.runtime.clone()
        };
        w.brain_idx = w
            .available_runtimes
            .iter()
            .position(|r| r == &brain_key || r == &bot.runtime)
            .unwrap_or(0);
        let models = w.models_for_selected_runtime();
        w.model_idx = models.iter().position(|m| m == &bot.model).unwrap_or(0);
        w.effort_idx = quel_core::EFFORT_LEVELS
            .iter()
            .position(|e| *e == bot.effort.as_str())
            .unwrap_or(2);
        w.avatar_cursor = quel_core::AVATAR_PRESETS
            .iter()
            .position(|(glyph, _)| *glyph == w.avatar)
            .unwrap_or(0);
        self.state.status_toast = Some(format!("Editing {handle}"));
    }

    pub(super) fn handle_wizard_key(&mut self, key: KeyEvent) {
        let Some(mut w) = self.wizard.take() else {
            return;
        };

        // If already spawned, offer [1] Chat now or [2] Assign task or Esc to close
        if let Some(handle) = w.spawned_handle.clone() {
            match key.code {
                KeyCode::Char('1') | KeyCode::Enter => {
                    self.open_direct_chat(&handle);
                    self.state.status_toast = Some(format!(
                        "Chatting with new bot {handle} ({}/{})",
                        self.active_provider, self.active_model
                    ));
                    return;
                }
                KeyCode::Char('2') => {
                    self.open_modal(Screen::Board);
                    self.state.status_toast =
                        Some(format!("Assign a task to {handle} on Org Board"));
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
            KeyCode::Right if w.step != 1 && w.step != 2 && w.step != 3 && w.step != 6 => {
                if w.step < 7 {
                    w.step += 1;
                }
            }
            KeyCode::Left if w.step != 1 && w.step != 2 && w.step != 3 && w.step != 6 => {
                w.step = w.step.saturating_sub(1);
            }
            KeyCode::BackTab => {
                w.step = w.step.saturating_sub(1);
            }
            _ => match w.step {
                // Step 1: Purpose & Role (auto-presets rules + least-privilege BotPowers)
                0 => match key.code {
                    KeyCode::Up | KeyCode::Char('k') => {
                        w.role_idx = w.role_idx.saturating_sub(1);
                        w.instructions = w.role().default_rules().to_string();
                        w.powers = w.role().default_powers();
                        w.avatar = w.role().default_avatar_for_bot(&w.handle).to_string();
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        if w.role_idx + 1 < BotRole::ALL.len() {
                            w.role_idx += 1;
                            w.instructions = w.role().default_rules().to_string();
                            w.powers = w.role().default_powers();
                            w.avatar = w.role().default_avatar_for_bot(&w.handle).to_string();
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
                    KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        w.instructions.clear();
                    }
                    KeyCode::Backspace => {
                        w.instructions.pop();
                    }
                    KeyCode::Char(c)
                        if !key
                            .modifiers
                            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                    {
                        w.instructions.push(c);
                    }
                    _ => {}
                },
                // Step 4: Brain (Provider ↑↓ · Model ←→ · Effort e)
                3 => match key.code {
                    KeyCode::Up | KeyCode::Char('k') => {
                        w.brain_idx = w.brain_idx.saturating_sub(1);
                        w.model_idx = 0;
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        if w.brain_idx + 1 < w.available_runtimes.len() {
                            w.brain_idx += 1;
                            w.model_idx = 0;
                        }
                    }
                    KeyCode::Right | KeyCode::Char('l') | KeyCode::Char('m') => {
                        let count = w.models_for_selected_runtime().len().max(1);
                        w.model_idx = (w.model_idx + 1) % count;
                    }
                    KeyCode::Left | KeyCode::Char('h') => {
                        let count = w.models_for_selected_runtime().len().max(1);
                        w.model_idx = (w.model_idx + count - 1) % count;
                    }
                    KeyCode::Char('e') => {
                        w.effort_idx = (w.effort_idx + 1) % EFFORT_LEVELS.len();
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
                // Step 7: Choose Avatar (presets + custom override)
                6 => match key.code {
                    KeyCode::Up | KeyCode::Left => {
                        w.avatar_cursor = w.avatar_cursor.saturating_sub(1);
                        if let Some((glyph, _)) = quel_core::AVATAR_PRESETS.get(w.avatar_cursor) {
                            w.avatar = (*glyph).to_string();
                        }
                    }
                    KeyCode::Down | KeyCode::Right => {
                        if w.avatar_cursor + 1 < quel_core::AVATAR_PRESETS.len() {
                            w.avatar_cursor += 1;
                            if let Some((glyph, _)) = quel_core::AVATAR_PRESETS.get(w.avatar_cursor)
                            {
                                w.avatar = (*glyph).to_string();
                            }
                        }
                    }
                    KeyCode::Backspace => {
                        w.avatar.pop();
                    }
                    KeyCode::Enter | KeyCode::Tab => w.step = 7,
                    KeyCode::Char(c)
                        if !key
                            .modifiers
                            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                    {
                        if w.avatar.chars().count() >= 4 {
                            w.avatar.clear();
                        }
                        w.avatar.push(c);
                    }
                    _ => {}
                },
                // Step 8: Confirm & Spawn
                _ => match key.code {
                    KeyCode::Enter | KeyCode::Char('y') => {
                        if !w.handle.starts_with('@') {
                            w.handle = format!("@{}", w.handle);
                        }
                        let bot = w.to_bot();
                        let warden_yaml = WardenPolicySpec::for_bot(Vec::new(), &bot).to_yaml();
                        let handle = bot.handle.clone();
                        let editing = w.editing_handle.clone();
                        if let Some(store) = &self.store {
                            let _ = store.save_bot(&bot, &warden_yaml);
                        }
                        self.first_run_setup = false;
                        if let Some(orig) = editing {
                            if let Some(existing) = self
                                .state
                                .bots
                                .iter_mut()
                                .find(|b| b.handle == orig || b.handle == handle)
                            {
                                *existing = bot.clone();
                            } else {
                                self.state.bots.push(bot.clone());
                            }
                            self.sync_active_brain_from_bot(&handle);
                            self.emit_osc(Osc7501State::Done {
                                summary: format!(
                                    "Updated {handle} ({}/{})",
                                    bot.provider, bot.model
                                ),
                            });
                            self.state.status_toast =
                                Some(format!("Updated {handle} ({}/{})", bot.provider, bot.model));
                        } else {
                            self.state.bots.push(bot.clone());
                            self.sync_active_brain_from_bot(&handle);
                            // Auto-kickoff onboarding turn in read-only / draft-only mode
                            self.dispatch_kickoff_turn(&bot);
                            self.emit_osc(Osc7501State::Done {
                                summary: format!(
                                    "Spawned {handle} ({}/{})",
                                    bot.provider, bot.model
                                ),
                            });
                            self.state.status_toast = Some(format!(
                                "Spawned {handle} ({}/{}) . auto-kickoff started!",
                                bot.provider, bot.model
                            ));
                        }
                        w.spawned_handle = Some(handle);
                    }
                    _ => {}
                },
            },
        }

        self.wizard = Some(w);
    }

    pub(super) fn handle_skill_wizard_key(&mut self, key: KeyEvent) {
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
                                pack: if draft.save_global {
                                    "global".into()
                                } else {
                                    "project".into()
                                },
                                enabled: true,
                                tokens_on_load: 30,
                                description: draft.description.clone(),
                            });
                            sw.created_path = Some(created.path.to_string_lossy().to_string());
                            sw.created_sha256 = Some(created.sha256);
                            self.state.status_toast = Some(format!(
                                "Created skill ${} + SHA-256 lockfile",
                                created.slug
                            ));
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
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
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

    pub(super) fn handle_schedule_wizard_key(&mut self, key: KeyEvent) {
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
            KeyCode::Char('c') | KeyCode::Char(' ') | KeyCode::Right | KeyCode::Left
                if w.field_focus == 3 =>
            {
                w.target = w.target.next();
            }
            KeyCode::Enter => {
                let job = build_scheduled_job_from_nl(
                    &w.bot_handle,
                    &w.when_text,
                    &w.prompt,
                    w.persistent,
                );
                if let Some(store) = &self.store {
                    let _ = store.upsert_scheduled_job(&job);
                }
                let quel_bin =
                    std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("quel"));
                let sched =
                    SystemdUserScheduler::new(SystemdUserScheduler::default_dir(), quel_bin);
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
