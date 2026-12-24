use crate::app::App;
use crate::theme;
use quel_core::ReaCertainty;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

/// Phase 4.1a: /workflows Autonomous Objective Loops
pub fn render_workflows(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let len = app.state.workflows.len().max(1);
    let cursor = app.list_cursor % len;

    let mut lines = vec![
        Line::from(Span::styled(
            "  Autonomous Objective Loops · [Space/Enter: pause/resume · n: Add Starter Template · s: /schedule]",
            theme::muted_style(),
        )),
        Line::from(""),
    ];

    for (idx, w) in app.state.workflows.iter().enumerate() {
        let sel = focused && idx == cursor;
        let badge = if w.active { "[ACTIVE] " } else { "[PAUSED] " };
        let st = if sel {
            Style::default()
                .fg(theme::AMBER)
                .bg(theme::BORDER)
                .add_modifier(Modifier::BOLD)
        } else if w.active {
            theme::emerald_style()
        } else {
            theme::muted_style()
        };
        lines.push(Line::from(vec![
            Span::styled(format!("  {badge}"), st),
            Span::styled(
                format!("{:<30} ", w.name),
                Style::default()
                    .fg(theme::PRIMARY)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{:<14} ", w.schedule),
                Style::default().fg(theme::AMBER),
            ),
            Span::styled(
                format!("{} · {}", w.owner, w.last_run),
                theme::muted_style(),
            ),
        ]));
        lines.push(Line::from(Span::styled(
            format!("           Objective: {}", w.objective),
            theme::muted_style(),
        )));
        lines.push(Line::from(""));
    }

    frame.render_widget(
        Paragraph::new(lines)
            .block(theme::panel_block(
                "Autonomous Workflows (/workflows)",
                focused,
            ))
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn format_image_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// `/dev-studio` image model picker and `.quel/media/images` browser.
pub fn render_dev_studio(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let dir = app.active_project_dir().join(".quel/media/images");
    let next_provider = app.studio_image_provider.next();
    let mut lines = vec![
        Line::from(vec![
            Span::styled("  Image model [i]: ", theme::muted_style()),
            Span::styled(
                app.studio_image_provider.label(),
                theme::emerald_style().add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("   [i] next: {}", next_provider.label()),
                theme::muted_style(),
            ),
        ]),
        Line::from(vec![
            Span::styled("  Images folder [d]: ", theme::muted_style()),
            Span::styled(
                dir.display().to_string(),
                Style::default().fg(theme::PRIMARY),
            ),
        ]),
        Line::from(Span::styled(
            "  [Up/Down: select · o/Enter: open media · d: open images folder · i: change image model · r: refresh · Esc: close]",
            theme::muted_style(),
        )),
        Line::from(Span::styled(
            "  $0 Manual Shots: copy prompt + drop media into .quel/media_inbox/ or shots/ (auto-imported).",
            theme::muted_style(),
        )),
        Line::from(""),
    ];
    if let Some(plan) = &app.capture_plan {
        let mut head = vec![Line::from(Span::styled(
            "  CAPTURE APPROVAL REQUIRED — review the exact plan before anything launches, clicks, types, or records",
            Style::default().fg(theme::AMBER).add_modifier(Modifier::BOLD),
        ))];
        for l in plan.describe().lines() {
            head.push(Line::from(Span::styled(format!("  {l}"), Style::default().fg(theme::PRIMARY))));
        }
        head.push(Line::from(Span::styled(
            "  [y] approve & run · [m] approve manual-guided · [n]/Esc reject (nothing runs)",
            theme::emerald_style(),
        )));
        head.push(Line::from(""));
        head.extend(lines);
        lines = head;
    }
    if let Some(job) = &app.active_studio_job {
        let stage = job.active_stage_index();
        let total = job.steps.len().max(1);
        let pct = job.completion_pct();
        let filled = ((pct as usize) * 16 / 100).min(16);
        let bar = format!("{}{}", "█".repeat(filled), "░".repeat(16 - filled));
        let secs = job.started_at.elapsed().as_secs();
        let clock = format!("{:02}:{:02}", secs / 60, secs % 60);
        let kind = match job.kind {
            crate::app::StudioJobKind::Video => "VIDEO",
            crate::app::StudioJobKind::Image => "IMAGE",
        };
        let spinner = app.spinner_glyph();
        let state_glyph = if job.finished {
            if job.ok { "✓" } else { "✗" }
        } else {
            spinner
        };
        let state_style = if job.finished {
            if job.ok {
                theme::emerald_style().add_modifier(Modifier::BOLD)
            } else {
                theme::coral_style().add_modifier(Modifier::BOLD)
            }
        } else {
            theme::amber_bold()
        };
        let mut head = vec![Line::from(vec![
            Span::styled(format!("  {state_glyph} {kind} JOB "), state_style),
            Span::styled(format!("[{bar}] {pct:>3}% · [{stage}/{total}] · {clock}"), Style::default().fg(theme::PRIMARY)),
            Span::styled("   [x] cancel · [o] open output", theme::muted_style()),
        ])];
        if !job.scenes.is_empty() {
            let mut scene_spans = vec![Span::styled("  Scenes: ", theme::muted_style())];
            for (label, st) in &job.scenes {
                let (g, style) = match st {
                    crate::app::StudioStepStatus::Done => ("✓", theme::emerald_style()),
                    crate::app::StudioStepStatus::Active => (spinner, theme::amber_bold()),
                    crate::app::StudioStepStatus::Pending => ("○", theme::muted_style()),
                    crate::app::StudioStepStatus::Failed => ("✗", theme::coral_style()),
                };
                scene_spans.push(Span::styled("[", theme::muted_style()));
                scene_spans.push(Span::styled(format!("{g} {label}"), style));
                scene_spans.push(Span::styled("] ", theme::muted_style()));
            }
            head.push(Line::from(scene_spans));
        }
        head.push(Line::from(""));
        head.extend(lines);
        lines = head;
    }
    if app.capture_abort.is_some() {
        lines.insert(
            0,
            Line::from(Span::styled(
                "  ● CAPTURE RUNNING — press Esc or x for the immediate kill switch (stops input, finalizes recorder)",
                Style::default().fg(theme::AMBER).add_modifier(Modifier::BOLD),
            )),
        );
    }
    if app.studio_images.is_empty() {
        lines.push(Line::from(Span::styled(
            "  No media yet. Run `/imggen <prompt>` or `/rawimage <prompt>` to generate one.",
            theme::muted_style(),
        )));
    } else {
        let count = app.studio_images.len();
        let cursor = app.list_cursor.min(count.saturating_sub(1));
        lines.push(Line::from(Span::styled(
            format!("  Media files ({count})"),
            Style::default()
                .fg(theme::MUTED)
                .add_modifier(Modifier::BOLD),
        )));
        let max_rows = area.height.saturating_sub(8).max(1) as usize;
        let start = cursor.saturating_sub(max_rows.saturating_sub(1));
        for (idx, img) in app
            .studio_images
            .iter()
            .enumerate()
            .skip(start)
            .take(max_rows)
        {
            let sel = focused && idx == cursor;
            let row_style = if sel {
                Style::default()
                    .fg(theme::AMBER)
                    .bg(theme::BORDER)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme::PRIMARY)
            };
            lines.push(Line::from(vec![
                Span::styled(if sel { "  ▸ " } else { "    " }, row_style),
                Span::styled(format!("{:<48}", img.name), row_style),
                Span::styled(
                    format!("{:>10}", format_image_size(img.bytes)),
                    theme::muted_style(),
                ),
            ]));
        }
    }
    frame.render_widget(
        Paragraph::new(lines)
            .block(theme::panel_block("Dev Studio (/dev-studio)", focused))
            .wrap(Wrap { trim: false }),
        area,
    );
}

/// Phase 4.1b: /market-yourself Screen (Trend Radar + taste.rs + $0 Buffer/IG/YT Queue)
pub fn render_lab(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(area);

    // ModelCheck A/B Arena
    let mut arena_lines = vec![
        Line::from(Span::styled(
            "  ModelCheck A/B Arena & Automatic Cost-Tier Router",
            theme::amber_bold(),
        )),
        Line::from(""),
    ];
    for m in &app.state.arena_matches {
        arena_lines.push(Line::from(Span::styled(
            format!("  Prompt: {}", m.prompt),
            Style::default()
                .fg(theme::PRIMARY)
                .add_modifier(Modifier::BOLD),
        )));
        arena_lines.push(Line::from(vec![
            Span::styled(format!("    A: {:<22} ", m.model_a), theme::emerald_style()),
            Span::styled(
                format!("{} · {}ms", m.cost_a, m.latency_a_ms),
                theme::muted_style(),
            ),
            Span::styled("   vs   ", theme::muted_style()),
            Span::styled(
                format!("B: {:<24} ", m.model_b),
                Style::default().fg(theme::AMBER),
            ),
            Span::styled(
                format!("{} · {}ms", m.cost_b, m.latency_b_ms),
                theme::muted_style(),
            ),
        ]));
        arena_lines.push(Line::from(Span::styled(
            format!("    Verdict: {}", m.verdict),
            theme::muted_style(),
        )));
        arena_lines.push(Line::from(""));
    }
    frame.render_widget(
        Paragraph::new(arena_lines)
            .block(theme::panel_block("ModelCheck Arena (/lab)", focused))
            .wrap(Wrap { trim: false }),
        rows[0],
    );

    // quel-rea Explorer (Observed / Inferred / Unknown)
    let mut rea_lines = vec![
        Line::from(Span::styled(
            "  quel-rea Evidence Explorer · Every claim tagged Observed / Inferred / Unknown",
            theme::muted_style(),
        )),
        Line::from(""),
    ];
    for node in &app.state.rea_nodes {
        let (badge, st) = match node.certainty {
            ReaCertainty::Observed => (
                "[OBSERVED]",
                theme::emerald_style().add_modifier(Modifier::BOLD),
            ),
            ReaCertainty::Inferred => ("[INFERRED]", theme::amber_bold()),
            ReaCertainty::Unknown => (
                "[UNKNOWN ]",
                theme::coral_style().add_modifier(Modifier::BOLD),
            ),
        };
        rea_lines.push(Line::from(vec![
            Span::styled(format!("  {badge} "), st),
            Span::styled(
                format!("{:<28} ", node.subject),
                Style::default()
                    .fg(theme::PRIMARY)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(&node.evidence, theme::muted_style()),
        ]));
    }
    frame.render_widget(
        Paragraph::new(rea_lines)
            .block(theme::panel_block("quel-rea Explorer", false))
            .wrap(Wrap { trim: false }),
        rows[1],
    );
}
