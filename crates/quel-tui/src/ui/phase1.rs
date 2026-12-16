use crate::app::App;
use crate::theme;
use crate::ui::markdown::render_markdown;
use quel_core::ApprovalStatus;
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Padding, Paragraph, Wrap};

const QUEL_LOGO: &[&str] = &[
    " ██████╗ ██╗   ██╗███████╗██╗     ",
    "██╔═══██╗██║   ██║██╔════╝██║     ",
    "██║   ██║██║   ██║█████╗  ██║     ",
    "██║▄▄ ██║██║   ██║██╔══╝  ██║     ",
    "╚██████╔╝╚██████╔╝███████╗███████╗",
    " ╚══▀▀═╝  ╚═════╝ ╚══════╝╚══════╝",
];

/// Ultra-clean Home Screen: centered big QUEL wordmark, zero clutter, zero boxes.
pub fn render_entry(frame: &mut Frame, app: &App, area: Rect, _focused: bool) {
    let mut lines: Vec<Line> = QUEL_LOGO
        .iter()
        .map(|row| Line::from(Span::styled(*row, theme::amber_bold())).alignment(Alignment::Center))
        .collect();

    if app.first_run_setup {
        let preferred = app.preferred_detected_runtime();
        lines.push(Line::from(""));
        lines.push(Line::from(""));
        lines.push(
            Line::from(vec![
                Span::styled("[1] ", theme::amber_bold()),
                Span::styled(format!("Quick-create @builder ({preferred})"), Style::default().fg(theme::PRIMARY)),
                Span::styled("    ", theme::muted_style()),
                Span::styled("[2] ", theme::amber_bold()),
                Span::styled("Custom /create-bot", Style::default().fg(theme::PRIMARY)),
            ])
            .alignment(Alignment::Center),
        );
    }

    let content_h = lines.len() as u16;
    let top_pad = area.height.saturating_sub(content_h) / 2;
    let centered = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(top_pad),
            Constraint::Length(content_h),
            Constraint::Min(0),
        ])
        .split(area);

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(theme::BG)),
        centered[1],
    );
}

/// Minimal borderless Team Chat stream (shows inline diff/approval strip ONLY when approvals exist).
pub fn render_team_chat(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let has_approval = !app.state.approvals.is_empty();
    let chunks = if has_approval {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Min(8),
                Constraint::Length(9),
                Constraint::Length(2),
            ])
            .split(area)
    } else {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(8)])
            .split(area)
    };

    let mut lines = Vec::new();
    if app.state.team_messages.is_empty() {
        lines.push(Line::from(Span::styled(
            "No team messages yet. Mention a bot with @ or type below.",
            theme::muted_style(),
        )));
    }
    let total_team = app.state.team_messages.len();
    for (idx, msg) in app.state.team_messages.iter().enumerate() {
        let is_streaming = app.is_busy() && !msg.is_user && idx + 1 == total_team;
        if msg.is_user {
            for (li, raw_line) in msg.body.lines().enumerate() {
                if li == 0 {
                    lines.push(Line::from(vec![
                        Span::styled("> ", Style::default().fg(theme::PROMPT_BLUE).add_modifier(Modifier::BOLD)),
                        Span::styled(raw_line, Style::default().fg(theme::PRIMARY)),
                    ]));
                } else {
                    lines.push(Line::from(vec![
                        Span::styled("  ", Style::default().fg(theme::PROMPT_BLUE)),
                        Span::styled(raw_line, Style::default().fg(theme::PRIMARY)),
                    ]));
                }
            }
            if msg.body.is_empty() {
                lines.push(Line::from(Span::styled(
                    "> ",
                    Style::default().fg(theme::PROMPT_BLUE).add_modifier(Modifier::BOLD),
                )));
            }
            lines.push(Line::from(""));
            continue;
        }
        let mut header_spans = vec![
            Span::styled("● ", theme::emerald_style()),
            Span::styled(format!("{} ", msg.handle), theme::amber_bold()),
            Span::styled(&msg.timestamp, theme::muted_style()),
        ];
        if is_streaming {
            let rt = app.active_runtime_label.as_deref().unwrap_or("agent");
            header_spans.push(Span::styled(
                format!("   {} {rt} ({:.1}s)", app.spinner_glyph(), app.elapsed_secs()),
                theme::muted_style(),
            ));
        }
        lines.push(Line::from(header_spans));
        if is_streaming && !app.live_tool_events.is_empty() {
            for (tname, tsum, status) in &app.live_tool_events {
                let (glyph, st) = match status {
                    None => (app.spinner_glyph(), theme::amber_bold()),
                    Some(true) => ("✓", theme::emerald_style()),
                    Some(false) => ("✗", theme::coral_style()),
                };
                lines.push(Line::from(vec![
                    Span::styled(format!("  {glyph} "), st),
                    Span::styled(format!("{:<12} ", tname), Style::default().fg(theme::PRIMARY).add_modifier(Modifier::BOLD)),
                    Span::styled(tsum.clone(), theme::muted_style()),
                ]));
            }
        }

        if msg.body.is_empty() && is_streaming {
            lines.push(Line::from(Span::styled(
                format!("  {} Thinking...", app.spinner_glyph()),
                theme::muted_style(),
            )));
        } else if is_streaming {
            for raw in msg.body.lines() {
                lines.push(Line::from(Span::styled(format!("  │ {raw}"), theme::muted_style())));
            }
        } else {
            lines.extend(render_markdown(&msg.body, "  "));
        }
        lines.push(Line::from(""));
    }

    let block = Block::default()
        .borders(Borders::NONE)
        .padding(Padding::new(2, 2, 1, 0))
        .style(Style::default().bg(theme::BG));
    let inner = block.inner(chunks[0]);
    let total_lines = crate::ui::word_wrapped_line_count(&lines, inner.width.max(1));
    let para = Paragraph::new(lines).wrap(Wrap { trim: false });
    let max_scroll = total_lines
        .saturating_sub(inner.height as usize)
        .min(u16::MAX as usize) as u16;
    app.last_max_scroll.set(max_scroll);
    let scroll_y = if app.auto_follow {
        max_scroll
    } else {
        app.main_scroll.min(max_scroll)
    };
    frame.render_widget(para.block(block).scroll((scroll_y, 0)), chunks[0]);
    if !app.auto_follow && scroll_y < max_scroll && chunks[0].height >= 2 {
        let delta = max_scroll.saturating_sub(scroll_y);
        let badge = Line::from(Span::styled(
            format!(" ↑ {delta} lines · G/End to follow "),
            theme::amber_bold(),
        ))
        .right_aligned();
        let badge_area = Rect::new(
            chunks[0].x,
            chunks[0].y + chunks[0].height.saturating_sub(1),
            chunks[0].width.saturating_sub(2),
            1,
        );
        frame.render_widget(Paragraph::new(badge).style(Style::default().bg(theme::SURFACE)), badge_area);
    }

    if has_approval {
        if let Some(item) = app.state.approvals.get(app.state.selected_approval) {
            let mut diff_lines = vec![Line::from(vec![
                Span::styled(format!("{} ", item.id), theme::amber_bold()),
                Span::styled(format!("{} · ", item.bot_handle), theme::emerald_style()),
                Span::styled(&item.command_or_path, theme::muted_style()),
            ])];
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
                diff_lines.push(Line::from(Span::styled(l.clone(), st)));
            }
            frame.render_widget(
                Paragraph::new(diff_lines)
                    .block(theme::panel_block("Diff Preview", false))
                    .wrap(Wrap { trim: false }),
                chunks[1],
            );

            let status_badge = match item.status {
                ApprovalStatus::Pending => Span::styled("PENDING", theme::amber_bold()),
                ApprovalStatus::Approved => Span::styled("APPROVED", theme::emerald_style()),
                ApprovalStatus::Rejected => Span::styled("REJECTED", theme::coral_style()),
            };
            let bar = Line::from(vec![
                Span::raw("  "),
                status_badge,
                Span::styled(format!("  {}  ·  ", item.title), Style::default().fg(theme::PRIMARY)),
                Span::styled("[y] Approve  ", theme::emerald_style().add_modifier(Modifier::BOLD)),
                Span::styled("[n] Reject  ", theme::coral_style().add_modifier(Modifier::BOLD)),
                Span::styled("[d] Diff", theme::amber_bold()),
            ]);
            frame.render_widget(
                Paragraph::new(bar).style(Style::default().bg(if focused { theme::SURFACE } else { theme::BG })),
                chunks[2],
            );
        }
    }
}

/// Minimal borderless 1-on-1 Bot Chat stream (Claude Code / AGY style).
pub fn render_direct_chat(
    frame: &mut Frame,
    app: &App,
    area: Rect,
    bot_handle: &str,
    _focused: bool,
) {
    let mut lines = Vec::new();
    if app.state.direct_messages.is_empty() {
        lines.push(Line::from(Span::styled(
            format!("Start a conversation with {bot_handle} below."),
            theme::muted_style(),
        )));
    }
    let total_dm = app.state.direct_messages.len();
    for (idx, msg) in app.state.direct_messages.iter().enumerate() {
        let is_streaming = app.is_busy() && !msg.is_user && idx + 1 == total_dm;
        if msg.is_user {
            for (li, raw_line) in msg.body.lines().enumerate() {
                if li == 0 {
                    lines.push(Line::from(vec![
                        Span::styled("> ", Style::default().fg(theme::PROMPT_BLUE).add_modifier(Modifier::BOLD)),
                        Span::styled(raw_line, Style::default().fg(theme::PRIMARY)),
                    ]));
                } else {
                    lines.push(Line::from(vec![
                        Span::styled("  ", Style::default().fg(theme::PROMPT_BLUE)),
                        Span::styled(raw_line, Style::default().fg(theme::PRIMARY)),
                    ]));
                }
            }
            if msg.body.is_empty() {
                lines.push(Line::from(Span::styled(
                    "> ",
                    Style::default().fg(theme::PROMPT_BLUE).add_modifier(Modifier::BOLD),
                )));
            }
            lines.push(Line::from(""));
            continue;
        }

        let mut header_spans = vec![
            Span::styled("● ", theme::emerald_style()),
            Span::styled(format!("{} ", msg.handle), theme::amber_bold()),
            Span::styled(&msg.timestamp, theme::muted_style()),
        ];
        if is_streaming {
            let rt = app.active_runtime_label.as_deref().unwrap_or("agent");
            header_spans.push(Span::styled(
                format!("   {} {rt} · {:.1}s", app.spinner_glyph(), app.elapsed_secs()),
                theme::muted_style(),
            ));
        }
        lines.push(Line::from(header_spans));

        if let Some(thinking) = &msg.thinking {
            let toggle = if msg.thinking_expanded { "▾" } else { "▸" };
            lines.push(Line::from(Span::styled(
                format!("  {toggle} Thought (press t)"),
                theme::muted_style(),
            )));
            if msg.thinking_expanded {
                for tl in thinking.lines() {
                    lines.push(Line::from(Span::styled(
                        format!("    │ {tl}"),
                        theme::muted_style(),
                    )));
                }
            }
        }

        if is_streaming && !app.live_tool_events.is_empty() {
            for (tname, tsum, status) in &app.live_tool_events {
                let (glyph, st) = match status {
                    None => (app.spinner_glyph(), theme::amber_bold()),
                    Some(true) => ("✓", theme::emerald_style()),
                    Some(false) => ("✗", theme::coral_style()),
                };
                lines.push(Line::from(vec![
                    Span::styled(format!("  {glyph} "), st),
                    Span::styled(format!("{:<12} ", tname), Style::default().fg(theme::PRIMARY).add_modifier(Modifier::BOLD)),
                    Span::styled(tsum.clone(), theme::muted_style()),
                ]));
            }
        }

        if msg.body.is_empty() && is_streaming {
            lines.push(Line::from(Span::styled(
                format!("  {} Thinking...", app.spinner_glyph()),
                theme::muted_style(),
            )));
        } else if is_streaming {
            for raw in msg.body.lines() {
                lines.push(Line::from(Span::styled(format!("  │ {raw}"), theme::muted_style())));
            }
        } else {
            lines.extend(render_markdown(&msg.body, "  "));
        }

        if let Some(card) = &msg.ask_card {
            lines.push(Line::from(""));
            lines.push(Line::from(vec![
                Span::styled("  │ ", theme::amber_bold()),
                Span::styled(&card.prompt, Style::default().fg(theme::PRIMARY).add_modifier(Modifier::BOLD)),
            ]));
            for (opt_idx, opt) in card.options.iter().enumerate() {
                let answered = card.answered == Some(opt_idx);
                let marker = if answered { "●" } else { "○" };
                let st = if answered {
                    theme::emerald_style().add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme::PRIMARY)
                };
                lines.push(Line::from(vec![
                    Span::styled(format!("  │ [{}] {marker} ", opt_idx + 1), theme::amber_bold()),
                    Span::styled(opt.clone(), st),
                ]));
            }
        }
        lines.push(Line::from(""));
    }

    let block = Block::default()
        .borders(Borders::NONE)
        .padding(Padding::new(2, 2, 1, 0))
        .style(Style::default().bg(theme::BG));
    let inner = block.inner(area);
    let total_lines = crate::ui::word_wrapped_line_count(&lines, inner.width.max(1));
    let para = Paragraph::new(lines).wrap(Wrap { trim: false });
    let max_scroll = total_lines
        .saturating_sub(inner.height as usize)
        .min(u16::MAX as usize) as u16;
    app.last_max_scroll.set(max_scroll);
    let scroll_y = if app.auto_follow {
        max_scroll
    } else {
        app.main_scroll.min(max_scroll)
    };
    frame.render_widget(para.block(block).scroll((scroll_y, 0)), area);
    if !app.auto_follow && scroll_y < max_scroll && area.height >= 2 {
        let delta = max_scroll.saturating_sub(scroll_y);
        let badge = Line::from(Span::styled(
            format!(" ↑ {delta} lines · G/End to follow "),
            theme::amber_bold(),
        ))
        .right_aligned();
        let badge_area = Rect::new(
            area.x,
            area.y + area.height.saturating_sub(1),
            area.width.saturating_sub(2),
            1,
        );
        frame.render_widget(Paragraph::new(badge).style(Style::default().bg(theme::SURFACE)), badge_area);
    }
}
