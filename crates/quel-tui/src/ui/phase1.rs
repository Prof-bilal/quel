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
                Span::styled(
                    format!("Quick-create @builder ({preferred})"),
                    Style::default().fg(theme::PRIMARY),
                ),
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

fn short_phase_arg(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.chars().count() <= 32 {
        trimmed.to_string()
    } else {
        let head: String = trimmed.chars().take(31).collect();
        format!("{head}…")
    }
}

fn format_pill_duration(ms: u64) -> String {
    if ms >= 1000 {
        format!("{:.1}s", (ms as f64) / 1000.0)
    } else {
        format!("{ms}ms")
    }
}

/// Compute the live phase label for an active turn (`Thinking…`, `Calling tool: <name> (<arg>)…`,
/// `Generating image (<type>)…`, or `Writing…`).
fn hash_body(body: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    body.hash(&mut h);
    h.finish()
}

/// Render or retrieve cached static Markdown lines for an immutable completed `ChatMessage`,
/// returning its cached wrapped display height.
fn push_cached_markdown_body<'a>(
    lines: &mut Vec<Line<'a>>,
    app: &App,
    thread_id: &str,
    msg_idx: usize,
    msg: &quel_core::ChatMessage,
    inner_width: u16,
) -> usize {
    let body_hash = hash_body(&msg.body);
    let key = (thread_id.to_string(), msg_idx);
    if let Some(hit) = app.markdown_render_cache.borrow().get(&key)
        && hit.body_len == msg.body.len()
        && hit.body_hash == body_hash
        && hit.thinking_expanded == msg.thinking_expanded
        && hit.tools_len == msg.tool_calls.len()
        && hit.duration_ms == msg.duration_ms
        && hit.width == inner_width
    {
        lines.extend(hit.lines.iter().cloned());
        return hit.wrapped_height;
    }
    let rendered = render_markdown(&msg.body, "  ");
    let wrapped_height = crate::ui::word_wrapped_line_count(&rendered, inner_width);
    lines.extend(rendered.iter().cloned());
    let mut cache = app.markdown_render_cache.borrow_mut();
    if cache.len() > 256 {
        cache.clear();
    }
    cache.insert(
        key,
        crate::app::CachedMessageRender {
            body_len: msg.body.len(),
            body_hash,
            thinking_expanded: msg.thinking_expanded,
            tools_len: msg.tool_calls.len(),
            duration_ms: msg.duration_ms,
            width: inner_width,
            lines: rendered,
            wrapped_height,
        },
    );
    wrapped_height
}

pub fn live_phase_label(run: &crate::app::ThreadRunState, msg_body: &str) -> String {
    if let Some(tc) = run.tool_calls.iter().rev().find(|tc| tc.ok.is_none()) {
        let arg = short_phase_arg(&tc.summary);
        if tc.name.to_lowercase().contains("image") {
            return if arg.is_empty() {
                "Generating image…".to_string()
            } else {
                format!("Generating image ({arg})…")
            };
        }
        return if arg.is_empty() {
            format!("Calling tool: {}…", tc.name)
        } else {
            format!("Calling tool: {} ({arg})…", tc.name)
        };
    }
    if !msg_body.trim().is_empty() || !run.stream_buffer.trim().is_empty() {
        "Writing…".to_string()
    } else {
        "Thinking…".to_string()
    }
}

/// Group completed tool calls into compact inline pills (`✓ Read 3 files · 1.2s`, `✓ Ran cargo test · 4.1s`).
pub fn format_tool_pills(tool_calls: &[quel_core::ToolCallRecord]) -> Vec<(bool, String)> {
    let mut pills = Vec::new();
    let mut i = 0;
    while i < tool_calls.len() {
        let tc = &tool_calls[i];
        let lower = tc.name.to_lowercase();
        let is_read = matches!(lower.as_str(), "read" | "read_file" | "view_file" | "cat");
        if is_read {
            let mut count = 1usize;
            let mut total_ms = tc.duration_ms.unwrap_or(0);
            let mut all_ok = tc.ok != Some(false);
            while i + count < tool_calls.len() {
                let next = &tool_calls[i + count];
                let nl = next.name.to_lowercase();
                if matches!(nl.as_str(), "read" | "read_file" | "view_file" | "cat") {
                    total_ms += next.duration_ms.unwrap_or(0);
                    all_ok &= next.ok != Some(false);
                    count += 1;
                } else {
                    break;
                }
            }
            if count > 1 {
                let dur = if total_ms > 0 {
                    format!(" · {}", format_pill_duration(total_ms))
                } else {
                    String::new()
                };
                pills.push((all_ok, format!("Read {count} files{dur}")));
                i += count;
                continue;
            }
        }

        let ok = tc.ok != Some(false);
        let dur = tc
            .duration_ms
            .map(|ms| format!(" · {}", format_pill_duration(ms)))
            .unwrap_or_default();
        let arg = short_phase_arg(&tc.summary);
        let label = if matches!(lower.as_str(), "bash" | "shell" | "run_command" | "sh") {
            if arg.is_empty() {
                format!("Ran {}{dur}", tc.name)
            } else {
                format!("Ran {arg}{dur}")
            }
        } else if is_read {
            if arg.is_empty() {
                format!("Read file{dur}")
            } else {
                format!("Read {arg}{dur}")
            }
        } else if arg.is_empty() {
            format!("{}{dur}", tc.name)
        } else {
            format!("{} {arg}{dur}", tc.name)
        };
        pills.push((ok, label));
        i += 1;
    }
    pills
}

/// Render the persistent compact activity header + optional expanded thinking & tool list
/// for both streaming and completed assistant messages.
fn push_activity_section<'a>(
    lines: &mut Vec<Line<'a>>,
    msg: &'a quel_core::ChatMessage,
    active_run: Option<&'a crate::app::ThreadRunState>,
    spinner: &'static str,
) {
    if let Some(run) = active_run {
        // Streaming: show live thinking preview (last 3 lines) + spinner + elapsed time
        let live_thinking = if !run.thinking_buffer.trim().is_empty() {
            Some(run.thinking_buffer.as_str())
        } else {
            msg.thinking.as_deref()
        };
        if let Some(thinking) = live_thinking
            && !thinking.trim().is_empty()
        {
            lines.push(Line::from(vec![
                Span::styled(format!("  ▾ {spinner} "), theme::amber_bold()),
                Span::styled(
                    format!(
                        "Thinking · {:.1}s",
                        run.started_at.elapsed().as_secs_f32()
                    ),
                    Style::default()
                        .fg(theme::PRIMARY)
                        .add_modifier(Modifier::BOLD),
                ),
            ]));
            let all_lines: Vec<&str> = thinking.lines().collect();
            let hidden = all_lines.len().saturating_sub(4);
            if hidden > 0 {
                lines.push(Line::from(Span::styled(
                    format!("    │ … +{hidden} earlier lines"),
                    theme::muted_style(),
                )));
            }
            for tl in all_lines.into_iter().rev().take(4).rev() {
                lines.push(Line::from(Span::styled(
                    format!("    │ {tl}"),
                    theme::muted_style(),
                )));
            }
        }
        // Streaming: always show live tool rows even after response body tokens begin arriving
        for tc in &run.tool_calls {
            let (glyph, st) = match tc.ok {
                None => (spinner, theme::amber_bold()),
                Some(true) => ("✓", theme::emerald_style()),
                Some(false) => ("✗", theme::coral_style()),
            };
            let dur = tc
                .duration_ms
                .map(|ms| format!(" · {ms}ms"))
                .unwrap_or_default();
            lines.push(Line::from(vec![
                Span::styled(format!("  {glyph} "), st),
                Span::styled(
                    format!("{} ", tc.name),
                    Style::default()
                        .fg(theme::PRIMARY)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!("· {}{dur}", tc.summary), theme::muted_style()),
            ]));
        }
        return;
    }

    // Completed message: always show a visible compact activity header whenever thinking or tools exist
    let has_thinking = msg
        .thinking
        .as_deref()
        .is_some_and(|t| !t.trim().is_empty());
    let has_tools = !msg.tool_calls.is_empty();
    if !has_thinking && !has_tools {
        return;
    }

    let toggle = if msg.thinking_expanded { "▾" } else { "▸" };
    let hint = if msg.thinking_expanded {
        "[t to collapse]"
    } else {
        "[t to expand]"
    };
    let mut summary_spans: Vec<Span<'a>> = Vec::new();
    summary_spans.push(Span::styled(format!("  {toggle} "), theme::muted_style()));
    if has_thinking {
        let label = if let Some(ms) = msg.duration_ms {
            format!("Thought ({:.1}s)", (ms as f64) / 1000.0)
        } else {
            "Thought".to_string()
        };
        summary_spans.push(Span::styled(label, theme::muted_style()));
        if has_tools {
            summary_spans.push(Span::styled(" · ", theme::muted_style()));
        }
    }
    if has_tools {
        let pills = format_tool_pills(&msg.tool_calls);
        let shown = pills.len().min(3);
        for (idx, (ok, label)) in pills.iter().take(shown).enumerate() {
            if idx > 0 {
                summary_spans.push(Span::raw(" "));
            }
            let (glyph, glyph_st) = if *ok {
                ("✓", theme::emerald_style())
            } else {
                ("✗", theme::coral_style())
            };
            summary_spans.push(Span::styled("[", theme::muted_style()));
            summary_spans.push(Span::styled(format!("{glyph} "), glyph_st));
            summary_spans.push(Span::styled(label.clone(), Style::default().fg(theme::PRIMARY)));
            summary_spans.push(Span::styled("]", theme::muted_style()));
        }
        if pills.len() > shown {
            summary_spans.push(Span::styled(
                format!(" +{} more", pills.len() - shown),
                theme::muted_style(),
            ));
        }
    }
    summary_spans.push(Span::styled(format!(" {hint}"), theme::muted_style()));
    lines.push(Line::from(summary_spans));

    if msg.thinking_expanded {
        if let Some(thinking) = &msg.thinking {
            for tl in thinking.lines() {
                lines.push(Line::from(Span::styled(
                    format!("    │ {tl}"),
                    theme::muted_style(),
                )));
            }
        }
        for tc in &msg.tool_calls {
            let (glyph, st) = match tc.ok {
                None => ("·", theme::muted_style()),
                Some(true) => ("✓", theme::emerald_style()),
                Some(false) => ("✗", theme::coral_style()),
            };
            let dur = tc
                .duration_ms
                .map(|ms| format!(" · {ms}ms"))
                .unwrap_or_default();
            lines.push(Line::from(vec![
                Span::styled(format!("    {glyph} "), st),
                Span::styled(
                    format!("{} ", tc.name),
                    Style::default()
                        .fg(theme::PRIMARY)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!("· {}{dur}", tc.summary), theme::muted_style()),
            ]));
        }
    }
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
    let team_inner_w = area.width.saturating_sub(4).max(1);
    let total_team = app.state.team_messages.len();
    for (idx, msg) in app.state.team_messages.iter().enumerate() {
        let team_run = app.run_for_thread_message("team", idx, total_team);
        let is_streaming = team_run.is_some() && !msg.is_user;
        if msg.is_user {
            for (li, raw_line) in msg.body.lines().enumerate() {
                if li == 0 {
                    lines.push(Line::from(vec![
                        Span::styled(
                            "> ",
                            Style::default()
                                .fg(theme::PROMPT_BLUE)
                                .add_modifier(Modifier::BOLD),
                        ),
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
                    Style::default()
                        .fg(theme::PROMPT_BLUE)
                        .add_modifier(Modifier::BOLD),
                )));
            }
            lines.push(Line::from(""));
            continue;
        }
        let sender_bot = app.state.bots.iter().find(|b| b.handle == msg.handle);
        let sender_avatar = sender_bot.map(|b| b.resolved_avatar()).unwrap_or("🤖");
        let avatar_color = sender_bot
            .map(crate::ui::bot_avatar_color)
            .unwrap_or(theme::AMBER);
        let mut header_spans = vec![
            Span::styled("● ", theme::emerald_style()),
            Span::styled(format!("{sender_avatar} "), Style::default().fg(avatar_color)),
            Span::styled(format!("{} ", msg.handle), theme::amber_bold()),
            Span::styled(&msg.timestamp, theme::muted_style()),
        ];
        if let Some(run) = team_run.filter(|_| is_streaming) {
            let phase = live_phase_label(run, &msg.body);
            header_spans.push(Span::styled(
                format!(
                    "   {} {phase} · {:.1}s",
                    app.spinner_glyph(),
                    run.started_at.elapsed().as_secs_f32()
                ),
                theme::amber_bold(),
            ));
        }
        lines.push(Line::from(header_spans));

        push_activity_section(
            &mut lines,
            msg,
            if is_streaming { team_run } else { None },
            app.spinner_glyph(),
        );

        if msg.body.is_empty() && is_streaming {
            if let Some(run) = team_run {
                let phase = live_phase_label(run, &msg.body);
                lines.push(Line::from(Span::styled(
                    format!(
                        "  {} {phase} · {:.1}s",
                        app.spinner_glyph(),
                        run.started_at.elapsed().as_secs_f32()
                    ),
                    theme::muted_style(),
                )));
            }
        } else if is_streaming {
            for raw in msg.body.lines() {
                lines.push(Line::from(Span::styled(
                    format!("  │ {raw}"),
                    theme::muted_style(),
                )));
            }
        } else {
            push_cached_markdown_body(&mut lines, app, "team", idx, msg, team_inner_w);
        }
        if let Some(card) = &msg.ask_card {
            lines.push(Line::from(""));
            lines.push(Line::from(vec![
                Span::styled("  │ ", theme::amber_bold()),
                Span::styled(
                    &card.prompt,
                    Style::default()
                        .fg(theme::PRIMARY)
                        .add_modifier(Modifier::BOLD),
                ),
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
                    Span::styled(
                        format!("  │ [{}] {marker} ", opt_idx + 1),
                        theme::amber_bold(),
                    ),
                    Span::styled(opt.clone(), st),
                ]));
            }
        }
        lines.push(Line::from(""));
    }

    if let Some(card) = &app.pending_action_approval
        && card.thread_id == "team"
    {
        push_inline_action_approval_card(&mut lines, app, card);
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
        frame.render_widget(
            Paragraph::new(badge).style(Style::default().bg(theme::SURFACE)),
            badge_area,
        );
    }

    if has_approval && let Some(item) = app.state.approvals.get(app.state.selected_approval) {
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
            Span::styled(
                format!("  {}  ·  ", item.title),
                Style::default().fg(theme::PRIMARY),
            ),
            Span::styled(
                "[y] Approve  ",
                theme::emerald_style().add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "[n] Reject  ",
                theme::coral_style().add_modifier(Modifier::BOLD),
            ),
            Span::styled("[d] Diff", theme::amber_bold()),
        ]);
        frame.render_widget(
            Paragraph::new(bar).style(Style::default().bg(if focused {
                theme::SURFACE
            } else {
                theme::BG
            })),
            chunks[2],
        );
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
    if let Some((num, thread)) = app.active_workspace_thread() {
        let bot_obj = app.state.bots.iter().find(|b| b.handle == bot_handle);
        let av = bot_obj.map(|b| b.resolved_avatar()).unwrap_or("🤖");
        let av_color = bot_obj
            .map(crate::ui::bot_avatar_color)
            .unwrap_or(theme::AMBER);
        lines.push(Line::from(vec![
            Span::styled(format!("  #{num} {} ", thread.title), theme::amber_bold()),
            Span::styled("· default ", theme::muted_style()),
            Span::styled(format!("{av} "), Style::default().fg(av_color)),
            Span::styled(bot_handle, theme::emerald_style()),
            Span::styled("  (/thread new | /thread list)", theme::muted_style()),
        ]));
    }
    if let Some(bot) = app.state.bots.iter().find(|b| b.handle == bot_handle) {
        let av = bot.resolved_avatar();
        let av_st = Style::default()
            .fg(crate::ui::bot_avatar_color(bot))
            .add_modifier(Modifier::BOLD);
        lines.push(Line::from(vec![
            Span::styled("  ╭─────╮  ", av_st),
            Span::styled(
                format!("{} · {}", bot.handle, bot.role.label()),
                Style::default()
                    .fg(theme::PRIMARY)
                    .add_modifier(Modifier::BOLD),
            ),
        ]));
        lines.push(Line::from(vec![
            Span::styled("  │ ", av_st),
            Span::styled(format!("{av:<3}"), av_st),
            Span::styled(" │  ", av_st),
            Span::styled(
                format!("{} / {} · {}", bot.provider, bot.model, bot.effort),
                theme::muted_style(),
            ),
        ]));
        lines.push(Line::from(vec![
            Span::styled("  ╰─────╯  ", av_st),
            Span::styled(
                format!("Worktree: {} · {}", bot.worktree, bot.status_text),
                theme::muted_style(),
            ),
        ]));
        lines.push(Line::from(""));
    }
    let dm_thread_id = app.active_thread_key_for_bot(bot_handle);
    let dm_msgs = app.direct_messages_for_thread(&dm_thread_id);
    if dm_msgs.is_empty() {
        lines.push(Line::from(Span::styled(
            format!("Start a conversation with {bot_handle} below."),
            theme::muted_style(),
        )));
    }
    let dm_inner_w = area.width.saturating_sub(4).max(1);
    let total_dm = dm_msgs.len();
    for (idx, msg) in dm_msgs.iter().enumerate() {
        let dm_run = app.run_for_thread_message(&dm_thread_id, idx, total_dm);
        let is_streaming = dm_run.is_some() && !msg.is_user;
        if msg.is_user {
            for (li, raw_line) in msg.body.lines().enumerate() {
                if li == 0 {
                    lines.push(Line::from(vec![
                        Span::styled(
                            "> ",
                            Style::default()
                                .fg(theme::PROMPT_BLUE)
                                .add_modifier(Modifier::BOLD),
                        ),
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
                    Style::default()
                        .fg(theme::PROMPT_BLUE)
                        .add_modifier(Modifier::BOLD),
                )));
            }
            lines.push(Line::from(""));
            continue;
        }

        let sender_bot = app.state.bots.iter().find(|b| b.handle == msg.handle);
        let sender_avatar = sender_bot.map(|b| b.resolved_avatar()).unwrap_or("🤖");
        let avatar_color = sender_bot
            .map(crate::ui::bot_avatar_color)
            .unwrap_or(theme::AMBER);
        let mut header_spans = vec![
            Span::styled("● ", theme::emerald_style()),
            Span::styled(format!("{sender_avatar} "), Style::default().fg(avatar_color)),
            Span::styled(format!("{} ", msg.handle), theme::amber_bold()),
            Span::styled(&msg.timestamp, theme::muted_style()),
        ];
        if let Some(run) = dm_run.filter(|_| is_streaming) {
            let phase = live_phase_label(run, &msg.body);
            header_spans.push(Span::styled(
                format!(
                    "   {} {phase} · {:.1}s",
                    app.spinner_glyph(),
                    run.started_at.elapsed().as_secs_f32()
                ),
                theme::amber_bold(),
            ));
        }
        lines.push(Line::from(header_spans));

        push_activity_section(
            &mut lines,
            msg,
            if is_streaming { dm_run } else { None },
            app.spinner_glyph(),
        );

        if msg.body.is_empty() && is_streaming {
            if let Some(run) = dm_run {
                let phase = live_phase_label(run, &msg.body);
                lines.push(Line::from(Span::styled(
                    format!(
                        "  {} {phase} · {:.1}s",
                        app.spinner_glyph(),
                        run.started_at.elapsed().as_secs_f32()
                    ),
                    theme::muted_style(),
                )));
            }
        } else if is_streaming {
            for raw in msg.body.lines() {
                lines.push(Line::from(Span::styled(
                    format!("  │ {raw}"),
                    theme::muted_style(),
                )));
            }
        } else {
            push_cached_markdown_body(&mut lines, app, &dm_thread_id, idx, msg, dm_inner_w);
        }

        if let Some(card) = &msg.ask_card {
            lines.push(Line::from(""));
            lines.push(Line::from(vec![
                Span::styled("  │ ", theme::amber_bold()),
                Span::styled(
                    &card.prompt,
                    Style::default()
                        .fg(theme::PRIMARY)
                        .add_modifier(Modifier::BOLD),
                ),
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
                    Span::styled(
                        format!("  │ [{}] {marker} ", opt_idx + 1),
                        theme::amber_bold(),
                    ),
                    Span::styled(opt.clone(), st),
                ]));
            }
        }
        lines.push(Line::from(""));
    }

    if let Some(card) = &app.pending_action_approval
        && card.thread_id == dm_thread_id
    {
        push_inline_action_approval_card(&mut lines, app, card);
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
        frame.render_widget(
            Paragraph::new(badge).style(Style::default().bg(theme::SURFACE)),
            badge_area,
        );
    }
}

/// Render an inline Claude Code–style per-action approval card directly inside the chat stream.
fn push_inline_action_approval_card<'a>(
    lines: &mut Vec<Line<'a>>,
    app: &'a App,
    card: &'a crate::app::PendingActionApproval,
) {
    use crate::app::{PendingActionKind, command_prefix_for_allowlist};
    use quel_core::PermissionMode;

    lines.push(Line::from(Span::styled(
        format!(
            "  ┌─ Action Approval · {} ({}) ─────────────────────────────",
            card.bot_handle,
            app.permission_mode.badge_label()
        ),
        theme::amber_bold(),
    )));

    match &card.kind {
        PendingActionKind::FileEdit { path, diff_preview } => {
            lines.push(Line::from(vec![
                Span::styled("  │ Edit file: ", theme::muted_style()),
                Span::styled(
                    path.clone(),
                    Style::default()
                        .fg(theme::PRIMARY)
                        .add_modifier(Modifier::BOLD),
                ),
            ]));
            for dl in diff_preview.lines().take(6) {
                let st = if dl.starts_with('+') {
                    theme::emerald_style()
                } else if dl.starts_with('-') {
                    theme::coral_style()
                } else {
                    theme::muted_style()
                };
                lines.push(Line::from(Span::styled(format!("  │   {dl}"), st)));
            }
        }
        PendingActionKind::ShellCommand { command } => {
            lines.push(Line::from(vec![
                Span::styled("  │ Run command: ", theme::muted_style()),
                Span::styled(
                    command.clone(),
                    Style::default()
                        .fg(theme::PRIMARY)
                        .add_modifier(Modifier::BOLD),
                ),
            ]));
        }
        PendingActionKind::CreatePrivilegedBot {
            bot, access_tag, ..
        } => {
            lines.push(Line::from(vec![
                Span::styled("  │ Create privileged bot: ", theme::muted_style()),
                Span::styled(
                    format!("{} {} ({} · {access_tag})", bot.resolved_avatar(), bot.handle, bot.role.label()),
                    Style::default()
                        .fg(theme::PRIMARY)
                        .add_modifier(Modifier::BOLD),
                ),
            ]));
        }
        PendingActionKind::WardenEgressBlocked { host, .. } => {
            lines.push(Line::from(vec![
                Span::styled("  │ 🛡 Warden blocked host: ", theme::coral_style().add_modifier(Modifier::BOLD)),
                Span::styled(
                    host.clone(),
                    Style::default()
                        .fg(theme::PRIMARY)
                        .add_modifier(Modifier::BOLD),
                ),
            ]));
        }
    }

    lines.push(Line::from(Span::styled("  │", theme::amber_bold())));
    if let PendingActionKind::WardenEgressBlocked { host, runtime, .. } = &card.kind {
        lines.push(Line::from(vec![
            Span::styled("  │ [1] ", theme::emerald_style().add_modifier(Modifier::BOLD)),
            Span::styled("Allow once & retry turn", Style::default().fg(theme::PRIMARY)),
        ]));
        lines.push(Line::from(vec![
            Span::styled("  │ [2] ", theme::amber_bold()),
            Span::styled(
                format!("Allow `{host}` for `{runtime}` in this workspace & retry"),
                Style::default().fg(theme::PRIMARY),
            ),
        ]));
        lines.push(Line::from(vec![
            Span::styled("  │ [3] ", theme::coral_style()),
            Span::styled("Keep blocked", Style::default().fg(theme::PRIMARY)),
        ]));
    } else if matches!(card.kind, PendingActionKind::CreatePrivilegedBot { .. }) {
        lines.push(Line::from(vec![
            Span::styled("  │ [1] ", theme::emerald_style().add_modifier(Modifier::BOLD)),
            Span::styled("Approve & create bot with requested powers", Style::default().fg(theme::PRIMARY)),
        ]));
        lines.push(Line::from(vec![
            Span::styled("  │ [2] ", theme::amber_bold()),
            Span::styled("Create as read-only instead (safe downgrade)", Style::default().fg(theme::PRIMARY)),
        ]));
        lines.push(Line::from(vec![
            Span::styled("  │ [3] ", theme::coral_style()),
            Span::styled("Reject bot creation", Style::default().fg(theme::PRIMARY)),
        ]));
    } else if app.permission_mode == PermissionMode::Plan {
        lines.push(Line::from(vec![
            Span::styled("  │ [1] ", theme::emerald_style().add_modifier(Modifier::BOLD)),
            Span::styled("Switch to Auto-Accept Edits & run", Style::default().fg(theme::PRIMARY)),
        ]));
        lines.push(Line::from(vec![
            Span::styled("  │ [2] ", theme::amber_bold()),
            Span::styled("Switch to Manual", Style::default().fg(theme::PRIMARY)),
        ]));
        lines.push(Line::from(vec![
            Span::styled("  │ [3] ", theme::muted_style()),
            Span::styled("Keep planning", theme::muted_style()),
        ]));
    } else {
        lines.push(Line::from(vec![
            Span::styled("  │ [1] ", theme::emerald_style().add_modifier(Modifier::BOLD)),
            Span::styled("Yes (allow this action once)", Style::default().fg(theme::PRIMARY)),
        ]));
        let opt2 = match &card.kind {
            PendingActionKind::FileEdit { .. } => {
                "Yes, don't ask again in this session (unlock file edits)".to_string()
            }
            PendingActionKind::ShellCommand { command } => {
                if let Some(prefix) = command_prefix_for_allowlist(command) {
                    format!("Yes, don't ask again in this session ({prefix}*)")
                } else {
                    "Yes, allow once (destructive/chained command not wildcard-allowlisted)"
                        .to_string()
                }
            }
            PendingActionKind::CreatePrivilegedBot { .. }
            | PendingActionKind::WardenEgressBlocked { .. } => {
                "Create as read-only instead".to_string()
            }
        };
        lines.push(Line::from(vec![
            Span::styled("  │ [2] ", theme::amber_bold()),
            Span::styled(opt2, Style::default().fg(theme::PRIMARY)),
        ]));
        lines.push(Line::from(vec![
            Span::styled("  │ [3] ", theme::coral_style()),
            Span::styled(
                "No, tell the agent what to do instead",
                Style::default().fg(theme::PRIMARY),
            ),
        ]));
    }
    lines.push(Line::from(Span::styled(
        "  └────────────────────────────────────────────────────────────",
        theme::amber_bold(),
    )));
    lines.push(Line::from(""));
}
