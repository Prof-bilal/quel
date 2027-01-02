use crate::app::{App, CardDensity};
use crate::theme;
use crate::ui::markdown::render_markdown;
use quel_core::{ApprovalStatus, ChangedFileKind};
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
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

fn is_runtime_launcher(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "opencode" | "claude" | "codex" | "gemini" | "agy" | "kiro" | "ollama"
    )
}

fn is_read_tool(lower_name: &str) -> bool {
    matches!(lower_name, "read" | "read_file" | "view_file" | "cat")
}

fn is_search_tool(lower_name: &str) -> bool {
    matches!(
        lower_name,
        "glob" | "grep" | "search" | "find" | "rg" | "list_dir"
    )
}

#[allow(dead_code)]
fn is_edit_tool(lower_name: &str) -> bool {
    matches!(
        lower_name,
        "edit" | "write" | "write_file" | "patch" | "apply_patch" | "replace"
    )
}

fn is_command_tool(lower_name: &str) -> bool {
    matches!(lower_name, "shell" | "bash" | "run_command" | "sh" | "exec")
}

fn summary_is_useful(name: &str, summary: &str) -> bool {
    let summary = summary.trim();
    !summary.is_empty() && !summary.eq_ignore_ascii_case(name.trim())
}

fn clean_phase_arg(tc: &quel_core::ToolCallRecord) -> String {
    let arg = short_phase_arg(&tc.summary);
    if summary_is_useful(&tc.name, &arg) {
        arg
    } else {
        String::new()
    }
}

/// Filter out the synthetic top-level runtime launcher when real child tools exist.
fn tool_calls_for_display(
    tool_calls: &[quel_core::ToolCallRecord],
) -> Vec<&quel_core::ToolCallRecord> {
    let has_real_child = tool_calls.iter().any(|tc| !is_runtime_launcher(&tc.name));
    tool_calls
        .iter()
        .filter(|tc| !has_real_child || !is_runtime_launcher(&tc.name))
        .collect()
}

fn tool_row_detail(tc: &quel_core::ToolCallRecord) -> String {
    let mut parts: Vec<String> = Vec::new();
    if summary_is_useful(&tc.name, &tc.summary) {
        parts.push(tc.summary.trim().to_string());
    }
    if let Some(ms) = tc.duration_ms.filter(|&ms| ms > 0) {
        parts.push(format!("{ms}ms"));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("· {}", parts.join(" · "))
    }
}

/// Group live child tool calls into compact Claude Code-style counters.
#[allow(dead_code)]
pub fn format_live_tool_summary(tool_calls: &[quel_core::ToolCallRecord]) -> String {
    let (mut reads, mut searches, mut edits, mut cmds, mut other) =
        (0usize, 0usize, 0usize, 0usize, 0usize);
    for tc in tool_calls {
        let lower = tc.name.trim().to_ascii_lowercase();
        if is_runtime_launcher(&lower) {
            continue;
        }
        if is_read_tool(&lower) {
            reads += 1;
        } else if is_search_tool(&lower) {
            searches += 1;
        } else if is_edit_tool(&lower) {
            edits += 1;
        } else if is_command_tool(&lower) {
            cmds += 1;
        } else {
            other += 1;
        }
    }
    let mut parts = Vec::new();
    if reads > 0 {
        parts.push(format!(
            "{reads} {}",
            if reads == 1 { "read" } else { "reads" }
        ));
    }
    if searches > 0 {
        parts.push(format!(
            "{searches} {}",
            if searches == 1 { "search" } else { "searches" }
        ));
    }
    if edits > 0 {
        parts.push(format!(
            "{edits} {}",
            if edits == 1 { "edit" } else { "edits" }
        ));
    }
    if cmds > 0 {
        parts.push(format!("{cmds} {}", if cmds == 1 { "cmd" } else { "cmds" }));
    }
    if other > 0 {
        parts.push(format!(
            "{other} {}",
            if other == 1 { "tool" } else { "tools" }
        ));
    }
    parts.join(", ")
}

/// Compute the concise live phase label for an active turn (`Warden approval…`,
/// `Reading <arg>…`, `Writing…`, `Reasoning…`, `Starting <runtime>…`, `Waiting for model…`,
/// or `Thinking…`).
fn hash_body(body: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    body.hash(&mut h);
    h.finish()
}

/// Render or retrieve cached static Markdown lines for an immutable completed `ChatMessage`,
/// returning its cached wrapped display height.
/// Hybrid Card-Based User Prompt Card (`╭─ You · HH:MM ───╮` in Cards mode, `> ` in Compact).
fn push_user_card<'a>(
    lines: &mut Vec<Line<'a>>,
    msg: &quel_core::ChatMessage,
    density: CardDensity,
    inner_w: u16,
) {
    if density == CardDensity::Compact {
        for (li, raw_line) in msg.body.lines().enumerate() {
            if li == 0 {
                lines.push(Line::from(vec![
                    Span::styled(
                        "> ",
                        Style::default()
                            .fg(theme::PROMPT_BLUE)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(raw_line.to_string(), Style::default().fg(theme::PRIMARY)),
                ]));
            } else {
                lines.push(Line::from(vec![
                    Span::styled("  ", Style::default().fg(theme::PROMPT_BLUE)),
                    Span::styled(raw_line.to_string(), Style::default().fg(theme::PRIMARY)),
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
        return;
    }

    let card_w = (inner_w as usize).clamp(24, 96);
    let label = if msg.timestamp.trim().is_empty() {
        " You ".to_string()
    } else {
        format!(" You · {} ", msg.timestamp)
    };
    let top_dashes = card_w.saturating_sub(label.chars().count() + 4);
    let border_st = Style::default().fg(theme::PROMPT_BLUE);
    lines.push(Line::from(vec![
        Span::styled("╭─", border_st),
        Span::styled(label, border_st.add_modifier(Modifier::BOLD)),
        Span::styled(format!("{}╮", "─".repeat(top_dashes)), border_st),
    ]));
    if msg.body.is_empty() {
        lines.push(Line::from(Span::styled("│ ", border_st)));
    } else {
        for raw_line in msg.body.lines() {
            lines.push(Line::from(vec![
                Span::styled("│ ", border_st),
                Span::styled(raw_line.to_string(), Style::default().fg(theme::PRIMARY)),
            ]));
        }
    }
    lines.push(Line::from(Span::styled(
        format!("╰{}╯", "─".repeat(card_w.saturating_sub(2))),
        border_st,
    )));
    lines.push(Line::from(""));
}

/// Branded MCP Collected-Data Micro-Cards rendered inline inside a completed agent turn.
fn push_mcp_collected_cards<'a>(
    lines: &mut Vec<Line<'a>>,
    msg: &quel_core::ChatMessage,
    inner_w: u16,
) -> usize {
    let cards = quel_core::extract_mcp_cards_from_tool_calls(&msg.tool_calls);
    if cards.is_empty() {
        return 0;
    }
    let card_w = (inner_w as usize).clamp(28, 92);
    for card in &cards {
        let (r, g, b) = card.color_rgb;
        let brand_st = Style::default()
            .fg(Color::Rgb(r, g, b))
            .add_modifier(Modifier::BOLD);
        let head = format!(" {} {} ", card.icon, card.headline);
        let hint = " [i inspect] ";
        let dashes = card_w.saturating_sub(head.chars().count() + hint.chars().count() + 3);
        lines.push(Line::from(vec![
            Span::styled("  ╭─", theme::muted_style()),
            Span::styled(head, brand_st),
            Span::styled("─".repeat(dashes), theme::muted_style()),
            Span::styled(hint, theme::amber_bold()),
            Span::styled("╮", theme::muted_style()),
        ]));
        for pl in card.preview_lines.iter().take(3) {
            lines.push(Line::from(vec![
                Span::styled("  │  ", theme::muted_style()),
                Span::styled(pl.clone(), Style::default().fg(theme::PRIMARY)),
            ]));
        }
        lines.push(Line::from(Span::styled(
            format!("  ╰{}╯", "─".repeat(card_w.saturating_sub(2))),
            theme::muted_style(),
        )));
    }
    cards.len()
}

/// Deterministic end-of-turn `Files Changed` Micro-Card (`git diff --numstat` against pre-turn snapshot).
fn push_files_changed_card<'a>(
    lines: &mut Vec<Line<'a>>,
    summary: &quel_core::TurnFilesSummary,
    inner_w: u16,
) {
    if summary.files.is_empty() {
        return;
    }
    let card_w = (inner_w as usize).clamp(32, 92);
    let head = format!(
        " Files Changed ({} {} · +{} -{}) ",
        summary.files.len(),
        if summary.files.len() == 1 {
            "file"
        } else {
            "files"
        },
        summary.total_added,
        summary.total_removed
    );
    let hint = " [d] Diff · [u] Undo ";
    let dashes = card_w.saturating_sub(head.chars().count() + hint.chars().count() + 3);
    lines.push(Line::from(vec![
        Span::styled("  ╭─", theme::muted_style()),
        Span::styled(head, theme::amber_bold()),
        Span::styled("─".repeat(dashes), theme::muted_style()),
        Span::styled(hint, theme::emerald_style()),
        Span::styled("╮", theme::muted_style()),
    ]));
    for f in summary.files.iter().take(6) {
        let tag_st = match f.kind {
            ChangedFileKind::Added => theme::emerald_style().add_modifier(Modifier::BOLD),
            ChangedFileKind::Deleted => theme::coral_style().add_modifier(Modifier::BOLD),
            _ => theme::amber_bold(),
        };
        lines.push(Line::from(vec![
            Span::styled("  │  ", theme::muted_style()),
            Span::styled(format!("{} ", f.kind.tag()), tag_st),
            Span::styled(
                format!("{:<38} ", f.path),
                Style::default().fg(theme::PRIMARY),
            ),
            Span::styled(format!("+{:<4} ", f.added), theme::emerald_style()),
            Span::styled(format!("-{}", f.removed), theme::coral_style()),
        ]));
    }
    if summary.files.len() > 6 {
        lines.push(Line::from(vec![
            Span::styled("  │  ", theme::muted_style()),
            Span::styled(
                format!(
                    "… +{} more files (press [d] for Diff Side Panel)",
                    summary.files.len() - 6
                ),
                theme::muted_style(),
            ),
        ]));
    }
    lines.push(Line::from(Span::styled(
        format!("  ╰{}╯", "─".repeat(card_w.saturating_sub(2))),
        theme::muted_style(),
    )));
}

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

fn short_runtime_name(run: &crate::app::ThreadRunState) -> String {
    if let Some((req, _)) = run.retry_request.as_ref() {
        let rt = req.runtime.trim();
        if !rt.is_empty() {
            return rt.to_string();
        }
    }
    let label = run.runtime_label.trim();
    let core = label.split('·').nth(1).unwrap_or(label);
    let name = core.split('[').next().unwrap_or(core).trim();
    if name.is_empty() {
        label.to_string()
    } else {
        name.to_string()
    }
}

fn latest_nonempty_line(text: &str) -> Option<&str> {
    text.lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
}

fn live_thinking_fallback(run: &crate::app::ThreadRunState) -> String {
    match run.phase {
        crate::app::LiveRunPhase::Queued => {
            match (run.queued_position, run.queued_reason.as_deref()) {
                (Some(pos), Some(reason)) => format!("Queued #{pos} ({reason}) · Esc cancels"),
                (Some(pos), None) => format!("Queued #{pos} · Esc cancels"),
                (None, Some(reason)) => format!("Queued ({reason}) · Esc cancels"),
                (None, None) => "Queued · Esc cancels".to_string(),
            }
        }
        crate::app::LiveRunPhase::LaunchingWarden => "Launching Warden sandbox…".to_string(),
        crate::app::LiveRunPhase::Starting => {
            format!("Starting {}…", short_runtime_name(run))
        }
        _ => "Waiting for first token…".to_string(),
    }
}

pub fn live_phase_label(run: &crate::app::ThreadRunState, msg_body: &str) -> String {
    if run.phase == crate::app::LiveRunPhase::Queued {
        return live_thinking_fallback(run);
    }
    if run.phase == crate::app::LiveRunPhase::AwaitingWardenApproval {
        return "Warden approval…".to_string();
    }
    if let Some(tc) = run.tool_calls.iter().rev().find(|tc| tc.ok.is_none()) {
        let name = tc.name.trim();
        let lower = name.to_ascii_lowercase();
        let arg = clean_phase_arg(tc);
        if lower.contains("image") {
            return if arg.is_empty() {
                "Generating image…".to_string()
            } else {
                format!("Generating image ({arg})…")
            };
        }
        if is_read_tool(&lower) {
            return if arg.is_empty() {
                "Reading file…".to_string()
            } else {
                format!("Reading {arg}…")
            };
        }
        if is_search_tool(&lower) {
            return if arg.is_empty() {
                "Searching…".to_string()
            } else {
                format!("Searching {arg}…")
            };
        }
        if is_command_tool(&lower) {
            return if arg.is_empty() {
                "Running command…".to_string()
            } else {
                format!("Running {arg}…")
            };
        }
        if is_runtime_launcher(&lower) {
            let runtime_arg = if arg.is_empty() {
                String::new()
            } else {
                let prefix = format!("{name}/");
                if arg
                    .get(..prefix.len())
                    .is_some_and(|head| head.eq_ignore_ascii_case(&prefix))
                {
                    arg.get(prefix.len()..).unwrap_or("").trim().to_string()
                } else {
                    arg
                }
            };
            return if runtime_arg.is_empty() {
                format!("Running {name}…")
            } else {
                format!("Running {name} ({runtime_arg})…")
            };
        }
        return if arg.is_empty() {
            format!("{name}…")
        } else {
            format!("{name} ({arg})…")
        };
    }
    if !msg_body.trim().is_empty() || !run.stream_buffer.trim().is_empty() {
        return "Writing…".to_string();
    }
    if !run.thinking_buffer.trim().is_empty() {
        return "Reasoning…".to_string();
    }
    match run.phase {
        crate::app::LiveRunPhase::Starting | crate::app::LiveRunPhase::LaunchingWarden => {
            format!("Starting {}…", short_runtime_name(run))
        }
        crate::app::LiveRunPhase::WaitingForModel => "Waiting for model…".to_string(),
        _ => "Thinking…".to_string(),
    }
}

/// Truncate text to fit `max_w` terminal display columns using `unicode_width`
/// so the live activity header row never wraps or breaks borders.
fn truncate_unicode_width(text: &str, max_w: usize) -> String {
    use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
    if max_w == 0 {
        return String::new();
    }
    if text.width() <= max_w {
        return text.to_string();
    }
    if max_w == 1 {
        return "…".to_string();
    }
    let mut out = String::new();
    let mut used = 0usize;
    for ch in text.chars() {
        let cw = ch.width().unwrap_or(0);
        if used + cw >= max_w {
            break;
        }
        out.push(ch);
        used += cw;
    }
    out.push('…');
    out
}

/// Event-driven Claude Code-style live activity label:
/// 1. Warden approval
/// 2. Active tool call (verb + target, e.g. `Reading README.md…`)
/// 3. Active `/videogen` job (e.g. `Generating x-launch video`)
/// 4. Active Video Studio step + detail (e.g. `Voiceover · 3/8`)
/// 5. Fallback to `live_phase_label` (`Writing…` / `Reasoning…` / `Starting…` / `Thinking…`).
pub fn live_activity_label(
    run: &crate::app::ThreadRunState,
    msg_body: &str,
    pending_plan: Option<&crate::app::PendingVideoPlan>,
    studio_job: Option<&crate::app::ActiveStudioJob>,
) -> String {
    if run.phase == crate::app::LiveRunPhase::AwaitingWardenApproval {
        return live_phase_label(run, msg_body);
    }
    if run.tool_calls.iter().any(|tc| tc.ok.is_none()) {
        return live_phase_label(run, msg_body);
    }
    if let Some(plan) = pending_plan {
        return if plan.attempt > 0 {
            "Retrying plan schema (1/1)".to_string()
        } else {
            format!("Generating {} video", plan.mode_id)
        };
    }
    if let Some(job) = studio_job.filter(|j| !j.finished)
        && let Some(step) = job
            .steps
            .iter()
            .find(|s| s.status == crate::app::StudioStepStatus::Active)
    {
        return match step
            .detail
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty())
        {
            Some(detail) => format!("{} · {detail}", step.label),
            None => step.label.clone(),
        };
    }
    live_phase_label(run, msg_body)
}

#[allow(clippy::too_many_arguments)]
fn push_live_activity_header<'a>(
    lines: &mut Vec<Line<'a>>,
    run: &crate::app::ThreadRunState,
    msg_body: &str,
    spinner: &'static str,
    expanded: bool,
    pending_plan: Option<&crate::app::PendingVideoPlan>,
    studio_job: Option<&crate::app::ActiveStudioJob>,
    max_width: usize,
) {
    let elapsed_txt = format!("{:.1}s", run.started_at.elapsed().as_secs_f32());
    let hint = if expanded {
        "[t collapse]"
    } else {
        "[t details]"
    };
    let phase_raw = live_activity_label(run, msg_body, pending_plan, studio_job);
    let spinner_w = unicode_width::UnicodeWidthStr::width(spinner).max(1);
    let used = 2 + spinner_w + 1 + 3 + elapsed_txt.len() + 1 + hint.len();
    let avail = max_width.saturating_sub(used).max(8);
    let phase = truncate_unicode_width(&phase_raw, avail);
    lines.push(Line::from(vec![
        Span::styled(format!("  {spinner} "), theme::amber_bold()),
        Span::styled(
            phase,
            Style::default()
                .fg(theme::PRIMARY)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!(" · {elapsed_txt} "), theme::amber_bold()),
        Span::styled(hint, theme::muted_style()),
    ]));
}

#[derive(Default)]
struct PillGroupAcc {
    count: usize,
    total_ms: u64,
    all_ok: bool,
    first_name: String,
    first_arg: String,
}

impl PillGroupAcc {
    fn add(&mut self, tc: &quel_core::ToolCallRecord, arg: String) {
        if self.count == 0 {
            self.all_ok = true;
            self.first_name = tc.name.trim().to_string();
            self.first_arg = arg;
        }
        self.count += 1;
        self.total_ms += tc.duration_ms.unwrap_or(0);
        self.all_ok &= tc.ok != Some(false);
    }

    fn duration_suffix(&self) -> String {
        if self.total_ms > 0 {
            format!(" · {}", format_pill_duration(self.total_ms))
        } else {
            String::new()
        }
    }
}

enum PillItem {
    Read,
    Search,
    Cmd,
    Single(usize),
}

/// Group completed tool calls into compact inline pills (`✓ Read 3 files · 1.2s`, `✓ Ran cargo test · 4.1s`).
pub fn format_tool_pills(tool_calls: &[quel_core::ToolCallRecord]) -> Vec<(bool, String)> {
    let visible = tool_calls_for_display(tool_calls);
    let mut order: Vec<PillItem> = Vec::new();
    let mut reads = PillGroupAcc::default();
    let mut searches = PillGroupAcc::default();
    let mut cmds = PillGroupAcc::default();

    for (idx, tc) in visible.iter().enumerate() {
        let lower = tc.name.trim().to_ascii_lowercase();
        let arg = clean_phase_arg(tc);
        if is_read_tool(&lower) {
            if reads.count == 0 {
                order.push(PillItem::Read);
            }
            reads.add(tc, arg);
        } else if is_search_tool(&lower) {
            if searches.count == 0 {
                order.push(PillItem::Search);
            }
            searches.add(tc, arg);
        } else if is_command_tool(&lower) {
            if cmds.count == 0 {
                order.push(PillItem::Cmd);
            }
            cmds.add(tc, arg);
        } else {
            order.push(PillItem::Single(idx));
        }
    }

    let mut pills = Vec::new();
    for item in order {
        match item {
            PillItem::Read => {
                let dur = reads.duration_suffix();
                let label = if reads.count > 1 {
                    format!("Read {} files{dur}", reads.count)
                } else if reads.first_arg.is_empty() {
                    format!("Read file{dur}")
                } else {
                    format!("Read {}{dur}", reads.first_arg)
                };
                pills.push((reads.all_ok, label));
            }
            PillItem::Search => {
                let dur = searches.duration_suffix();
                let label = if searches.count > 1 {
                    format!("Searched {} patterns{dur}", searches.count)
                } else if searches.first_arg.is_empty() {
                    format!("Searched pattern{dur}")
                } else {
                    format!("Searched {}{dur}", searches.first_arg)
                };
                pills.push((searches.all_ok, label));
            }
            PillItem::Cmd => {
                let dur = cmds.duration_suffix();
                let label = if cmds.count > 1 {
                    format!("Ran {} cmds{dur}", cmds.count)
                } else if cmds.first_arg.is_empty() {
                    format!("Ran {}{dur}", cmds.first_name)
                } else {
                    format!("Ran {}{dur}", cmds.first_arg)
                };
                pills.push((cmds.all_ok, label));
            }
            PillItem::Single(idx) => {
                let tc = visible[idx];
                let ok = tc.ok != Some(false);
                let dur = tc
                    .duration_ms
                    .filter(|&ms| ms > 0)
                    .map(|ms| format!(" · {}", format_pill_duration(ms)))
                    .unwrap_or_default();
                let arg = clean_phase_arg(tc);
                let name = tc.name.trim();
                let raw_label = if arg.is_empty() {
                    format!("{name}{dur}")
                } else {
                    format!("{name} {arg}{dur}")
                };
                let label = if raw_label.chars().count() > 24 {
                    let mut s: String = raw_label.chars().take(23).collect();
                    s.push('…');
                    s
                } else {
                    raw_label
                };
                pills.push((ok, label));
            }
        }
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
    pending_plan: Option<&crate::app::PendingVideoPlan>,
    studio_job: Option<&crate::app::ActiveStudioJob>,
    inner_width: u16,
) {
    if let Some(run) = active_run {
        let max_w = inner_width.max(1) as usize;
        push_live_activity_header(
            lines,
            run,
            &msg.body,
            spinner,
            msg.thinking_expanded,
            pending_plan,
            studio_job,
            max_w,
        );
        let live_thinking = if !run.thinking_buffer.trim().is_empty() {
            Some(run.thinking_buffer.as_str())
        } else {
            msg.thinking.as_deref()
        };
        if msg.thinking_expanded {
            if let Some(thinking) = live_thinking.filter(|t| !t.trim().is_empty()) {
                let all_lines: Vec<&str> = thinking.lines().collect();
                let hidden = all_lines.len().saturating_sub(4);
                if hidden > 0 {
                    lines.push(Line::from(Span::styled(
                        format!("  │ … +{hidden}"),
                        theme::muted_style(),
                    )));
                }
                for tl in all_lines.into_iter().rev().take(4).rev() {
                    lines.push(Line::from(Span::styled(
                        format!("  │ {tl}"),
                        theme::muted_style(),
                    )));
                }
            }
            for tc in tool_calls_for_display(&run.tool_calls) {
                let (glyph, st) = match tc.ok {
                    None => (spinner, theme::amber_bold()),
                    Some(true) => ("✓", theme::emerald_style()),
                    Some(false) => ("✗", theme::coral_style()),
                };
                let detail = tool_row_detail(tc);
                let name_style = Style::default()
                    .fg(theme::PRIMARY)
                    .add_modifier(Modifier::BOLD);
                let mut spans = vec![Span::styled(format!("  {glyph} "), st)];
                if detail.is_empty() {
                    spans.push(Span::styled(tc.name.trim().to_string(), name_style));
                } else {
                    spans.push(Span::styled(format!("{} ", tc.name.trim()), name_style));
                    spans.push(Span::styled(detail, theme::muted_style()));
                }
                lines.push(Line::from(spans));
            }
        } else {
            let preview = if let Some(line) = live_thinking.and_then(latest_nonempty_line) {
                truncate_unicode_width(line, max_w.saturating_sub(4))
            } else {
                live_thinking_fallback(run)
            };
            lines.push(Line::from(Span::styled(
                format!("  │ {preview}"),
                theme::muted_style(),
            )));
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
            summary_spans.push(Span::styled(
                label.clone(),
                Style::default().fg(theme::PRIMARY),
            ));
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
            const MAX_EXPANDED_THOUGHT_LINES: usize = 24;
            let all_lines: Vec<&str> = thinking.lines().collect();
            let hidden = all_lines.len().saturating_sub(MAX_EXPANDED_THOUGHT_LINES);
            if hidden > 0 {
                lines.push(Line::from(Span::styled(
                    format!(
                        "    │ … showing last {MAX_EXPANDED_THOUGHT_LINES} of {} lines",
                        all_lines.len()
                    ),
                    theme::muted_style(),
                )));
            }
            for tl in all_lines.into_iter().skip(hidden) {
                lines.push(Line::from(Span::styled(
                    format!("    │ {tl}"),
                    theme::muted_style(),
                )));
            }
        }
        for tc in tool_calls_for_display(&msg.tool_calls) {
            let (glyph, st) = match tc.ok {
                None => (spinner, theme::amber_bold()),
                Some(true) => ("✓", theme::emerald_style()),
                Some(false) => ("✗", theme::coral_style()),
            };
            let detail = tool_row_detail(tc);
            let name_style = Style::default()
                .fg(theme::PRIMARY)
                .add_modifier(Modifier::BOLD);
            let mut spans = vec![Span::styled(format!("    {glyph} "), st)];
            if detail.is_empty() {
                spans.push(Span::styled(tc.name.trim().to_string(), name_style));
            } else {
                spans.push(Span::styled(format!("{} ", tc.name.trim()), name_style));
                spans.push(Span::styled(detail, theme::muted_style()));
            }
            lines.push(Line::from(spans));
        }
    }
}

fn render_scrolled_chat_with_hits<'a>(
    frame: &mut Frame,
    app: &App,
    lines: Vec<Line<'a>>,
    area: Rect,
    block: Block<'_>,
    header_hits: Vec<(usize, String, usize)>,
) {
    let full_inner = block.inner(area);
    let wrap_w = full_inner.width.max(1);
    // O1: Single-pass prefix sum of wrapped heights (O(L) instead of O(M × L) per frame).
    let mut prefix_wrapped: Vec<usize> = Vec::with_capacity(lines.len() + 1);
    prefix_wrapped.push(0);
    let mut total_lines = 0usize;
    for l in &lines {
        total_lines += crate::ui::word_wrapped_line_count(std::slice::from_ref(l), wrap_w);
        prefix_wrapped.push(total_lines);
    }

    let full_max_scroll = total_lines
        .saturating_sub(full_inner.height as usize)
        .min(u16::MAX as usize) as u16;
    let preview_scroll = if app.auto_follow {
        full_max_scroll
    } else {
        app.main_scroll.min(full_max_scroll)
    };
    let show_badge = !app.auto_follow && preview_scroll < full_max_scroll && full_inner.height >= 2;

    let chat_area = if show_badge {
        Rect::new(area.x, area.y, area.width, area.height.saturating_sub(1))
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
    app.last_chat_scroll_y.set(scroll_y);

    // Populate wrapped document lines ONLY while a mouse drag selection is active so
    // multi-screen drag auto-scroll copies scrolled-off lines cleanly with zero idle cost.
    if app.mouse_selection.is_some() {
        let mut plain_wrapped = Vec::with_capacity(total_lines);
        let max_w = wrap_w as usize;
        for l in &lines {
            let text: String = l.spans.iter().map(|s| s.content.as_ref()).collect();
            if text.is_empty() {
                plain_wrapped.push(String::new());
                continue;
            }
            let mut cur = String::new();
            let mut cur_w = 0usize;
            for ch in text.chars() {
                let cw = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
                if cur_w + cw > max_w && !cur.is_empty() {
                    plain_wrapped.push(std::mem::take(&mut cur));
                    cur_w = 0;
                }
                cur.push(ch);
                cur_w += cw;
            }
            plain_wrapped.push(cur);
        }
        *app.chat_wrapped_plain_lines.borrow_mut() = plain_wrapped;
    }

    {
        let mut rects = app.tool_header_rects.borrow_mut();
        rects.clear();
        let inner = block.inner(chat_area);
        for (line_idx, tid, msg_idx) in header_hits {
            let y_before = prefix_wrapped[line_idx.min(lines.len())];
            if y_before >= scroll_y as usize {
                let rel_y = (y_before - scroll_y as usize) as u16;
                if rel_y < inner.height {
                    rects.push((
                        Rect::new(inner.x, inner.y + rel_y, inner.width, 1),
                        tid,
                        msg_idx,
                    ));
                }
            }
        }
    }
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

    let mut team_header_hits: Vec<(usize, String, usize)> = Vec::new();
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
            push_user_card(&mut lines, msg, app.card_density, team_inner_w);
            continue;
        }
        let sender_bot = app.state.bots.iter().find(|b| b.handle == msg.handle);
        let sender_avatar = sender_bot.map(|b| b.resolved_avatar()).unwrap_or("🤖");
        let avatar_color = sender_bot
            .map(crate::ui::bot_avatar_color)
            .unwrap_or(theme::AMBER);
        let rail_prefix = if app.card_density == CardDensity::Cards {
            "┃ "
        } else {
            "● "
        };
        let mut header_spans = vec![
            Span::styled(
                rail_prefix,
                Style::default()
                    .fg(avatar_color)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{sender_avatar} "),
                Style::default().fg(avatar_color),
            ),
            Span::styled(msg.handle.clone(), theme::amber_bold()),
        ];
        if is_streaming {
            header_spans.push(Span::styled(
                format!(" · {} working", app.shimmer_glyph()),
                theme::amber_bold(),
            ));
        } else {
            header_spans.push(Span::styled(
                format!(" · {}", msg.timestamp),
                theme::muted_style(),
            ));
            if let Some(ms) = msg.duration_ms.filter(|&m| m > 0) {
                header_spans.push(Span::styled(
                    format!(" · {}", format_pill_duration(ms)),
                    theme::muted_style(),
                ));
            }
        }
        lines.push(Line::from(header_spans));

        let activity_before = lines.len();
        push_activity_section(
            &mut lines,
            msg,
            if is_streaming { team_run } else { None },
            app.spinner_glyph(),
            app.pending_video_plan.as_ref(),
            app.active_studio_job.as_ref(),
            team_inner_w,
        );
        if lines.len() > activity_before {
            team_header_hits.push((activity_before, "team".to_string(), idx));
        }

        if is_streaming {
            lines.extend(render_markdown(&msg.body, "  ", team_inner_w));
        } else {
            push_cached_markdown_body(&mut lines, app, "team", idx, msg, team_inner_w);
            let _ = push_mcp_collected_cards(&mut lines, msg, team_inner_w);
            if let Some(files_summary) = app.turn_files_by_msg.get(&("team".to_string(), idx)) {
                push_files_changed_card(&mut lines, files_summary, team_inner_w);
            }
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

    for run in app.thread_runs.values().filter(|r| r.thread_id == "team") {
        if let Some(notice) = &run.observational_tool {
            push_observational_tool_banner(&mut lines, notice, team_inner_w);
        }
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
    render_scrolled_chat_with_hits(frame, app, lines, chunks[0], block, team_header_hits);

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
        let mut header_spans = vec![
            Span::styled(format!("  #{num} {} ", thread.title), theme::amber_bold()),
            Span::styled("· default ", theme::muted_style()),
            Span::styled(format!("{av} "), Style::default().fg(av_color)),
            Span::styled(bot_handle, theme::emerald_style()),
        ];
        if let Some(badge) = app.active_mission_ability_badge() {
            header_spans.push(Span::styled(" · ", theme::muted_style()));
            header_spans.push(Span::styled(format!("[{badge}]"), theme::amber_bold()));
        } else {
            header_spans.push(Span::styled(
                "  (/thread new | fork | pin | compact)",
                theme::muted_style(),
            ));
        }
        lines.push(Line::from(header_spans));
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
    let mut dm_header_hits: Vec<(usize, String, usize)> = Vec::new();
    let dm_thread_id = app.active_thread_key_for_bot(bot_handle);
    if let Some((_, thread)) = app.active_workspace_thread()
        && !thread.compacted_summary.is_empty()
    {
        lines.push(Line::from(Span::styled(
            "  Compacted · lossless summary kept · pins stay in context",
            theme::amber_bold(),
        )));
        lines.push(Line::from(""));
    }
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
            push_user_card(&mut lines, msg, app.card_density, dm_inner_w);
            continue;
        }

        let sender_bot = app.state.bots.iter().find(|b| b.handle == msg.handle);
        let sender_avatar = sender_bot.map(|b| b.resolved_avatar()).unwrap_or("🤖");
        let avatar_color = sender_bot
            .map(crate::ui::bot_avatar_color)
            .unwrap_or(theme::AMBER);
        let rail_prefix = if app.card_density == CardDensity::Cards {
            "┃ "
        } else {
            "● "
        };
        let mut header_spans = vec![
            Span::styled(
                rail_prefix,
                Style::default()
                    .fg(avatar_color)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{sender_avatar} "),
                Style::default().fg(avatar_color),
            ),
            Span::styled(msg.handle.clone(), theme::amber_bold()),
        ];
        if is_streaming {
            header_spans.push(Span::styled(
                format!(" · {} working", app.shimmer_glyph()),
                theme::amber_bold(),
            ));
        } else {
            header_spans.push(Span::styled(
                format!(" · {}", msg.timestamp),
                theme::muted_style(),
            ));
            if let Some(ms) = msg.duration_ms.filter(|&m| m > 0) {
                header_spans.push(Span::styled(
                    format!(" · {}", format_pill_duration(ms)),
                    theme::muted_style(),
                ));
            }
        }
        lines.push(Line::from(header_spans));

        let activity_before = lines.len();
        push_activity_section(
            &mut lines,
            msg,
            if is_streaming { dm_run } else { None },
            app.spinner_glyph(),
            app.pending_video_plan.as_ref(),
            app.active_studio_job.as_ref(),
            dm_inner_w,
        );
        if lines.len() > activity_before {
            dm_header_hits.push((activity_before, dm_thread_id.clone(), idx));
        }

        if is_streaming {
            lines.extend(render_markdown(&msg.body, "  ", dm_inner_w));
        } else {
            push_cached_markdown_body(&mut lines, app, &dm_thread_id, idx, msg, dm_inner_w);
            let _ = push_mcp_collected_cards(&mut lines, msg, dm_inner_w);
            if let Some(files_summary) = app.turn_files_by_msg.get(&(dm_thread_id.clone(), idx)) {
                push_files_changed_card(&mut lines, files_summary, dm_inner_w);
            }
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

    for run in app
        .thread_runs
        .values()
        .filter(|r| r.thread_id == dm_thread_id)
    {
        if let Some(notice) = &run.observational_tool {
            push_observational_tool_banner(&mut lines, notice, dm_inner_w);
        }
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
    render_scrolled_chat_with_hits(frame, app, lines, area, block, dm_header_hits);
}

/// Render a status-only observational banner for an already-executing provider tool.
/// Never displays actionable Approve/Reject options; offers `[Esc] Stop` only where supported.
fn push_observational_tool_banner<'a>(
    lines: &mut Vec<Line<'a>>,
    notice: &crate::app::ObservationalToolNotice,
    width: u16,
) {
    use quel_core::ApprovalExecutionState;

    let rule_w = width.max(1) as usize;
    lines.push(Line::from(Span::styled(
        "─".repeat(rule_w),
        theme::muted_style(),
    )));
    let (status_prefix, hint) = match notice.state {
        ApprovalExecutionState::Running if notice.supports_cancel => (
            "● Running in Warden (observational — not held by UI): ",
            "  [Esc] Stop running turn",
        ),
        ApprovalExecutionState::Running => (
            "● Running (observational — not held by UI): ",
            "  Stop unavailable for this transport",
        ),
        ApprovalExecutionState::Unsupported => (
            "⚠ Approval gating unsupported: ",
            "  Protected by Warden sandbox · no per-tool Approve/Reject gate",
        ),
        ApprovalExecutionState::Cancelled => ("⏹ Cancelled: ", "  Execution stopped"),
        ApprovalExecutionState::Denied => ("✕ Denied: ", "  Execution blocked before start"),
        ApprovalExecutionState::Approved => ("✓ Approved: ", "  Authorized to execute"),
        ApprovalExecutionState::PendingApproval => (
            "⏸ Pending approval: ",
            "  Waiting for explicit authorization",
        ),
    };
    lines.push(Line::from(vec![
        Span::styled(status_prefix, theme::amber_bold()),
        Span::styled(
            format!("{} {}", notice.tool_name, notice.summary),
            Style::default()
                .fg(theme::PRIMARY)
                .add_modifier(Modifier::BOLD),
        ),
    ]));
    lines.push(Line::from(Span::styled(hint, theme::muted_style())));
    lines.push(Line::from(""));
}

/// Render an inline Claude Code–style per-action approval selector directly inside the chat stream.
fn push_inline_action_approval_card<'a>(
    lines: &mut Vec<Line<'a>>,
    app: &App,
    card: &crate::app::PendingActionApproval,
    width: u16,
) {
    use crate::app::PendingActionKind;
    use quel_core::PermissionMode;

    // Never render actionable Approve/Reject options for observational or unsupported states.
    if !card.state.is_blocking_gate() {
        let supports_cancel = app
            .thread_runs
            .values()
            .any(|r| r.thread_id == card.thread_id && r.cancel.is_some());
        let (tool_name, summary) = match &card.kind {
            PendingActionKind::FileEdit { path, .. } => ("edit".to_string(), path.clone()),
            PendingActionKind::ShellCommand { command } => ("shell".to_string(), command.clone()),
            PendingActionKind::CreatePrivilegedBot { bot, .. } => {
                ("create_bot".to_string(), bot.handle.clone())
            }
            PendingActionKind::WardenEgressBlocked { host, .. } => {
                ("egress".to_string(), host.clone())
            }
        };
        let notice = crate::app::ObservationalToolNotice {
            tool_name,
            summary,
            state: card.state,
            supports_cancel,
        };
        push_observational_tool_banner(lines, &notice, width);
        return;
    }

    let rule_w = width.max(1) as usize;
    lines.push(Line::from(Span::styled(
        "─".repeat(rule_w),
        theme::muted_style(),
    )));

    let effective_mode = app.effective_permission_mode_for_bot(&card.bot_handle);
    let badge = effective_mode.badge_label();
    let meta = format!(" · {} ({badge})", card.bot_handle);
    let title_st = Style::default()
        .fg(theme::PRIMARY)
        .add_modifier(Modifier::BOLD);
    match &card.kind {
        PendingActionKind::FileEdit { path, diff_preview } => {
            lines.push(Line::from(vec![
                Span::styled("Edit file (held before execution): ", theme::muted_style()),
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
                Span::styled(
                    "Run command (held before execution): ",
                    theme::muted_style(),
                ),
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

    let risk = crate::app::risk_card_for_pending(card);
    for line in risk.lines() {
        lines.push(Line::from(Span::styled(
            format!("  {line}"),
            Style::default().fg(theme::PRIMARY),
        )));
    }
    let scope_ws = app
        .active_project_dir()
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "workspace".into());
    lines.push(Line::from(Span::styled(
        format!(
            "  Scope: {} · {} · [a] expires in 8h",
            card.thread_id, scope_ws
        ),
        theme::muted_style(),
    )));
    if app.approval_diff_open {
        lines.push(Line::from(Span::styled(
            "  Unified diff",
            theme::amber_bold(),
        )));
        if let PendingActionKind::FileEdit { diff_preview, .. } = &card.kind {
            for dl in diff_preview.lines().take(12) {
                lines.push(Line::from(Span::styled(
                    format!("  {dl}"),
                    theme::muted_style(),
                )));
            }
        }
    }
    if let Some(reason) = &app.approval_reject_reason {
        lines.push(Line::from(Span::styled(
            format!("  Reject reason: {reason}_"),
            theme::amber_bold(),
        )));
    }

    let labels: Vec<String> = if matches!(card.kind, PendingActionKind::CreatePrivilegedBot { .. })
    {
        vec![
            "Approve & create bot with requested powers".to_string(),
            "Create as read-only instead (safe downgrade)".to_string(),
            "Reject bot creation".to_string(),
        ]
    } else if effective_mode == PermissionMode::Plan {
        vec![
            "Switch to Auto-Accept Edits & run".to_string(),
            "Switch to Manual".to_string(),
            "Keep planning".to_string(),
        ]
    } else {
        vec![
            "[y] Allow Once".to_string(),
            "[a] Allow in This Thread".to_string(),
            "[n] Reject with optional reason".to_string(),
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
        "  [y] once · [a] this thread · [n] reject · [d] diff · 1-3 still work · Esc cancel",
        theme::muted_style(),
    )));
    lines.push(Line::from(""));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::ThreadRunState;
    use quel_core::{ChatMessage, Screen, ToolCallRecord};

    fn push_section<'a>(
        lines: &mut Vec<Line<'a>>,
        msg: &'a ChatMessage,
        run: Option<&'a ThreadRunState>,
        spinner: &'static str,
    ) {
        push_activity_section(lines, msg, run, spinner, None, None, 80);
    }

    fn line_text(line: &Line<'_>) -> String {
        line.spans
            .iter()
            .map(|s| s.content.as_ref())
            .collect::<String>()
    }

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
    fn streaming_answer_renders_formatted_markdown_not_raw_thought_rail() {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;

        let backend = TestBackend::new(100, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new_demo();
        app.state.screen = Screen::DirectChat {
            bot_handle: "@reviewer".into(),
        };
        app.state.direct_messages.push(ChatMessage {
            sender: "reviewer".into(),
            handle: "@reviewer".into(),
            timestamp: "now".into(),
            body: "## Heading\n\n**1. bold**\n\nSee [chat.rs](file:///tmp/chat.rs) for details."
                .into(),
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: None,
            ask_card: None,
            is_user: false,
        });
        let (turn_id, cancel) = app.allocate_turn_token();
        app.thread_runs.insert(
            turn_id,
            ThreadRunState::new("devin-pool".into(), None, false)
                .with_target("direct:@reviewer", "@reviewer", Some(0))
                .bind_turn(turn_id, cancel),
        );
        terminal
            .draw(|f| render_direct_chat(f, &app, f.area(), "@reviewer", false))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let rendered: String = buffer.content.iter().map(|c| c.symbol()).collect();
        assert!(rendered.contains("Heading"));
        assert!(!rendered.contains("## Heading"));
        assert!(rendered.contains("1. bold"));
        assert!(!rendered.contains("**1. bold**"));
        assert!(rendered.contains("chat.rs"));
        assert!(!rendered.contains("file:///tmp/chat.rs"));
        assert!(!rendered.contains("│ ##"));
    }

    #[test]
    fn streaming_activity_section_shows_collapsed_preview_and_expanded_tools() {
        let mut run = ThreadRunState::new("opencode".into(), None, false);
        run.thinking_buffer = "planning the change\nnext step is the edit".into();
        run.tool_calls.push(ToolCallRecord {
            name: "read_file".into(),
            summary: "src/main.rs".into(),
            ok: None,
            duration_ms: None,
        });

        let msg = streaming_msg(false);
        let mut lines = Vec::new();
        push_section(&mut lines, &msg, Some(&run), "⠋");
        let collapsed: Vec<String> = lines.iter().map(line_text).collect();
        assert!(
            collapsed.iter().any(|l| l.contains("⠋")
                && l.contains("Reading src/main.rs…")
                && l.contains("[t details]")),
            "collapsed live header must show spinner, phase, and [t details], got: {collapsed:?}"
        );
        assert!(
            collapsed
                .iter()
                .any(|l| l.contains("│") && l.contains("next step is the edit")),
            "collapsed live view must show the latest thinking line, got: {collapsed:?}"
        );
        assert!(
            collapsed.iter().all(|l| !l.contains("planning the change")),
            "collapsed live view must not dump earlier thinking lines, got: {collapsed:?}"
        );
        assert_eq!(
            collapsed.len(),
            2,
            "collapsed live view is header + 1 preview"
        );

        let expanded = streaming_msg(true);
        let mut expanded_lines = Vec::new();
        push_section(&mut expanded_lines, &expanded, Some(&run), "⠋");
        let rendered: Vec<String> = expanded_lines.iter().map(line_text).collect();
        assert!(
            rendered.iter().any(|l| l.contains("[t collapse]")),
            "expanded live header must offer collapse, got: {rendered:?}"
        );
        assert!(
            rendered.iter().any(|l| l.contains("planning the change")),
            "expanded live view must show thinking lines, got: {rendered:?}"
        );
        assert!(
            rendered
                .iter()
                .any(|l| l.contains("⠋ read_file") || l.contains("src/main.rs")),
            "pressing t must still show live thinking/tools, got: {rendered:?}"
        );
    }

    #[test]
    fn collapsed_live_fallback_and_truncated_thinking_line() {
        let mut run = ThreadRunState::new("opencode".into(), None, false)
            .with_phase(crate::app::LiveRunPhase::LaunchingWarden);
        let mut msg = streaming_msg(false);
        msg.thinking = None;
        let mut lines = Vec::new();
        push_section(&mut lines, &msg, Some(&run), "⠋");
        let rendered: Vec<String> = lines.iter().map(line_text).collect();
        assert!(
            rendered.iter().any(|l| l.contains("Starting opencode…")),
            "launching warden uses Starting <runtime> phase label, got: {rendered:?}"
        );
        assert!(
            rendered
                .iter()
                .any(|l| l.contains("Launching Warden sandbox…")),
            "collapsed fallback must show Launching Warden sandbox, got: {rendered:?}"
        );

        run.phase = crate::app::LiveRunPhase::WaitingForModel;
        let mut waiting = Vec::new();
        push_section(&mut waiting, &msg, Some(&run), "⠋");
        let waiting_txt: Vec<String> = waiting.iter().map(line_text).collect();
        assert!(waiting_txt.iter().any(|l| l.contains("Waiting for model…")));
        assert!(
            waiting_txt
                .iter()
                .any(|l| l.contains("Waiting for first token…"))
        );

        run.thinking_buffer = "this is a very long reasoning line that should be truncated so the live preview never wraps the activity rail".into();
        let mut truncated = Vec::new();
        push_activity_section(&mut truncated, &msg, Some(&run), "⠋", None, None, 24);
        let preview = truncated
            .iter()
            .map(line_text)
            .find(|l| l.contains('│'))
            .unwrap();
        assert!(
            preview.contains('…'),
            "long thinking preview must truncate: {preview:?}"
        );
        assert!(
            unicode_width::UnicodeWidthStr::width(preview.as_str()) <= 24,
            "preview must fit inner width, got {preview:?} width {}",
            unicode_width::UnicodeWidthStr::width(preview.as_str())
        );
    }

    #[test]
    fn expanded_live_thinking_keeps_last_four_lines_and_hidden_count() {
        let mut run = ThreadRunState::new("claude".into(), None, false);
        run.thinking_buffer = "l1\nl2\nl3\nl4\nl5\nl6".into();
        let expanded = streaming_msg(true);
        let mut lines = Vec::new();
        push_section(&mut lines, &expanded, Some(&run), "⠹");
        let rendered: Vec<String> = lines.iter().map(line_text).collect();
        assert!(rendered.iter().any(|l| l.contains("… +2")));
        assert!(rendered.iter().any(|l| l.contains("│ l3")));
        assert!(rendered.iter().any(|l| l.contains("│ l6")));
        assert!(rendered.iter().all(|l| !l.contains("│ l1")));
        assert!(rendered.iter().all(|l| !l.contains("│ l2")));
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
            state: quel_core::ApprovalExecutionState::PendingApproval,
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
            .map(|l| {
                l.spans
                    .iter()
                    .map(|s| s.content.as_ref())
                    .collect::<String>()
            })
            .collect();
        assert!(
            rendered
                .iter()
                .any(|l| l.contains("❯ 2. [a] Allow in This Thread"))
        );
        assert!(rendered.iter().any(|l| l.contains("[y] once")));
        assert!(!rendered.iter().any(|l| l.contains('│')));
    }

    #[test]
    fn observational_and_unsupported_cards_never_render_approve_or_reject_controls() {
        let app = App::new_demo();

        // Observational Running card with cancel supported: shows Stop, never Approve/Reject.
        let running_notice = crate::app::ObservationalToolNotice {
            tool_name: "bash".into(),
            summary: "cargo test".into(),
            state: quel_core::ApprovalExecutionState::Running,
            supports_cancel: true,
        };
        let mut lines = Vec::new();
        push_observational_tool_banner(&mut lines, &running_notice, 80);
        let rendered: Vec<String> = lines.iter().map(line_text).collect();
        assert!(
            rendered
                .iter()
                .any(|l| l.contains("Running in Warden (observational — not held by UI)"))
        );
        assert!(rendered.iter().any(|l| l.contains("[Esc] Stop")));
        assert!(rendered.iter().all(|l| !l.contains("Allow Once")));
        assert!(rendered.iter().all(|l| !l.contains("Reject")));

        // Observational Running without cancel: must NOT offer Stop.
        let non_cancel_notice = crate::app::ObservationalToolNotice {
            tool_name: "bash".into(),
            summary: "cargo test".into(),
            state: quel_core::ApprovalExecutionState::Running,
            supports_cancel: false,
        };
        let mut nc_lines = Vec::new();
        push_observational_tool_banner(&mut nc_lines, &non_cancel_notice, 80);
        let nc_rendered: Vec<String> = nc_lines.iter().map(line_text).collect();
        assert!(nc_rendered.iter().all(|l| !l.contains("[Esc] Stop")));
        assert!(nc_rendered.iter().any(|l| l.contains("Stop unavailable")));

        // Defense-in-depth: even if push_inline_action_approval_card receives a non-blocking
        // Unsupported or Running card, it never renders actionable Approve/Reject options.
        for non_blocking in [
            quel_core::ApprovalExecutionState::Running,
            quel_core::ApprovalExecutionState::Unsupported,
        ] {
            let card = crate::app::PendingActionApproval {
                thread_id: "direct:@builder".into(),
                bot_handle: "@builder".into(),
                kind: crate::app::PendingActionKind::ShellCommand {
                    command: "echo hi".into(),
                },
                state: non_blocking,
                selected: 0,
            };
            let mut card_lines = Vec::new();
            push_inline_action_approval_card(&mut card_lines, &app, &card, 80);
            let card_text: Vec<String> = card_lines.iter().map(line_text).collect();
            assert!(card_text.iter().all(|l| !l.contains("[y] Allow Once")));
            assert!(card_text.iter().all(|l| !l.contains("[n] Reject")));
        }
    }

    fn tool_call(
        name: &str,
        summary: &str,
        ok: Option<bool>,
        duration_ms: Option<u64>,
    ) -> ToolCallRecord {
        ToolCallRecord {
            name: name.into(),
            summary: summary.into(),
            ok,
            duration_ms,
        }
    }

    #[test]
    fn live_tool_summary_groups_reads_searches_and_commands() {
        let mut calls = vec![tool_call(
            "opencode",
            "big-pickle in quel",
            Some(true),
            None,
        )];
        for i in 0..8 {
            calls.push(tool_call(
                "read",
                &format!("src/file{i}.rs"),
                Some(true),
                None,
            ));
        }
        for i in 0..4 {
            calls.push(tool_call("glob", &format!("*.{i}"), Some(true), None));
        }
        for i in 0..5 {
            calls.push(tool_call("grep", &format!("pattern{i}"), None, None));
        }
        for i in 0..3 {
            calls.push(tool_call("shell", &format!("echo {i}"), Some(true), None));
        }
        assert_eq!(
            format_live_tool_summary(&calls),
            "8 reads, 9 searches, 3 cmds"
        );
        assert_eq!(format_live_tool_summary(&[]), "");
    }

    #[test]
    fn tool_pills_group_searches_commands_and_skip_runtime_launcher() {
        let pills = format_tool_pills(&[
            tool_call("opencode", "big-pickle in quel", Some(true), Some(0)),
            tool_call("read", "src/main.rs", Some(true), Some(0)),
            tool_call("glob", "*.rs", Some(true), Some(0)),
            tool_call("grep", "Parser", Some(true), Some(0)),
            tool_call("bash", "cargo test", Some(true), Some(0)),
            tool_call("shell", "cargo check", Some(true), Some(0)),
        ]);
        assert_eq!(
            pills,
            vec![
                (true, "Read src/main.rs".to_string()),
                (true, "Searched 2 patterns".to_string()),
                (true, "Ran 2 cmds".to_string()),
            ]
        );
    }

    #[test]
    fn expanded_tool_rows_hide_zero_ms_and_duplicate_names() {
        let msg = ChatMessage {
            sender: "Builder".into(),
            handle: "@builder".into(),
            timestamp: "now".into(),
            body: "Done.".into(),
            thinking: None,
            thinking_expanded: true,
            tool_calls: vec![
                tool_call("read", "read", Some(true), Some(0)),
                tool_call("read", "src/main.rs", Some(true), Some(0)),
            ],
            duration_ms: Some(0),
            ask_card: None,
            is_user: false,
        };
        let mut lines = Vec::new();
        push_section(&mut lines, &msg, None, "⠋");
        let rendered: Vec<String> = lines.iter().map(line_text).collect();
        assert!(rendered.iter().all(|l| !l.contains("0ms")));
        assert!(rendered.iter().all(|l| !l.contains("read · read")));
        assert!(rendered.iter().any(|l| l.contains("src/main.rs")));
    }

    #[test]
    fn expanded_tool_dropdown_shows_spinner_for_running_and_check_for_done() {
        let msg = ChatMessage {
            sender: "Studio".into(),
            handle: "@studio".into(),
            timestamp: "now".into(),
            body: "Working...".into(),
            thinking: None,
            thinking_expanded: true,
            tool_calls: vec![
                tool_call("local_tts", "scene s01", None, None),
                tool_call("media", "resolved", Some(true), Some(40)),
            ],
            duration_ms: None,
            ask_card: None,
            is_user: false,
        };
        let mut lines = Vec::new();
        push_section(&mut lines, &msg, None, "⠹");
        let rendered: Vec<String> = lines.iter().map(line_text).collect();
        assert!(
            rendered.iter().any(|l| l.contains("⠹ local_tts")),
            "running tool call must render animated spinner, got: {rendered:?}"
        );
        assert!(
            rendered.iter().any(|l| l.contains("✓ media")),
            "completed tool call must render checkmark, got: {rendered:?}"
        );
        assert!(rendered.iter().all(|l| !l.contains("· local_tts")));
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
