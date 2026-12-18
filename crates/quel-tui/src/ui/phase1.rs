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
    let one_line = raw
        .lines()
        .next()
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut trimmed = one_line.trim();
    while let Some(stripped) = trimmed
        .strip_suffix("...")
        .or_else(|| trimmed.strip_suffix('…'))
    {
        trimmed = stripped.trim_end();
    }
    if trimmed.chars().count() <= 32 {
        trimmed.to_string()
    } else {
        let head: String = trimmed.chars().take(31).collect();
        format!("{}…", head.trim_end())
    }
}

fn format_pill_duration(ms: u64) -> String {
    if ms >= 1000 {
        format!("{:.1}s", (ms as f64) / 1000.0)
    } else {
        format!("{ms}ms")
    }
}

/// Compute the concise live phase label for an active turn (`Thinking…`, `Reading <arg>…`,
/// `Running <tool> (<arg>)…`, `Generating image (<type>)…`, or `Writing…`).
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
    let rendered = render_markdown(&msg.body, "  ", inner_width);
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
        let name = tc.name.trim();
        let lower = name.to_lowercase();
        let arg = short_phase_arg(&tc.summary);
        if lower.contains("image") {
            return if arg.is_empty() {
                "Generating image…".to_string()
            } else {
                format!("Generating image ({arg})…")
            };
        }
        if matches!(lower.as_str(), "read" | "read_file" | "view_file" | "cat") {
            return if arg.is_empty() {
                "Reading…".to_string()
            } else {
                format!("Reading {arg}…")
            };
        }
        if matches!(lower.as_str(), "bash" | "shell" | "run_command" | "sh") {
            return if arg.is_empty() {
                "Running…".to_string()
            } else {
                format!("Running {arg}…")
            };
        }
        if matches!(
            lower.as_str(),
            "opencode" | "claude" | "codex" | "gemini" | "agy" | "kiro" | "ollama"
        ) {
            return if arg.is_empty() {
                format!("Running {name}…")
            } else {
                format!("Running {name} ({arg})…")
            };
        }
        return if arg.is_empty() {
            format!("{name}…")
        } else {
            format!("{name} ({arg})…")
        };
    }
    if !msg_body.trim().is_empty() || !run.stream_buffer.trim().is_empty() {
        "Writing…".to_string()
    } else {
        "Thinking…".to_string()
    }
}

fn push_live_header_status<'a>(
    spans: &mut Vec<Span<'a>>,
    run: &crate::app::ThreadRunState,
    msg_body: &str,
    spinner: &'static str,
) {
    let phase = live_phase_label(run, msg_body);
    spans.push(Span::styled(
        format!(
            " · {spinner} {phase} · {:.1}s",
            run.started_at.elapsed().as_secs_f32()
        ),
        theme::amber_bold(),
    ));
    let completed_tools = run.tool_calls.iter().filter(|tc| tc.ok.is_some()).count();
    if completed_tools > 0 {
        spans.push(Span::styled(
            format!(
                " · {completed_tools} {}",
                if completed_tools == 1 { "tool" } else { "tools" }
            ),
            theme::muted_style(),
        ));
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
        // Streaming stays strictly 1 line on the message header unless the user expands with `t`.
        if !msg.thinking_expanded {
            return;
        }
        // Expanded live view: show live thinking preview (last 4 lines) + tool rows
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

fn render_scrolled_chat<'a>(
    frame: &mut Frame,
    app: &App,
    lines: Vec<Line<'a>>,
    area: Rect,
    block: Block<'_>,
) {
    let full_inner = block.inner(area);
    let total_lines = crate::ui::word_wrapped_line_count(&lines, full_inner.width.max(1));
    let full_max_scroll = total_lines
        .saturating_sub(full_inner.height as usize)
        .min(u16::MAX as usize) as u16;
    let preview_scroll = if app.auto_follow {
        full_max_scroll
    } else {
        app.main_scroll.min(full_max_scroll)
    };
    let show_badge = !app.auto_follow
        && preview_scroll < full_max_scroll
        && full_inner.height >= 2;

    let chat_area = if show_badge {
        Rect::new(
            area.x,
            area.y,
            area.width,
            area.height.saturating_sub(1),
        )
    } else {
        area
    };
    let visible_height = if show_badge {
        full_inner.height.saturating_sub(1)
    } else {
        full_inner.height
    };
    let max_scroll = total_lines
        .saturating_sub(visible_height as usize)
        .min(u16::MAX as usize) as u16;
    app.last_max_scroll.set(max_scroll);
    let scroll_y = if app.auto_follow {
        max_scroll
    } else {
        app.main_scroll.min(max_scroll)
    };
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(block)
            .scroll((scroll_y, 0)),
        chat_area,
    );
    if show_badge {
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
            Span::styled(msg.handle.clone(), theme::amber_bold()),
        ];
        if let Some(run) = team_run.filter(|_| is_streaming) {
            push_live_header_status(&mut header_spans, run, &msg.body, app.spinner_glyph());
        } else {
            header_spans.push(Span::styled(format!(" · {}", msg.timestamp), theme::muted_style()));
        }
        lines.push(Line::from(header_spans));

        push_activity_section(
            &mut lines,
            msg,
            if is_streaming { team_run } else { None },
            app.spinner_glyph(),
        );

        if is_streaming {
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
        push_inline_action_approval_card(&mut lines, app, card, team_inner_w);
    }

    let block = Block::default()
        .borders(Borders::NONE)
        .padding(Padding::new(2, 2, 1, 0))
        .style(Style::default().bg(theme::BG));
    render_scrolled_chat(frame, app, lines, chunks[0], block);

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
            Span::styled(msg.handle.clone(), theme::amber_bold()),
        ];
        if let Some(run) = dm_run.filter(|_| is_streaming) {
            push_live_header_status(&mut header_spans, run, &msg.body, app.spinner_glyph());
        } else {
            header_spans.push(Span::styled(format!(" · {}", msg.timestamp), theme::muted_style()));
        }
        lines.push(Line::from(header_spans));

        push_activity_section(
            &mut lines,
            msg,
            if is_streaming { dm_run } else { None },
            app.spinner_glyph(),
        );

        if is_streaming {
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
        push_inline_action_approval_card(&mut lines, app, card, dm_inner_w);
    }

    let block = Block::default()
        .borders(Borders::NONE)
        .padding(Padding::new(2, 2, 1, 0))
        .style(Style::default().bg(theme::BG));
    render_scrolled_chat(frame, app, lines, area, block);
}

/// Render an inline Claude Code–style per-action approval selector directly inside the chat stream.
fn push_inline_action_approval_card<'a>(
    lines: &mut Vec<Line<'a>>,
    app: &App,
    card: &crate::app::PendingActionApproval,
    width: u16,
) {
    use crate::app::{PendingActionKind, command_prefix_for_allowlist};
    use quel_core::PermissionMode;

    let rule_w = width.max(1) as usize;
    lines.push(Line::from(Span::styled(
        "─".repeat(rule_w),
        theme::muted_style(),
    )));

    let badge = app.permission_mode.badge_label();
    let meta = format!(" · {} ({badge})", card.bot_handle);
    let title_st = Style::default()
        .fg(theme::PRIMARY)
        .add_modifier(Modifier::BOLD);
    match &card.kind {
        PendingActionKind::FileEdit { path, diff_preview } => {
            lines.push(Line::from(vec![
                Span::styled("Edit file: ", theme::muted_style()),
                Span::styled(path.clone(), title_st),
                Span::styled(meta, theme::muted_style()),
            ]));
            for dl in diff_preview.lines().take(6) {
                let st = if dl.starts_with('+') {
                    theme::emerald_style()
                } else if dl.starts_with('-') {
                    theme::coral_style()
                } else {
                    theme::muted_style()
                };
                lines.push(Line::from(Span::styled(format!("  {dl}"), st)));
            }
        }
        PendingActionKind::ShellCommand { command } => {
            lines.push(Line::from(vec![
                Span::styled("Run command: ", theme::muted_style()),
                Span::styled(command.clone(), title_st),
                Span::styled(meta, theme::muted_style()),
            ]));
        }
        PendingActionKind::CreatePrivilegedBot {
            bot, access_tag, ..
        } => {
            lines.push(Line::from(vec![
                Span::styled("Create privileged bot: ", theme::muted_style()),
                Span::styled(
                    format!(
                        "{} {} ({} · {access_tag})",
                        bot.resolved_avatar(),
                        bot.handle,
                        bot.role.label()
                    ),
                    title_st,
                ),
                Span::styled(meta, theme::muted_style()),
            ]));
        }
        PendingActionKind::WardenEgressBlocked { host, .. } => {
            lines.push(Line::from(vec![
                Span::styled(
                    "🛡 Warden blocked host: ",
                    theme::coral_style().add_modifier(Modifier::BOLD),
                ),
                Span::styled(host.clone(), title_st),
                Span::styled(meta, theme::muted_style()),
            ]));
        }
    }

    let labels: Vec<String> = if let PendingActionKind::WardenEgressBlocked {
        host, runtime, ..
    } = &card.kind
    {
        vec![
            "Allow once & retry turn".to_string(),
            format!("Allow `{host}` for `{runtime}` in this workspace & retry"),
            "Keep blocked".to_string(),
        ]
    } else if matches!(card.kind, PendingActionKind::CreatePrivilegedBot { .. }) {
        vec![
            "Approve & create bot with requested powers".to_string(),
            "Create as read-only instead (safe downgrade)".to_string(),
            "Reject bot creation".to_string(),
        ]
    } else if app.permission_mode == PermissionMode::Plan {
        vec![
            "Switch to Auto-Accept Edits & run".to_string(),
            "Switch to Manual".to_string(),
            "Keep planning".to_string(),
        ]
    } else {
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
        vec![
            "Yes (allow this action once)".to_string(),
            opt2,
            "No, tell the agent what to do instead".to_string(),
        ]
    };

    lines.push(Line::from(""));
    for (idx, label) in labels.into_iter().enumerate() {
        if card.selected == idx {
            let selected_style = Style::default()
                .fg(theme::PRIMARY)
                .add_modifier(Modifier::BOLD)
                .bg(theme::SURFACE);
            lines.push(Line::from(vec![
                Span::styled("  ❯ ", theme::amber_bold()),
                Span::styled(format!("{}. ", idx + 1), selected_style),
                Span::styled(label, selected_style),
            ]));
        } else {
            lines.push(Line::from(vec![
                Span::styled("    ", theme::muted_style()),
                Span::styled(format!("{}. ", idx + 1), theme::muted_style()),
                Span::styled(label, Style::default().fg(theme::PRIMARY)),
            ]));
        }
    }
    lines.push(Line::from(Span::styled(
        "  ↑/↓ select · Enter confirm · 1-3 quick pick · Esc cancel",
        theme::muted_style(),
    )));
    lines.push(Line::from(""));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::ThreadRunState;
    use quel_core::{ChatMessage, ToolCallRecord};

    fn streaming_msg(thinking_expanded: bool) -> ChatMessage {
        ChatMessage {
            sender: "Builder".into(),
            handle: "@builder".into(),
            timestamp: "now".into(),
            body: String::new(),
            thinking: Some("planning the change".into()),
            thinking_expanded,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: false,
        }
    }

    #[test]
    fn streaming_activity_section_emits_zero_lines_unless_expanded() {
        let mut run = ThreadRunState::new("opencode".into(), None, false);
        run.thinking_buffer = "planning the change".into();
        run.tool_calls.push(ToolCallRecord {
            name: "read_file".into(),
            summary: "src/main.rs".into(),
            ok: None,
            duration_ms: None,
        });

        let msg = streaming_msg(false);
        let mut lines = Vec::new();
        push_activity_section(&mut lines, &msg, Some(&run), "⠋");
        assert!(
            lines.is_empty(),
            "live streaming must emit 0 extra activity lines by default"
        );

        let expanded = streaming_msg(true);
        let mut expanded_lines = Vec::new();
        push_activity_section(&mut expanded_lines, &expanded, Some(&run), "⠋");
        assert!(
            !expanded_lines.is_empty(),
            "pressing t must still show live thinking/tools"
        );
    }

    #[test]
    fn approval_card_renders_selected_row_and_never_panics_on_narrow_width() {
        let app = App::new_demo();
        let card = crate::app::PendingActionApproval {
            thread_id: "direct:@builder".into(),
            bot_handle: "@builder".into(),
            kind: crate::app::PendingActionKind::ShellCommand {
                command: "cargo test".into(),
            },
            selected: 1,
        };
        for width in [0u16, 1, 10, 19, 80] {
            let mut lines = Vec::new();
            push_inline_action_approval_card(&mut lines, &app, &card, width);
            assert!(lines.len() >= 5);
        }
        let mut lines = Vec::new();
        push_inline_action_approval_card(&mut lines, &app, &card, 80);
        let rendered: Vec<String> = lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>())
            .collect();
        assert!(rendered.iter().any(|l| l.contains("❯ 2. Yes, don't ask again")));
        assert!(rendered.iter().any(|l| l.contains("↑/↓ select")));
        assert!(!rendered.iter().any(|l| l.contains('│')));
    }

    #[test]
    fn short_phase_arg_truncates_utf8_safely_without_double_ellipsis() {
        let raw = "日本語のファイル名がとても長いプロジェクトのソースコードです。さらに長い説明が続きます…";
        let short = short_phase_arg(raw);
        assert!(short.ends_with('…'));
        assert!(!short.ends_with("……"));
        assert!(short.chars().count() <= 32);
        assert_eq!(short_phase_arg("src/main.rs…"), "src/main.rs");
        assert_eq!(short_phase_arg("a\nb"), "a");
    }
}
