//! Unified Right Side Panel replacing the right `THREADS` slot when inspecting:
//! 1. **Diff Side Panel (`SidePanelMode::Diff`)**: changed file tabs, syntax-colored unified
//!    hunks, `[Tab]` next file, `[r]` revert file, `[u]` undo turn, `[y]` copy diff, `[Esc/d]` close.
//! 2. **MCP Data Inspector (`SidePanelMode::McpInspector`)**: branded service header, scope badge,
//!    collected items, `[r]` toggle Raw JSON, `[y]` copy redacted payload, `[Esc/i]` close.

use crate::app::{App, DiffSidePanelState, McpInspectorState, RightSidePanel};
use crate::theme;
use quel_core::ChangedFileKind;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

pub fn render_side_panel(frame: &mut Frame, _app: &App, panel: &RightSidePanel, area: Rect) {
    match panel {
        RightSidePanel::Diff(diff) => render_diff_panel(frame, diff, area),
        RightSidePanel::McpInspector(mcp) => render_mcp_inspector_panel(frame, mcp, area),
    }
}

fn render_diff_panel(frame: &mut Frame, diff: &DiffSidePanelState, area: Rect) {
    let total = diff.files.len();
    let cur_idx = if total == 0 {
        0
    } else {
        diff.selected_file_idx.min(total - 1)
    };
    let title = match diff.files.get(cur_idx) {
        Some(f) => format!("DIFF: {} ({}/{})", f.path, cur_idx + 1, total),
        None => "DIFF: (no changed files)".into(),
    };
    let block = theme::panel_block(title, true);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.height < 3 || inner.width < 10 {
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2), // File tabs strip
            Constraint::Min(3),    // Syntax-colored unified diff hunks
            Constraint::Length(2), // Action footer
        ])
        .split(inner);

    // 1. File tabs strip
    let mut tab_spans = vec![Span::styled(" Files: ", theme::muted_style())];
    for (idx, f) in diff.files.iter().take(6).enumerate() {
        let short = f.path.rsplit('/').next().unwrap_or(&f.path);
        let sel = idx == cur_idx;
        let kind_style = match f.kind {
            ChangedFileKind::Added => theme::emerald_style(),
            ChangedFileKind::Deleted => theme::coral_style(),
            _ => theme::amber_bold(),
        };
        if sel {
            tab_spans.push(Span::styled(
                format!("[{short}*] "),
                Style::default()
                    .fg(theme::BG)
                    .bg(theme::AMBER)
                    .add_modifier(Modifier::BOLD),
            ));
        } else {
            tab_spans.push(Span::styled(format!("[{short}] "), kind_style));
        }
    }
    if total > 6 {
        tab_spans.push(Span::styled(
            format!("+{}", total - 6),
            theme::muted_style(),
        ));
    }
    let stats_line = diff.files.get(cur_idx).map(|f| {
        Line::from(vec![
            Span::styled(format!(" {} ", f.kind.tag()), theme::amber_bold()),
            Span::styled(format!("+{} ", f.added), theme::emerald_style()),
            Span::styled(format!("-{}  ", f.removed), theme::coral_style()),
            Span::styled(format!("snap: {}", diff.snapshot_ref), theme::muted_style()),
        ])
    });
    let mut header_lines = vec![Line::from(tab_spans)];
    if let Some(st) = stats_line {
        header_lines.push(st);
    }
    frame.render_widget(Paragraph::new(header_lines), chunks[0]);

    // 2. Unified diff hunks
    let mut body_lines: Vec<Line> = Vec::new();
    if diff.hunks.is_empty() {
        body_lines.push(Line::from(Span::styled(
            "  (No line diff available for this file)",
            theme::muted_style(),
        )));
    } else {
        for hunk in &diff.hunks {
            body_lines.push(Line::from(Span::styled(
                format!(" {}", hunk.header),
                Style::default()
                    .fg(theme::AMBER)
                    .add_modifier(Modifier::BOLD),
            )));
            for l in &hunk.lines {
                let st = if l.starts_with('+') {
                    theme::emerald_style()
                } else if l.starts_with('-') {
                    theme::coral_style()
                } else {
                    Style::default().fg(theme::PRIMARY)
                };
                body_lines.push(Line::from(Span::styled(format!(" {l}"), st)));
            }
            body_lines.push(Line::from(""));
        }
    }
    frame.render_widget(
        Paragraph::new(body_lines)
            .scroll((diff.scroll_y, 0))
            .wrap(Wrap { trim: false }),
        chunks[1],
    );

    // 3. Footer shortcuts
    let footer = vec![
        Line::from(vec![
            Span::styled(" [Tab]", theme::amber_bold()),
            Span::styled(" Next File  ", theme::muted_style()),
            Span::styled("[j/k]", theme::amber_bold()),
            Span::styled(" Scroll  ", theme::muted_style()),
            Span::styled("[y]", theme::amber_bold()),
            Span::styled(" Copy", theme::muted_style()),
        ]),
        Line::from(vec![
            Span::styled(" [r]", theme::coral_style()),
            Span::styled(" Revert File  ", theme::muted_style()),
            Span::styled("[u]", theme::coral_style()),
            Span::styled(" Undo Turn  ", theme::muted_style()),
            Span::styled("[Esc/d]", theme::amber_bold()),
            Span::styled(" Close", theme::muted_style()),
        ]),
    ];
    frame.render_widget(Paragraph::new(footer), chunks[2]);
}

fn render_mcp_inspector_panel(frame: &mut Frame, mcp: &McpInspectorState, area: Rect) {
    let total = mcp.cards.len();
    let cur_idx = if total == 0 {
        0
    } else {
        mcp.selected_card_idx.min(total - 1)
    };
    let title = match mcp.cards.get(cur_idx) {
        Some(c) => format!(
            "{} {} · DATA ({}/{})",
            c.icon,
            c.display_name.to_uppercase(),
            cur_idx + 1,
            total
        ),
        None => "MCP INSPECTOR".into(),
    };
    let block = theme::panel_block(title, true);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.height < 3 || inner.width < 10 {
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Metadata header
            Constraint::Min(3),    // Preview items or raw redacted JSON
            Constraint::Length(2), // Footer controls
        ])
        .split(inner);

    let Some(card) = mcp.cards.get(cur_idx) else {
        frame.render_widget(
            Paragraph::new("  No MCP data collected in this turn.").style(theme::muted_style()),
            chunks[1],
        );
        return;
    };

    let (r, g, b) = card.color_rgb;
    let brand_color = Color::Rgb(r, g, b);
    let header = vec![
        Line::from(vec![
            Span::styled(
                format!(" {} {} ", card.icon, card.display_name),
                Style::default()
                    .fg(brand_color)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!("· {}", card.tool_name), theme::muted_style()),
        ]),
        Line::from(vec![
            Span::styled(
                if card.read_only {
                    " 🛡 Read-Only "
                } else {
                    " 🛡 Read/Write "
                },
                theme::emerald_style(),
            ),
            Span::styled(
                format!(
                    "· {}ms · {} B · secrets redacted",
                    card.duration_ms, card.byte_len
                ),
                theme::muted_style(),
            ),
        ]),
        Line::from(Span::styled(
            format!(" {}", card.headline),
            theme::amber_bold(),
        )),
    ];
    frame.render_widget(Paragraph::new(header), chunks[0]);

    let mut body_lines: Vec<Line> = Vec::new();
    if mcp.show_raw_json {
        for raw_line in card.redacted_payload.lines().take(200) {
            body_lines.push(Line::from(Span::styled(
                format!(" {raw_line}"),
                theme::muted_style(),
            )));
        }
    } else {
        for (i, item) in card.preview_lines.iter().enumerate() {
            body_lines.push(Line::from(vec![
                Span::styled(format!(" {}. ", i + 1), theme::amber_bold()),
                Span::styled(item.clone(), Style::default().fg(theme::PRIMARY)),
            ]));
        }
        if card.preview_lines.is_empty() {
            body_lines.push(Line::from(Span::styled(
                "  (Press [r] to inspect raw redacted payload)",
                theme::muted_style(),
            )));
        }
    }
    frame.render_widget(
        Paragraph::new(body_lines)
            .scroll((mcp.scroll_y, 0))
            .wrap(Wrap { trim: false }),
        chunks[1],
    );

    let footer = vec![
        Line::from(vec![
            Span::styled(" [Tab]", theme::amber_bold()),
            Span::styled(" Next MCP  ", theme::muted_style()),
            Span::styled("[r]", theme::amber_bold()),
            Span::styled(
                if mcp.show_raw_json {
                    " Summary  "
                } else {
                    " Raw JSON  "
                },
                theme::muted_style(),
            ),
        ]),
        Line::from(vec![
            Span::styled(" [y]", theme::emerald_style()),
            Span::styled(" Copy Payload  ", theme::muted_style()),
            Span::styled("[j/k]", theme::amber_bold()),
            Span::styled(" Scroll  ", theme::muted_style()),
            Span::styled("[Esc/i]", theme::amber_bold()),
            Span::styled(" Close", theme::muted_style()),
        ]),
    ];
    frame.render_widget(Paragraph::new(footer), chunks[2]);
}
