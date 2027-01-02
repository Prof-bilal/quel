use crate::app::{App, CustomAddKind, CustomAddStep};
use crate::theme;
use quel_core::ApprovalStatus;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use unicode_width::UnicodeWidthStr;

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
            Constraint::Length(6),
            Constraint::Min(10),
            Constraint::Length(3),
        ])
        .split(area);

    let mut queue_lines = Vec::new();
    if let Some(card) = &app.pending_action_approval {
        let risk = crate::app::risk_card_for_pending(card);
        for line in risk.lines() {
            queue_lines.push(Line::from(Span::styled(
                format!(" {line}"),
                Style::default().fg(theme::PRIMARY),
            )));
        }
        if let Some(reason) = &app.approval_reject_reason {
            queue_lines.push(Line::from(Span::styled(
                format!(" Reject reason: {reason}_"),
                theme::amber_bold(),
            )));
        }
    } else {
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
    }
    frame.render_widget(
        Paragraph::new(queue_lines).block(theme::panel_block(
            "Warden approval · plain English",
            focused,
        )),
        chunks[0],
    );

    let mut diff_lines = Vec::new();
    if app.approval_diff_open {
        if let Some(card) = &app.pending_action_approval {
            match &card.kind {
                crate::app::PendingActionKind::FileEdit { diff_preview, .. } => {
                    for l in diff_preview.lines() {
                        diff_lines.push(styled_diff_line(l));
                    }
                }
                crate::app::PendingActionKind::ShellCommand { command } => {
                    diff_lines.push(Line::from(Span::styled(
                        format!(" command: {command}"),
                        theme::amber_bold(),
                    )));
                }
                crate::app::PendingActionKind::WardenEgressBlocked { host, .. } => {
                    diff_lines.push(Line::from(Span::styled(
                        format!(" egress host: {host}"),
                        theme::amber_bold(),
                    )));
                }
                _ => {}
            }
        } else if let Some(item) = app.state.approvals.get(app.state.selected_approval) {
            for l in item
                .diff_lines
                .iter()
                .skip(app.approval_diff_scroll as usize)
            {
                diff_lines.push(styled_diff_line(l));
            }
        }
    } else {
        diff_lines.push(Line::from(Span::styled(
            " Press [d] to inspect the compact unified diff before approving",
            theme::muted_style(),
        )));
    }
    frame.render_widget(
        Paragraph::new(diff_lines)
            .block(theme::panel_block("Unified Diff", false))
            .wrap(Wrap { trim: false })
            .scroll((app.approval_diff_scroll, 0)),
        chunks[1],
    );

    let has_blocking_gate = app
        .pending_action_approval
        .as_ref()
        .is_some_and(|c| c.state.is_blocking_gate())
        || app
            .state
            .approvals
            .get(app.state.selected_approval)
            .is_some_and(|a| a.status == ApprovalStatus::Pending);
    let actions = if has_blocking_gate {
        Line::from(vec![
            Span::styled(
                "  [y] Allow Once   ",
                theme::emerald_style().add_modifier(Modifier::BOLD),
            ),
            Span::styled("  [a] Allow in This Thread   ", theme::amber_bold()),
            Span::styled(
                "  [n] Reject   ",
                theme::coral_style().add_modifier(Modifier::BOLD),
            ),
            Span::styled("  [d] Diff", theme::muted_style()),
        ])
    } else {
        Line::from(vec![Span::styled(
            "  No pending execution gate — observational runs can be stopped with [Esc]",
            theme::muted_style(),
        )])
    };
    frame.render_widget(
        Paragraph::new(actions).block(theme::panel_block("Decision", focused)),
        chunks[2],
    );
}

fn styled_diff_line(l: &str) -> Line<'static> {
    let st = if l.starts_with('+') {
        theme::emerald_style()
    } else if l.starts_with('-') {
        theme::coral_style()
    } else if l.starts_with("@@") {
        Style::default().fg(theme::AMBER)
    } else {
        theme::muted_style()
    };
    Line::from(Span::styled(format!(" {l}"), st))
}

/// Phase 2C: auto-populated 4-tab Needs You board from live state + SQLite.
pub fn render_board(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Min(6),
            Constraint::Length(2),
        ])
        .split(area);

    let mut tab_spans = Vec::new();
    for tab in crate::app::BoardTab::ALL {
        let selected = tab == app.board_tab;
        let count = app.board_items_for_tab(tab).len();
        let label = format!(" {} ({count}) ", tab.label());
        let st = if selected {
            theme::amber_bold().bg(theme::SURFACE)
        } else {
            theme::muted_style()
        };
        tab_spans.push(Span::styled(label, st));
        tab_spans.push(Span::raw(" "));
    }
    frame.render_widget(Paragraph::new(Line::from(tab_spans)), chunks[0]);

    let items = app.board_items_for_tab(app.board_tab);
    let mut lines = Vec::new();
    if items.is_empty() {
        lines.push(Line::from(Span::styled(
            "  Nothing in this tab",
            theme::muted_style(),
        )));
    }
    for (idx, item) in items.iter().enumerate() {
        let sel = idx == app.board_cursor;
        let st = if sel {
            Style::default()
                .fg(theme::AMBER)
                .bg(theme::BORDER)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme::PRIMARY)
        };
        lines.push(Line::from(vec![
            Span::styled(if sel { " ▸ " } else { "   " }, st),
            Span::styled(format!("{}  {}", item.id, item.title), st),
        ]));
        let mut meta = item.detail.clone();
        if !item.diff_stat.is_empty() {
            meta.push_str(" · ");
            meta.push_str(&item.diff_stat);
        }
        if !item.test_badge.is_empty() {
            meta.push_str(" · ");
            meta.push_str(&item.test_badge);
        }
        lines.push(Line::from(Span::styled(
            format!("    {meta}"),
            theme::muted_style(),
        )));
    }
    if app.board_diff_open
        && let Some(item) = items.get(app.board_cursor)
    {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            " Unified diff",
            theme::amber_bold(),
        )));
        let diff = app
            .board_preview
            .as_ref()
            .filter(|p| Some(p.task_id()) == item.task_id.as_deref())
            .map(|p| p.patch())
            .unwrap_or("Preview unavailable");
        if diff.trim().is_empty() {
            lines.push(Line::from(Span::styled(
                "  (no diff)",
                theme::muted_style(),
            )));
        } else {
            for l in diff.lines().skip(app.board_diff_scroll as usize).take(12) {
                lines.push(styled_diff_line(l));
            }
        }
    }
    if let Some(reason) = &app.approval_reject_reason {
        lines.push(Line::from(Span::styled(
            format!(" Reject reason: {reason}_"),
            theme::amber_bold(),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines)
            .block(theme::panel_block(app.board_tab.label(), focused))
            .wrap(Wrap { trim: false }),
        chunks[1],
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " Tab/←→ tabs · ↑↓ select · Enter jump · y/a/n approve · d diff · m merge · x abort · Esc close",
            theme::muted_style(),
        ))),
        chunks[2],
    );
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

fn line_width(line: &Line<'_>) -> usize {
    line.spans
        .iter()
        .map(|s| UnicodeWidthStr::width(s.content.as_ref()))
        .sum()
}

fn fit_line<'a>(mut line: Line<'a>, max_w: usize) -> Line<'a> {
    if max_w == 0 || line_width(&line) <= max_w {
        return line;
    }
    let mut kept = Vec::new();
    let mut used = 0usize;
    for span in line.spans.drain(..) {
        let w = UnicodeWidthStr::width(span.content.as_ref());
        if used + w <= max_w {
            used += w;
            kept.push(span);
            continue;
        }
        let remain = max_w.saturating_sub(used);
        if remain > 0 {
            kept.push(Span::styled(
                theme::truncate_cols(span.content.as_ref(), remain),
                span.style,
            ));
        }
        break;
    }
    Line::from(kept)
}

fn pad_trunc(text: &str, width: usize) -> String {
    let trimmed = theme::truncate_cols(text, width);
    let w = UnicodeWidthStr::width(trimmed.as_str());
    if w >= width {
        trimmed
    } else {
        format!("{trimmed}{}", " ".repeat(width - w))
    }
}

/// Phase 3.3a: Providers & Keychain (2-pane table + inspector).
pub fn render_providers(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(6), Constraint::Length(1)])
        .split(area);
    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(58), Constraint::Percentage(42)])
        .split(chunks[0]);

    let table_inner = theme::slate_panel("Providers", focused).inner(panes[0]);
    let inspect_inner = theme::slate_panel("Inspector", focused).inner(panes[1]);
    let table_w = table_inner.width.max(1) as usize;
    let inspect_w = inspect_inner.width.max(1) as usize;

    frame.render_widget(
        Paragraph::new(provider_table_lines(app, focused, table_w))
            .block(theme::slate_panel("Providers", focused)),
        panes[0],
    );
    frame.render_widget(
        Paragraph::new(provider_inspector_lines(app, inspect_w))
            .block(theme::slate_panel("Inspector", focused)),
        panes[1],
    );
    let footer = theme::truncate_cols(
        " ↑/↓ select · Enter activate · r sync · a add · b backend · 1-9 connect · Esc close",
        chunks[1].width.max(1) as usize,
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(footer, theme::muted_style())))
            .style(Style::default().bg(theme::BG)),
        chunks[1],
    );
}

fn provider_table_lines(app: &App, focused: bool, inner_w: usize) -> Vec<Line<'static>> {
    let mut lines = vec![fit_line(
        Line::from(Span::styled(
            pad_trunc("  STATUS   NAME              STORAGE        MODEL", inner_w),
            theme::muted_style().add_modifier(Modifier::BOLD),
        )),
        inner_w,
    )];
    if app.state.providers.is_empty() {
        lines.push(fit_line(
            Line::from(Span::styled(
                "  No providers yet. Press [r] to sync PATH, shims & custom configs.",
                theme::muted_style(),
            )),
            inner_w,
        ));
        return lines;
    }
    let len = app.state.providers.len().max(1);
    let cursor = app.list_cursor % len;
    let name_w = 16usize.min(inner_w.saturating_sub(28).max(8));
    let storage_w = 12usize.min(inner_w.saturating_sub(20).max(6));
    let model_w = inner_w.saturating_sub(10 + name_w + storage_w + 4).max(6);
    for (idx, p) in app.state.providers.iter().enumerate() {
        let sel = focused && idx == cursor;
        let is_active = p.name == app.active_provider;
        let health = if is_active {
            "★ ACTIVE"
        } else if p.healthy {
            "● READY "
        } else {
            "○ DOWN  "
        };
        let key = quel_core::canonical_provider_key(&p.name);
        let model_label = match app.synced_models.get(&key) {
            Some(list) if list.len() > 1 => format!("{} +{}", list[0], list.len() - 1),
            Some(list) if !list.is_empty() => list[0].clone(),
            _ => p.default_model.clone(),
        };
        let row_style = if sel {
            theme::selected_row_style()
        } else if is_active {
            Style::default()
                .fg(theme::BOT_ACTIVE_BORDER)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme::PRIMARY)
        };
        let marker = if sel { "▎" } else { " " };
        let body = format!(
            "{health} {} {} {}",
            pad_trunc(&p.name, name_w),
            pad_trunc(&p.storage, storage_w),
            pad_trunc(&model_label, model_w),
        );
        lines.push(fit_line(
            Line::from(vec![
                Span::styled(
                    marker.to_string(),
                    if sel {
                        Style::default()
                            .fg(theme::BOT_ACTIVE_BORDER)
                            .bg(theme::BOT_ACTIVE_BG)
                    } else {
                        Style::default()
                    },
                ),
                Span::styled(
                    theme::truncate_cols(&body, inner_w.saturating_sub(1)),
                    row_style,
                ),
            ]),
            inner_w,
        ));
    }
    lines
}

fn provider_inspector_lines(app: &App, inner_w: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let push = |lines: &mut Vec<Line<'static>>, line: Line<'static>| {
        lines.push(fit_line(line, inner_w));
    };
    push(
        &mut lines,
        Line::from(vec![
            Span::styled("Backend ", theme::muted_style()),
            Span::styled(
                app.state.execution_backend.label().to_string(),
                theme::amber_bold(),
            ),
        ]),
    );
    push(
        &mut lines,
        Line::from(vec![
            Span::styled("Active  ", theme::muted_style()),
            Span::styled(
                format!(
                    "{} · {} · {}",
                    app.active_provider, app.active_model, app.active_effort
                ),
                theme::emerald_style().add_modifier(Modifier::BOLD),
            ),
        ]),
    );
    push(&mut lines, Line::from(""));

    let selected = if app.state.providers.is_empty() {
        None
    } else {
        app.state
            .providers
            .get(app.list_cursor % app.state.providers.len())
    };
    if let Some(p) = selected {
        let key = quel_core::canonical_provider_key(&p.name);
        push(
            &mut lines,
            Line::from(Span::styled(
                p.name.clone(),
                Style::default()
                    .fg(theme::BOT_ACTIVE_BORDER)
                    .add_modifier(Modifier::BOLD),
            )),
        );
        push(
            &mut lines,
            Line::from(Span::styled(
                format!("{} · {}", p.storage, p.key_status),
                theme::muted_style(),
            )),
        );
        if let Some(warn) = app.model_sync_warnings.get(&key) {
            push(
                &mut lines,
                Line::from(Span::styled(
                    format!("⚠ sync: {warn}"),
                    Style::default().fg(theme::AMBER),
                )),
            );
        }
        if let Some(summary) = app.model_sync_summaries.get(&key) {
            push(
                &mut lines,
                Line::from(Span::styled(
                    format!("models: {summary}"),
                    theme::muted_style(),
                )),
            );
        }
        if let Some(list) = app.synced_models.get(&key) {
            for model in list.iter().take(8) {
                push(
                    &mut lines,
                    Line::from(Span::styled(
                        format!("  · {model}"),
                        Style::default().fg(theme::PRIMARY),
                    )),
                );
            }
            if list.len() > 8 {
                push(
                    &mut lines,
                    Line::from(Span::styled(
                        format!("  · +{} more", list.len() - 8),
                        theme::muted_style(),
                    )),
                );
            }
        }
    } else {
        push(
            &mut lines,
            Line::from(Span::styled(
                "Select a provider to inspect sync diagnostics.",
                theme::muted_style(),
            )),
        );
    }

    push(&mut lines, Line::from(""));
    push(
        &mut lines,
        Line::from(Span::styled(
            "Cloud connect (keychain)",
            theme::muted_style().add_modifier(Modifier::BOLD),
        )),
    );
    for (idx, spec) in quel_core::CLOUD_PROVIDER_SPECS.iter().enumerate() {
        push(
            &mut lines,
            Line::from(vec![
                Span::styled(
                    format!("[{}] ", idx + 1),
                    theme::emerald_style().add_modifier(Modifier::BOLD),
                ),
                Span::styled(spec.label.to_string(), Style::default().fg(theme::PRIMARY)),
            ]),
        );
    }

    if let Some(form) = &app.custom_add_form {
        let kind_label = if form.kind == CustomAddKind::ApiProvider {
            "API Provider"
        } else {
            "Agent CLI"
        };
        push(&mut lines, Line::from(""));
        push(
            &mut lines,
            Line::from(Span::styled(
                format!("Add Custom {kind_label} ({})", form.step_label()),
                theme::amber_bold(),
            )),
        );
        match form.step {
            CustomAddStep::Kind => {
                push(
                    &mut lines,
                    Line::from("[1] API Provider  [2] Agent CLI".to_string()),
                );
            }
            CustomAddStep::Id => {
                push(&mut lines, Line::from(format!("ID: {}", form.id)));
            }
            CustomAddStep::Target => {
                if form.kind == CustomAddKind::ApiProvider {
                    push(
                        &mut lines,
                        Line::from(format!("URL: {} ({})", form.target, form.format.as_str())),
                    );
                } else {
                    push(&mut lines, Line::from(format!("Binary: {}", form.target)));
                }
            }
            CustomAddStep::Key => {
                let masked = "•".repeat(form.key.chars().count());
                push(
                    &mut lines,
                    Line::from(format!("API key (optional): {masked}")),
                );
            }
        }
        if let Some(err) = &form.error {
            push(
                &mut lines,
                Line::from(Span::styled(
                    format!("⚠ {err}"),
                    Style::default()
                        .fg(theme::AMBER)
                        .add_modifier(Modifier::BOLD),
                )),
            );
        }
        push(
            &mut lines,
            Line::from(Span::styled(
                "[Enter] next/save · [Esc] cancel",
                theme::muted_style(),
            )),
        );
    } else {
        push(&mut lines, Line::from(""));
        push(
            &mut lines,
            Line::from(Span::styled(
                "[a] Add custom provider / CLI",
                theme::muted_style(),
            )),
        );
    }

    if let Some(prompt) = &app.provider_auth_prompt {
        let spec = quel_core::provider_auth_spec(prompt.provider);
        let masked = "•".repeat(prompt.masked_input.chars().count());
        let needs_secondary =
            spec.auth_kind == quel_core::ProviderAuthKind::DeepLinkApiKeyAndAccountId;
        push(&mut lines, Line::from(""));
        push(
            &mut lines,
            Line::from(Span::styled(
                format!("Connect {} · {}", spec.label, prompt.status_line),
                theme::amber_bold(),
            )),
        );
        let key_cursor = if !prompt.editing_secondary { "█" } else { "" };
        push(
            &mut lines,
            Line::from(vec![
                Span::styled("Key: ", theme::muted_style()),
                Span::styled(
                    format!("{masked}{key_cursor}"),
                    theme::emerald_style().add_modifier(Modifier::BOLD),
                ),
            ]),
        );
        if needs_secondary {
            let sec_cursor = if prompt.editing_secondary { "█" } else { "" };
            push(
                &mut lines,
                Line::from(vec![
                    Span::styled("Account [Tab]: ", theme::muted_style()),
                    Span::styled(
                        format!("{}{sec_cursor}", prompt.secondary_input),
                        Style::default().fg(theme::PRIMARY),
                    ),
                ]),
            );
        }
        push(
            &mut lines,
            Line::from(Span::styled(
                "[Enter] save to keychain · [Esc] cancel",
                theme::muted_style(),
            )),
        );
    }
    lines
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::text::Line;

    fn line_text(line: &Line<'_>) -> String {
        line.spans
            .iter()
            .map(|s| s.content.as_ref())
            .collect::<String>()
    }

    fn buffer_rows(term: &Terminal<TestBackend>) -> Vec<String> {
        let buf = term.backend().buffer();
        (0..buf.area.height)
            .map(|y| {
                let mut s = String::new();
                for x in 0..buf.area.width {
                    s.push_str(buf[(x, y)].symbol());
                }
                s.trim_end().to_string()
            })
            .collect()
    }

    fn has_selected_accent(term: &Terminal<TestBackend>) -> bool {
        let buf = term.backend().buffer();
        (0..buf.area.height)
            .any(|y| (0..buf.area.width).any(|x| buf[(x, y)].bg == theme::BOT_ACTIVE_BG))
    }

    #[test]
    fn providers_table_omits_sync_noise_inspector_keeps_it() {
        let mut app = App::new_demo();
        let key = quel_core::canonical_provider_key(&app.state.providers[0].name);
        app.model_sync_warnings
            .insert(key.clone(), "PATH shim missing".into());
        app.model_sync_summaries
            .insert(key.clone(), "3 live · 1 stale".into());
        app.synced_models
            .insert(key, vec!["sonnet".into(), "haiku".into()]);
        app.list_cursor = 0;

        let table: String = provider_table_lines(&app, true, 52)
            .iter()
            .map(line_text)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(table.contains("STATUS"), "table header: {table}");
        assert!(table.contains("▎"), "selected row marker: {table}");
        assert!(
            !table.contains("sync:") && !table.contains("PATH shim"),
            "sync diagnostics must not live in the table: {table}"
        );
        assert!(
            !table.contains("models:") && !table.contains("  · sonnet"),
            "model lists must not spam the table: {table}"
        );

        let inspect: String = provider_inspector_lines(&app, 36)
            .iter()
            .map(line_text)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(inspect.contains("⚠ sync:"), "inspector: {inspect}");
        assert!(
            inspect.contains("PATH shim missing"),
            "inspector: {inspect}"
        );
        assert!(inspect.contains("models:"), "inspector: {inspect}");
        assert!(inspect.contains("sonnet"), "inspector: {inspect}");
        for line in provider_inspector_lines(&app, 20) {
            assert!(
                line_width(&line) <= 20,
                "inspector line overflow: {}",
                line_text(&line)
            );
        }
        for line in provider_table_lines(&app, true, 20) {
            assert!(
                line_width(&line) <= 20,
                "table line overflow: {}",
                line_text(&line)
            );
        }
    }

    #[test]
    fn providers_modal_fits_100_and_130_cols_with_selected_accent() {
        for width in [100u16, 130u16] {
            let mut app = App::new_demo();
            app.execute_slash_command("/providers");
            let mut term = Terminal::new(TestBackend::new(width, 28)).unwrap();
            term.draw(|f| crate::ui::render(f, &app)).unwrap();
            let rendered = buffer_rows(&term).join("\n");
            assert!(
                rendered.contains("Providers") && rendered.contains("Inspector"),
                "width {width}: {rendered}"
            );
            assert!(
                rendered.contains("STATUS") && rendered.contains("STORAGE"),
                "width {width}: {rendered}"
            );
            assert!(
                has_selected_accent(&term),
                "width {width} selected row must use BOT_ACTIVE_BG"
            );
        }
    }
}
