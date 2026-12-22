use crate::app::{App, CustomAddKind, CustomAddStep};
use crate::theme;
use quel_core::{ApprovalStatus, KanbanLane};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

/// Phase 3.1: Embedded Live Agent PTY Pane (standalone /pty or Ctrl+P split pane)
pub fn render_pty_pane(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let Some(sess) = app.state.pty_sessions.get(app.active_pty_idx) else {
        frame.render_widget(
            Paragraph::new("No active PTY sessions").block(theme::panel_block("Live PTY", focused)),
            area,
        );
        return;
    };

    let mut lines = vec![
        Line::from(vec![
            Span::styled(format!(" {} ", sess.bot_handle), theme::amber_bold()),
            Span::styled(
                format!("({}) ", sess.runtime),
                Style::default().fg(theme::PRIMARY),
            ),
            Span::styled(format!("· {} ", sess.status), theme::emerald_style()),
            Span::styled(
                format!("· pid {} · {:.1} MiB", sess.pid, sess.rss_mib),
                theme::muted_style(),
            ),
        ]),
        Line::from(Span::styled(
            format!(
                " cwd: {}  [Space: switch PTY · Ctrl+P: toggle split]",
                sess.cwd
            ),
            theme::muted_style(),
        )),
        Line::from(Span::styled(
            " ──────────────────────────────────────────────",
            theme::muted_style(),
        )),
    ];

    for l in &sess.lines {
        let st = if l.starts_with('$') {
            theme::amber_bold()
        } else if l.starts_with('✓') {
            theme::emerald_style()
        } else if l.starts_with("[warden]") || l.starts_with("[quel-mux]") {
            theme::muted_style()
        } else {
            Style::default().fg(theme::PRIMARY)
        };
        lines.push(Line::from(Span::styled(format!(" {l}"), st)));
    }

    let block = theme::panel_block(
        format!("Live PTY · {} ({})", sess.session_id, sess.runtime),
        focused,
    );
    let inner = block.inner(area);
    let total_lines = crate::ui::word_wrapped_line_count(&lines, inner.width.max(1));
    let scroll_y = total_lines
        .saturating_sub(inner.height as usize)
        .min(u16::MAX as usize) as u16;
    let para = Paragraph::new(lines).wrap(Wrap { trim: false });
    frame.render_widget(para.block(block).scroll((scroll_y, 0)), area);
}

/// Phase 3.2: Full Approval & Diff Inspector + Warden Policy Review
pub fn render_approve(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(5), // Approval selector header
            Constraint::Min(10),   // Diff + Warden split
            Constraint::Length(3), // Action bar
        ])
        .split(area);

    // Queue list
    let mut queue_lines = Vec::new();
    for (idx, item) in app.state.approvals.iter().enumerate() {
        let sel = idx == app.state.selected_approval;
        let status_txt = match item.status {
            ApprovalStatus::Pending => "[PENDING]",
            ApprovalStatus::Approved => "[APPROVED]",
            ApprovalStatus::Rejected => "[REJECTED]",
        };
        let st = if sel {
            Style::default()
                .fg(theme::AMBER)
                .bg(theme::BORDER)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme::PRIMARY)
        };
        queue_lines.push(Line::from(vec![
            Span::styled(if sel { " ▸ " } else { "   " }, st),
            Span::styled(format!("{:<10} ", status_txt), st),
            Span::styled(format!("{:<8} ", item.id), theme::amber_bold()),
            Span::styled(format!("{:<10} ", item.bot_handle), theme::emerald_style()),
            Span::styled(&item.title, st),
        ]));
    }
    frame.render_widget(
        Paragraph::new(queue_lines)
            .block(theme::panel_block("Approval Queue [←/→ switch]", focused)),
        chunks[0],
    );

    if let Some(item) = app.state.approvals.get(app.state.selected_approval) {
        let mid = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(64), Constraint::Percentage(36)])
            .split(chunks[1]);

        let mut diff_lines = vec![
            Line::from(vec![
                Span::styled(" Target: ", theme::muted_style()),
                Span::styled(&item.command_or_path, theme::amber_bold()),
            ]),
            Line::from(vec![
                Span::styled(" Note:   ", theme::muted_style()),
                Span::styled(&item.summary, Style::default().fg(theme::PRIMARY)),
            ]),
            Line::from(""),
        ];
        for l in &item.diff_lines {
            let st = if l.starts_with('+') {
                theme::emerald_style()
            } else if l.starts_with('-') {
                theme::coral_style()
            } else if l.starts_with("@@") {
                Style::default().fg(theme::AMBER)
            } else {
                theme::muted_style()
            };
            diff_lines.push(Line::from(Span::styled(format!(" {l}"), st)));
        }
        frame.render_widget(
            Paragraph::new(diff_lines)
                .block(theme::panel_block(
                    "Unified Diff & Command Inspector",
                    false,
                ))
                .wrap(Wrap { trim: false }),
            mid[0],
        );

        let warden_lines: Vec<Line> = item
            .warden_policy
            .iter()
            .map(|p| {
                let st = if p.starts_with("DENY") {
                    theme::coral_style()
                } else if p.starts_with("ALLOW") {
                    theme::emerald_style()
                } else {
                    Style::default().fg(theme::AMBER)
                };
                Line::from(Span::styled(format!(" {p}"), st))
            })
            .collect();
        frame.render_widget(
            Paragraph::new(warden_lines)
                .block(theme::panel_block("Warden Sandbox Policy", false))
                .wrap(Wrap { trim: false }),
            mid[1],
        );

        let actions = Line::from(vec![
            Span::styled(
                "  [y] Approve & Apply   ",
                theme::emerald_style().add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "  [n] Reject   ",
                theme::coral_style().add_modifier(Modifier::BOLD),
            ),
            Span::styled("  [←/→] Next/Prev Item", theme::muted_style()),
        ]);
        frame.render_widget(
            Paragraph::new(actions).block(theme::panel_block("Decision", focused)),
            chunks[2],
        );
    }
}

/// Phase 3.5a: Kanban Org Board with WIP Leases
pub fn render_board(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let lanes = [
        ("Backlog", KanbanLane::Backlog, theme::MUTED),
        ("In Progress (WIP)", KanbanLane::InProgress, theme::AMBER),
        ("Review", KanbanLane::Review, theme::PRIMARY),
        ("Done", KanbanLane::Done, theme::EMERALD),
    ];

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(25),
            Constraint::Percentage(25),
            Constraint::Percentage(25),
            Constraint::Percentage(25),
        ])
        .split(area);

    for (idx, (title, lane, color)) in lanes.iter().enumerate() {
        let mut lines = Vec::new();
        for task in app.state.kanban_tasks.iter().filter(|t| t.lane == *lane) {
            lines.push(Line::from(vec![
                Span::styled(
                    format!(" {} ", task.id),
                    Style::default().fg(*color).add_modifier(Modifier::BOLD),
                ),
                Span::styled(&task.owner, theme::muted_style()),
            ]));
            lines.push(Line::from(Span::styled(
                format!(" {}", task.title),
                Style::default().fg(theme::PRIMARY),
            )));
            if let Some(lease) = &task.wip_lease {
                lines.push(Line::from(Span::styled(
                    format!(" ⏱ {lease}"),
                    Style::default().fg(theme::AMBER),
                )));
            }
            lines.push(Line::from(""));
        }
        frame.render_widget(
            Paragraph::new(lines)
                .block(theme::panel_block(*title, focused && idx == 1))
                .wrap(Wrap { trim: false }),
            cols[idx],
        );
    }
}

/// Phase 3.5b: Docs Vault & RepoSpine Index Status
pub fn render_vault(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let mut lines = vec![
        Line::from(vec![
            Span::styled("  RepoSpine Semantic Index: ", theme::amber_bold()),
            Span::styled(
                "ACTIVE · 275 chunks · 3/4 docs synced",
                theme::emerald_style(),
            ),
        ]),
        Line::from(""),
    ];
    for doc in &app.state.vault_docs {
        let status = if doc.indexed {
            "● INDEXED"
        } else {
            "○ QUEUED "
        };
        let st = if doc.indexed {
            theme::emerald_style()
        } else {
            Style::default().fg(theme::AMBER)
        };
        lines.push(Line::from(vec![
            Span::styled(format!("  {status}  "), st),
            Span::styled(
                format!("{:<24} ", doc.path),
                Style::default()
                    .fg(theme::PRIMARY)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{:>3} chunks · {:<8} ", doc.chunks, doc.updated),
                theme::muted_style(),
            ),
        ]));
        lines.push(Line::from(Span::styled(
            format!("              {}", doc.summary),
            theme::muted_style(),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines)
            .block(theme::panel_block("Docs Vault · RepoSpine", focused))
            .wrap(Wrap { trim: false }),
        area,
    );
}

/// Phase 3.4a: MCP Plugins Manager (quel-mcp-mux + rmcp)
pub fn render_plugins(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let len = app.state.plugins.len().max(1);
    let cursor = app.list_cursor % len;
    let enabled_count = app.state.plugins.iter().filter(|p| p.enabled).count();
    let mut lines = vec![Line::from(Span::styled(
        "  Shared MCP Multiplexer (quel-mcp-mux + rmcp) · [↑↓/Space: toggle · m: Open Curated MCP Marketplace]",
        theme::muted_style(),
    ))];
    if let Some(warn) = quel_core::check_mcp_bloat_warning(enabled_count) {
        lines.push(Line::from(Span::styled(
            format!("  ⚠ {warn}"),
            theme::coral_style(),
        )));
    }
    lines.push(Line::from(""));
    let max_visible = (area.height as usize)
        .saturating_sub(lines.len() + 3)
        .max(4);
    let start = cursor.saturating_sub(max_visible.saturating_sub(2));
    for (idx, p) in app
        .state
        .plugins
        .iter()
        .enumerate()
        .skip(start)
        .take(max_visible)
    {
        let sel = focused && idx == cursor;
        let marker = if sel { "▸ " } else { "  " };
        let badge = if p.enabled { "[x] " } else { "[ ] " };
        let st = if sel {
            theme::amber_bold()
        } else if p.enabled {
            theme::emerald_style()
        } else {
            theme::muted_style()
        };
        lines.push(Line::from(vec![
            Span::styled(format!("  {marker}{badge}"), st),
            Span::styled(
                format!("{:<24} ", p.name),
                if sel {
                    theme::amber_bold()
                } else {
                    Style::default().fg(theme::PRIMARY)
                },
            ),
            Span::styled(format!("{:<32} ", p.transport), theme::muted_style()),
            Span::styled(format!("{:>2} tools", p.tools_count), theme::muted_style()),
        ]));
    }
    frame.render_widget(
        Paragraph::new(lines).block(theme::panel_block("MCP Plugins (/plugins)", focused)),
        area,
    );
}

/// Phase 3.4b: aisskills Progressive-Disclosure Marketplace
pub fn render_skills(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let len = app.state.skills.len().max(1);
    let cursor = app.list_cursor % len;
    let selected_count = app.state.skills.iter().filter(|s| s.enabled).count();
    let est_index_tok = selected_count * 30;
    let mut lines = vec![
        Line::from(vec![
            Span::styled(
                format!(
                    "  Multi-Select Skills: {selected_count} selected (~{est_index_tok} tok compact index)  "
                ),
                theme::amber_bold(),
            ),
            Span::styled(
                "[Space: check · a: toggle all · n: /create-skill]",
                theme::muted_style(),
            ),
        ]),
        Line::from(""),
    ];
    let max_visible = ((area.height as usize).saturating_sub(5) / 2).max(2);
    let start = cursor.saturating_sub(max_visible.saturating_sub(1));
    if app.state.skills.is_empty() {
        lines.push(Line::from(Span::styled(
            "  No local skills found yet. Press [n] or run /create-skill to create your first SKILL.md.",
            theme::muted_style(),
        )));
    }
    for (idx, s) in app
        .state
        .skills
        .iter()
        .enumerate()
        .skip(start)
        .take(max_visible)
    {
        let sel = focused && idx == cursor;
        let badge = if s.enabled { "[x] " } else { "[ ] " };
        let st = if sel {
            Style::default()
                .fg(theme::AMBER)
                .bg(theme::BORDER)
                .add_modifier(Modifier::BOLD)
        } else if s.enabled {
            theme::emerald_style()
        } else {
            theme::muted_style()
        };
        lines.push(Line::from(vec![
            Span::styled(format!("  {badge}"), st),
            Span::styled(
                format!("{:<22} ", s.name),
                Style::default()
                    .fg(theme::PRIMARY)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!("{:<18} ", s.pack), theme::muted_style()),
            Span::styled(
                format!("~{} tok", s.tokens_on_load),
                Style::default().fg(theme::AMBER),
            ),
        ]));
        lines.push(Line::from(Span::styled(
            format!("             {}", s.description),
            theme::muted_style(),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines)
            .block(theme::panel_block("Skills Marketplace (/skills)", focused))
            .wrap(Wrap { trim: false }),
        area,
    );
}

/// Phase 3.3a: Providers & Keychain
pub fn render_providers(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let mut lines = vec![
        Line::from(vec![
            Span::styled("  ExecutionBackend [b: toggle]: ", theme::muted_style()),
            Span::styled(app.state.execution_backend.label(), theme::amber_bold()),
        ]),
        Line::from(vec![
            Span::styled("  Active Chat Override:         ", theme::muted_style()),
            Span::styled(
                format!(
                    "{} · {} · effort: {}",
                    app.active_provider, app.active_model, app.active_effort
                ),
                theme::emerald_style().add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "   [r: Sync All Models · a: Add Custom Provider / CLI · Enter: select]",
                theme::muted_style(),
            ),
        ]),
        Line::from(""),
    ];
    lines.push(Line::from(vec![
        Span::styled(
            "  [a] ",
            theme::emerald_style().add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "Add Custom Provider / CLI (Groq, DeepSeek, LM Studio, aider, goose, ...)",
            Style::default().fg(theme::PRIMARY),
        ),
    ]));
    if let Some(form) = &app.custom_add_form {
        lines.push(Line::from(""));
        let kind_label = if form.kind == CustomAddKind::ApiProvider {
            "API Provider"
        } else {
            "Agent CLI"
        };
        lines.push(Line::from(Span::styled(
            format!("  ▸ Add Custom {kind_label} ({})", form.step_label()),
            theme::amber_bold(),
        )));
        match form.step {
            CustomAddStep::Kind => {
                lines.push(Line::from(
                    "    Choose type: [1] API Provider (OpenAI/Anthropic/Gemini compatible)  [2] Agent CLI",
                ));
            }
            CustomAddStep::Id => {
                lines.push(Line::from(format!("    ID: {}", form.id)));
            }
            CustomAddStep::Target => {
                if form.kind == CustomAddKind::ApiProvider {
                    lines.push(Line::from(format!(
                        "    Base URL: {}   (format: {} · Tab cycles format)",
                        form.target,
                        form.format.as_str()
                    )));
                } else {
                    lines.push(Line::from(format!(
                        "    Binary (name in PATH or path): {}",
                        form.target
                    )));
                }
            }
            CustomAddStep::Key => {
                let masked = "•".repeat(form.key.chars().count());
                lines.push(Line::from(format!(
                    "    API key (optional, saved to OS keychain): {masked}"
                )));
            }
        }
        if let Some(err) = &form.error {
            lines.push(Line::from(Span::styled(
                format!("    ⚠ {err}"),
                Style::default()
                    .fg(theme::AMBER)
                    .add_modifier(Modifier::BOLD),
            )));
        }
        lines.push(Line::from(Span::styled(
            "    [Enter] next/save   [Esc] cancel",
            theme::muted_style(),
        )));
    }
    if app.state.providers.is_empty() {
        lines.push(Line::from(Span::styled(
            "  No local AI providers detected yet. Press [r] to sync PATH, shims & custom configs.",
            theme::muted_style(),
        )));
    } else {
        let len = app.state.providers.len().max(1);
        let cursor = app.list_cursor % len;
        for (idx, p) in app.state.providers.iter().enumerate() {
            let sel = focused && idx == cursor;
            let is_active = p.name == app.active_provider;
            let health = if is_active {
                "★ ACTIVE "
            } else if p.healthy {
                "● READY  "
            } else {
                "○ DOWN   "
            };
            let st = if sel {
                Style::default()
                    .fg(theme::AMBER)
                    .bg(theme::BORDER)
                    .add_modifier(Modifier::BOLD)
            } else if is_active {
                theme::amber_bold()
            } else {
                theme::emerald_style()
            };
            let key = quel_core::canonical_provider_key(&p.name);
            let model_label = match app.synced_models.get(&key) {
                Some(list) if list.len() > 1 => {
                    format!("{} (+{} live)", list[0], list.len() - 1)
                }
                Some(list) if !list.is_empty() => format!("{} (live)", list[0]),
                _ => p.default_model.clone(),
            };
            lines.push(Line::from(vec![
                Span::styled(format!("  {health} "), st),
                Span::styled(
                    format!("{:<16} ", p.name),
                    Style::default()
                        .fg(theme::PRIMARY)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!("{:<14} ", p.storage), theme::muted_style()),
                Span::styled(
                    format!("{:<28} ", model_label),
                    Style::default().fg(theme::AMBER),
                ),
                Span::styled(&p.key_status, theme::muted_style()),
            ]));
            if let Some(warn) = app.model_sync_warnings.get(&key) {
                lines.push(Line::from(Span::styled(
                    format!("      ⚠ sync: {warn}"),
                    Style::default().fg(theme::AMBER),
                )));
            }
            if let Some(summary) = app.model_sync_summaries.get(&key) {
                lines.push(Line::from(Span::styled(
                    format!("      models: {summary}"),
                    theme::muted_style(),
                )));
            }
        }
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  Zero-Friction Studio & Cloud Auth (OS Keychain Only · Zero `export API_KEY=...`)",
        theme::amber_bold(),
    )));
    for (idx, spec) in quel_core::CLOUD_PROVIDER_SPECS.iter().enumerate() {
        lines.push(Line::from(vec![
            Span::styled(
                format!("  [{}] ", idx + 1),
                theme::emerald_style().add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{:<44} ", spec.label),
                Style::default().fg(theme::PRIMARY),
            ),
            Span::styled(spec.key_hint, theme::muted_style()),
        ]));
    }

    if let Some(prompt) = &app.provider_auth_prompt {
        let spec = quel_core::provider_auth_spec(prompt.provider);
        let masked = "•".repeat(prompt.masked_input.chars().count());
        let needs_secondary =
            spec.auth_kind == quel_core::ProviderAuthKind::DeepLinkApiKeyAndAccountId;
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!("  ▸ Connect {} — {}", spec.label, prompt.status_line),
            theme::amber_bold(),
        )));
        let key_cursor = if !prompt.editing_secondary { "█" } else { "" };
        lines.push(Line::from(vec![
            Span::styled("    API Key / Code: ", theme::muted_style()),
            Span::styled(
                format!("{masked}{key_cursor}"),
                theme::emerald_style().add_modifier(Modifier::BOLD),
            ),
        ]));
        if needs_secondary {
            let sec_cursor = if prompt.editing_secondary { "█" } else { "" };
            lines.push(Line::from(vec![
                Span::styled("    Account ID (32-hex) [Tab]: ", theme::muted_style()),
                Span::styled(
                    format!("{}{sec_cursor}", prompt.secondary_input),
                    Style::default().fg(theme::PRIMARY),
                ),
            ]));
        }
        lines.push(Line::from(Span::styled(
            "    [Enter] Validate with live ping & save to OS Keychain   [Esc] Cancel",
            theme::muted_style(),
        )));
    }

    frame.render_widget(
        Paragraph::new(lines)
            .block(theme::panel_block(
                "Providers & Keychain (/providers)",
                focused,
            ))
            .wrap(Wrap { trim: false }),
        area,
    );
}

/// Phase 3.3b: Settings
pub fn render_settings(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let lines = vec![
        Line::from(vec![
            Span::styled("  Theme:              ", theme::muted_style()),
            Span::styled(
                "Graphite Dark (#121316) · Warm Amber (#FFBD4E)",
                theme::amber_bold(),
            ),
        ]),
        Line::from(vec![
            Span::styled("  Event Loop:         ", theme::muted_style()),
            Span::styled(
                "Strict tokio::select! (0.0% idle CPU)",
                theme::emerald_style(),
            ),
        ]),
        Line::from(vec![
            Span::styled("  Terminal Signals:   ", theme::muted_style()),
            Span::styled("OSC 7501 Enabled", theme::emerald_style()),
        ]),
        Line::from(vec![
            Span::styled("  Secrets Storage:    ", theme::muted_style()),
            Span::styled(
                "OS Keychain (oo7 / keyring) — never written to quel.db",
                Style::default().fg(theme::PRIMARY),
            ),
        ]),
        Line::from(vec![
            Span::styled("  Warden Defaults:    ", theme::muted_style()),
            Span::styled(
                "DENY **/.env*, ~/.ssh/**, ~/.gnupg/**",
                theme::coral_style(),
            ),
        ]),
        Line::from(vec![
            Span::styled("  ExecutionBackend:   ", theme::muted_style()),
            Span::styled(app.state.execution_backend.label(), theme::amber_bold()),
            Span::styled("  [press b to switch]", theme::muted_style()),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled("  Detected Runtimes:  ", theme::muted_style()),
            Span::styled(
                format!(
                    "{} ready ({})",
                    app.state.runtimes.iter().filter(|r| r.detected).count(),
                    app.state
                        .runtimes
                        .iter()
                        .filter(|r| r.detected)
                        .map(|r| r.name.as_str())
                        .collect::<Vec<_>>()
                        .join(" · ")
                ),
                theme::emerald_style(),
            ),
        ]),
    ];
    frame.render_widget(
        Paragraph::new(lines)
            .block(theme::panel_block("Settings (/settings)", focused))
            .wrap(Wrap { trim: false }),
        area,
    );
}
